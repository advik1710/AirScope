package io.github.advik1710.airscope

import android.annotation.SuppressLint
import android.app.Application
import android.content.Context
import android.graphics.BitmapFactory
import android.location.Location
import android.location.LocationManager
import android.os.Build
import android.os.CancellationSignal
import android.os.SystemClock
import android.util.Log
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableLongStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.core.content.edit
import androidx.core.location.LocationManagerCompat
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import java.util.concurrent.TimeUnit
import kotlin.coroutines.resume
import kotlin.math.abs
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.receiveAsFlow
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.serialization.json.JsonObject
import okhttp3.OkHttpClient
import okhttp3.Request

const val REFRESH_MS = 180_000L

// Open over western Europe, where receiver coverage is dense.
val HOME = Area(lat = 50.5, lon = 6.0, zoom = 4.6)

enum class Filter(val label: String) {
    ALL("All"), AIRBORNE("Airborne"), GROUND("On ground");

    fun shows(aircraft: Aircraft) = when (this) {
        ALL -> true
        AIRBORNE -> aircraft.altitude != Altitude.Ground
        GROUND -> aircraft.altitude == Altitude.Ground
    }
}

enum class Connection(val label: String) {
    CONNECTING("Connecting"), UPDATING("Updating"), LIVE("Live data"), LIMITED("Rate limited"), FAILED("Connection issue")
}

enum class Info(val title: String) { ABOUT("About AirScope"), SOURCES("Data and sources"), SETTINGS("Settings") }

sealed interface Search {
    data object Closed : Search
    data object Running : Search
    data class Found(val items: List<Aircraft>) : Search
    data class Failed(val message: String) : Search
    data class Note(val message: String) : Search
    /** Live aircraft and timetables come from different places, so each part loads and fails on its own. */
    data class Route(val from: Place, val to: Place, val live: Part<List<Aircraft>>, val scheduled: Part<List<Flight>?>) : Search
}

sealed interface Part<out T> {
    data object Waiting : Part<Nothing>
    data class Ready<T>(val value: T) : Part<T>
    data class Failed(val message: String) : Part<Nothing>
}

sealed interface PhotoState {
    data object Loading : PhotoState
    data object None : PhotoState
    data class Exact(val photo: Photo, val image: ImageBitmap) : PhotoState
    data class SameType(val photo: TypePhoto, val image: ImageBitmap) : PhotoState
}

sealed interface Move {
    data class To(val area: Area, val millis: Int) : Move
    data class Zoom(val by: Double) : Move
    data class Center(val hex: String, val zoom: Double) : Move
}

/** Everything the screens show. It outlives rotation, and all of it is used from the main thread. */
class AppModel(private val app: Application) : AndroidViewModel(app) {
    private val clock: () -> Long = SystemClock::elapsedRealtime
    private val preferences = app.getSharedPreferences("settings", Context.MODE_PRIVATE)
    private val agent = "AirScope/${BuildConfig.VERSION_NAME}"
    private val http = OkHttpClient()
    private val styleHttp = http.newBuilder().callTimeout(20, TimeUnit.SECONDS).build()
    private val api = AircraftApi(http, clock, userAgent = agent)
    private val photoApi = PhotoApi(http, clock, "$agent (+https://github.com/advik1710/AirScope)")
    private val routeApi = RouteApi(http, clock, "$agent (+https://github.com/advik1710/AirScope)")
    private val routeSearch = RouteSearch(http, api, agent) { name -> app.assets.open(name).use { it.readBytes().decodeToString() } }
    private val updateApi = UpdateApi(http, agent)
    private val typePhotos by lazy { TypePhotos(app.assets.open("type-photos.json").use { it.readBytes().decodeToString() }) }

    var worker by mutableStateOf(preferences.getString("worker", null).orEmpty())
        private set
    var now by mutableLongStateOf(clock())
        private set
    var aircraft by mutableStateOf(emptyList<Aircraft>())
        private set
    var selected by mutableStateOf<Aircraft?>(null)
        private set
    private var pinned by mutableStateOf<Aircraft?>(null)
    var filter by mutableStateOf(Filter.ALL)
    var connection by mutableStateOf(Connection.CONNECTING)
        private set
    var status by mutableStateOf<String?>("Finding aircraft nearby")
        private set
    var lastSuccess by mutableStateOf<Long?>(null)
        private set
    var failing by mutableStateOf(false)
        private set
    private var nextRefreshAt by mutableLongStateOf(0)
    var toast by mutableStateOf<String?>(null)
        private set
    var info by mutableStateOf<Info?>(null)
    var update by mutableStateOf<UpdateState>(UpdateState.Idle)
        private set
    var tilesLoading by mutableStateOf(true)
    var mapStyle by mutableStateOf<String?>(null)
        private set
    var query by mutableStateOf("")
        private set
    var search by mutableStateOf<Search>(Search.Closed)
        private set
    var photo by mutableStateOf<PhotoState>(PhotoState.None)
        private set

    private var stops by mutableStateOf<List<Stop>?>(null)
    var routeLoading by mutableStateOf(false)
        private set

    /** The part of the listed route being flown. It can change with every new position. */
    val leg: Leg? by derivedStateOf {
        val plane = selected
        val route = stops
        if (plane == null || route == null) null else currentLeg(route, Spot(plane.lat, plane.lon), plane.heading, plane.altitude == Altitude.Ground)
    }

    /** What the map draws. The selected aircraft stays visible whatever the filter is. */
    val shown: List<Aircraft> by derivedStateOf {
        val extra = pinned?.takeIf { pin -> aircraft.none { it.hex == pin.hex } }
        (aircraft + listOfNotNull(extra)).filter { filter.shows(it) || it.hex == selected?.hex }
    }

    val freshness: String
        get() {
            val age = lastSuccess?.let { formatAge((now - it).coerceAtLeast(0) / 1000.0) }
            return when {
                failing -> if (age != null) "Last update $age" else "Waiting for data connection"
                age == null -> "Waiting for first update"
                aircraft.isEmpty() -> "No recent positions in this area"
                else -> "Updated $age"
            }
        }

    val countdown: String
        get() {
            val seconds = (nextRefreshAt - now + 999) / 1000
            return if (seconds > 0) "Refresh in ${seconds / 60}:${(seconds % 60).toString().padStart(2, '0')}" else "Refreshing"
        }

    var camera = HOME
        private set
    private val moveRequests = Channel<Move>(Channel.UNLIMITED)
    val moves = moveRequests.receiveAsFlow()

    private var refreshJob: Job? = null
    private var movedJob: Job? = null
    private var searchJob: Job? = null
    private var photoJob: Job? = null
    private var toastJob: Job? = null
    private var locateJob: Job? = null
    private var photoKey: String? = null
    private var routeJob: Job? = null
    private var routeKey: String? = null
    private var failures = 0

    private class Answer(val items: List<Aircraft>, val at: Long)

    private val answers = object : LinkedHashMap<String, Answer>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Answer>) = size > 30
    }

    init {
        api.worker = worker
        viewModelScope.launch { loadStyle() }
    }

    /** Called every second while the app is on screen, so nothing is requested in the background. */
    fun tick() {
        now = clock()
        if (now >= nextRefreshAt) refresh()
    }

    fun refresh() {
        movedJob?.cancel()
        refreshJob?.cancel()
        now = clock()
        nextRefreshAt = now + REFRESH_MS
        connection = Connection.UPDATING
        if (aircraft.isEmpty()) status = "Finding aircraft nearby"
        val area = camera
        refreshJob = viewModelScope.launch {
            try {
                receive(api.nearby(area.lat, area.lon, area.radius), area)
            } catch (error: ApiError) {
                now = clock()
                connection = if (error.retryAfter != null) Connection.LIMITED else Connection.FAILED
                status = error.message
                // During a rate limit, ask again as soon as the provider allows it.
                if (error.retryAfter != null) {
                    nextRefreshAt = now + (error.retryAfter * 1000).toLong()
                } else {
                    Log.w(TAG, "The aircraft request failed", error)
                    nextRefreshAt = now + retryDelay(++failures)
                }
                if (!failing) say(error.message.orEmpty())
                failing = true
            }
        }
    }

    private fun receive(found: List<Aircraft>, area: Area) {
        val before = selected
        // Outside the new area it may still be flying, so its details stay open and keep aging.
        if (before != null && pinned == null && found.none { it.hex == before.hex } && leftArea(before, area.lat, area.lon, area.radius)) pinned = before
        pinned = pinned?.let { pin -> found.find { it.hex == pin.hex } ?: pin }
        aircraft = found
        now = clock()
        lastSuccess = now
        failing = false
        failures = 0
        status = null
        connection = Connection.LIVE
        if (before != null) {
            val updated = found.find { it.hex == before.hex } ?: pinned?.takeIf { it.hex == before.hex }
            if (updated != null) {
                show(updated)
            } else {
                say("${before.displayName} is no longer reported")
                clearSelection()
            }
        }
    }

    /** The map stopped moving. Wait a moment, because people often move it again. */
    fun cameraStopped(area: Area) {
        val same = abs(area.lat - camera.lat) < 1e-4 && abs(wrapLongitude(area.lon - camera.lon)) < 1e-4 && abs(area.zoom - camera.zoom) < 1e-3
        if (same) return
        camera = area
        movedJob?.cancel()
        movedJob = viewModelScope.launch {
            delay(700)
            // Refreshing cancels this job, so it must run outside it.
            viewModelScope.launch { refresh() }
        }
    }

    fun select(hex: String) {
        val found = shown.find { it.hex == hex } ?: return
        if (pinned?.hex != hex) pinned = null
        show(found)
    }

    fun clearSelection() {
        selected = null
        pinned = null
        photoJob?.cancel()
        photoKey = null
        photo = PhotoState.None
        routeJob?.cancel()
        routeKey = null
        stops = null
        routeLoading = false
    }

    private fun show(aircraft: Aircraft) {
        selected = aircraft
        loadPhoto(aircraft)
        loadRoute(aircraft)
    }

    fun centerSelected() {
        selected?.let { moveRequests.trySend(Move.Center(it.hex, 9.0)) }
    }

    fun zoom(by: Double) {
        moveRequests.trySend(Move.Zoom(by))
    }

    fun goHome() {
        moveRequests.trySend(Move.To(HOME, 850))
    }

    fun type(text: String) {
        query = text.take(60)
        searchJob?.cancel()
        if (query.trim().length < 3) {
            search = Search.Closed
            return
        }
        searchJob = viewModelScope.launch {
            delay(500)
            findAircraft()
        }
    }

    fun searchNow() {
        if (query.trim().length < 3) return
        searchJob?.cancel()
        searchJob = viewModelScope.launch { findAircraft() }
    }

    private suspend fun findAircraft() {
        val text = query.trim()
        routeQuery(text)?.let { return findRoute(it) }
        val key = text.uppercase()
        val known = answers[key]?.takeIf { clock() - it.at < 30_000 }
        if (known != null) {
            search = Search.Found(known.items)
            return
        }
        search = Search.Running
        search = try {
            val items = api.search(text)
            answers.remove(key)
            answers[key] = Answer(items, clock())
            Search.Found(items)
        } catch (error: ApiError) {
            Search.Failed(error.message.orEmpty())
        }
    }

    private suspend fun findRoute(codes: List<String>) {
        search = Search.Running
        val places = routeSearch.places(codes)
        val missing = codes.filterIndexed { index, _ -> places[index] == null }
        val (from, to) = places
        if (from == null || to == null) {
            search = Search.Note("No airport found for ${missing.joinToString(" or ")}")
            return
        }
        if (from.icao == to.icao) {
            search = Search.Note("Enter two different airports")
            return
        }
        search = Search.Route(from, to, Part.Waiting, Part.Waiting)
        coroutineScope {
            launch {
                val live = part { routeSearch.live(from, to) }
                (search as? Search.Route)?.let { search = it.copy(live = live) }
            }
            launch {
                val scheduled = part { routeSearch.scheduled(from, to) }
                (search as? Search.Route)?.let { search = it.copy(scheduled = scheduled) }
            }
        }
    }

    private suspend fun <T> part(find: suspend () -> T): Part<T> = try {
        Part.Ready(find())
    } catch (error: ApiError) {
        Log.w(TAG, "Part of a route search failed", error)
        Part.Failed(error.message.orEmpty())
    }

    fun closeSearch() {
        searchJob?.cancel()
        search = Search.Closed
    }

    fun clearSearch() {
        closeSearch()
        query = ""
    }

    fun choose(aircraft: Aircraft) {
        closeSearch()
        pinned = aircraft
        show(aircraft)
        moveRequests.trySend(Move.Center(aircraft.hex, 8.0))
    }

    private fun loadPhoto(aircraft: Aircraft) {
        // A refresh must not repeat the lookup.
        val key = "${aircraft.hex}|${aircraft.registration}|${aircraft.type}"
        if (key == photoKey) return
        photoKey = key
        photoJob?.cancel()
        photo = PhotoState.Loading
        photoJob = viewModelScope.launch { photo = exactPhoto(aircraft) ?: typePhoto(aircraft.type) ?: PhotoState.None }
    }

    private fun loadRoute(aircraft: Aircraft) {
        val key = "${aircraft.hex}|${aircraft.callsign}"
        if (key == routeKey) return
        routeKey = key
        routeJob?.cancel()
        stops = null
        routeLoading = true
        routeJob = viewModelScope.launch {
            stops = try {
                routeApi.find(aircraft.callsign)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "Route lookup failed", error)
                null
            }
            routeLoading = false
        }
    }

    private suspend fun exactPhoto(aircraft: Aircraft): PhotoState? = try {
        photoApi.find(aircraft.registration, aircraft.hex)?.let { found ->
            photoApi.image(found)?.let { decode(it) }?.let { PhotoState.Exact(found, it) }
        }
    } catch (error: CancellationException) {
        throw error
    } catch (error: Exception) {
        Log.w(TAG, "Photo lookup failed", error)
        null
    }

    private suspend fun typePhoto(type: String): PhotoState? {
        val found = typePhotos.forType(type) ?: return null
        val bytes = withContext(Dispatchers.IO) { app.assets.open(found.file).use { it.readBytes() } }
        return decode(bytes)?.let { PhotoState.SameType(found, it) }
    }

    private suspend fun decode(bytes: ByteArray): ImageBitmap? =
        withContext(Dispatchers.Default) { BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap() }

    fun openSettings() {
        // An earlier answer may be out of date.
        if (update != UpdateState.Checking) update = UpdateState.Idle
        info = Info.SETTINGS
    }

    fun checkForUpdates() {
        if (update == UpdateState.Checking) return
        update = UpdateState.Checking
        viewModelScope.launch {
            update = try {
                updateApi.check(BuildConfig.VERSION_NAME)
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "The update check failed", error)
                UpdateState.Failed
            }
        }
    }

    /** Returns whether the address was accepted. */
    fun saveWorker(text: String): Boolean {
        val clean = try {
            cleanWorkerUrl(text)
        } catch (error: IllegalArgumentException) {
            say(error.message.orEmpty())
            return false
        }
        preferences.edit { putString("worker", clean) }
        worker = clean
        api.worker = clean
        answers.clear()
        say("Connection preference saved")
        refresh()
        return true
    }

    fun say(message: String) {
        toast = message
        toastJob?.cancel()
        toastJob = viewModelScope.launch {
            delay(if (message.length > 40) 5000 else 2600)
            toast = null
        }
    }

    /** Call only once the location permission is granted. */
    fun locate() {
        if (locateJob?.isActive == true) return
        locateJob = viewModelScope.launch {
            val found = try {
                withTimeoutOrNull(9000) { currentLocation() }
            } catch (_: SecurityException) {
                null
            }
            if (found == null) say("Your location is not available. Check that location is turned on.")
            else moveRequests.trySend(Move.To(Area(found.latitude, found.longitude, 7.0), 900))
        }
    }

    @SuppressLint("MissingPermission")
    private suspend fun currentLocation(): Location? {
        val manager = app.getSystemService(LocationManager::class.java) ?: return null
        // Before Android 12, GPS needs the precise permission, which AirScope does not ask for.
        val wanted = if (Build.VERSION.SDK_INT >= 31) {
            listOf(LocationManager.FUSED_PROVIDER, LocationManager.NETWORK_PROVIDER, LocationManager.GPS_PROVIDER)
        } else {
            listOf(LocationManager.NETWORK_PROVIDER)
        }
        val provider = wanted.firstOrNull { it in manager.allProviders && manager.isProviderEnabled(it) } ?: return null
        return suspendCancellableCoroutine { continuation ->
            val signal = CancellationSignal()
            continuation.invokeOnCancellation { signal.cancel() }
            LocationManagerCompat.getCurrentLocation(manager, provider, signal, app.mainExecutorCompat()) {
                if (continuation.isActive) continuation.resume(it)
            }
        }
    }

    private suspend fun loadStyle() {
        while (true) {
            try {
                val reply = styleHttp.fetch(Request.Builder().url(STYLE_URL).header("User-Agent", agent).build())
                check(reply.ok) { "The map style answered ${reply.code}." }
                mapStyle = withContext(Dispatchers.Default) { repaint(parseJson(reply.body) as JsonObject).toString() }
                tilesLoading = true
                return
            } catch (error: CancellationException) {
                throw error
            } catch (error: Exception) {
                Log.w(TAG, "The map style could not load", error)
                tilesLoading = false
            }
            delay(15_000)
        }
    }

    private companion object {
        const val TAG = "AirScope"
        const val STYLE_URL = "https://tiles.openfreemap.org/styles/dark"
    }
}

private fun Context.mainExecutorCompat() = androidx.core.content.ContextCompat.getMainExecutor(this)
