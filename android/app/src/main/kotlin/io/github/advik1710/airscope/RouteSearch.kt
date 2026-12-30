package io.github.advik1710.airscope

import java.io.IOException
import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.min
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.double
import okhttp3.OkHttpClient
import okhttp3.Request

/** An airport that a route search found. [code] is the one people know, which is the IATA code if there is one. */
data class Place(val icao: String, val code: String, val name: String, val spot: Spot)

/** Within this many nautical miles of an airport, an aircraft can point anywhere while it takes off or lands. */
private const val TURNING = 20.0

private val ROUTE = Regex("([A-Z]{3,4})(?:\\s*[-–→>]\\s*|\\s+TO\\s+|\\s+)([A-Z]{3,4})")
private val ICAO = Regex("[A-Z]{4}")

/** "LHR-JFK", "LHR JFK" and "EGLL to KJFK" are routes. Callsigns and registrations never look like that. */
fun routeQuery(text: String): List<String>? = ROUTE.matchEntire(text.trim().uppercase())?.destructured?.toList()

/** Whether an aircraft whose callsign is listed for a route can be flying it now, from one airport towards the other. */
fun onRoute(from: Spot, to: Spot, here: Spot, heading: Double?, onGround: Boolean): Boolean {
    val start = distance(here, from)
    val end = distance(here, to)
    if (start + end - distance(from, to) > MAX_DETOUR) return false
    if (onGround || heading == null || min(start, end) <= TURNING) return true
    // The same callsign can fly back again, so an aircraft heading the other way is not on this route.
    return abs(wrapLongitude(bearing(here, to) - heading)) <= 90
}

/** Route lists and timetables use four-letter ICAO codes, so an airport without one cannot be looked up. */
fun findPlace(code: String, rows: JsonArray): Place? {
    val column = if (code.length == 3) 1 else 0
    val row = rows.firstOrNull { (it as JsonArray)[column].string() == code && ICAO.matches(it[0].string().orEmpty()) } as JsonArray? ?: return null
    val icao = row[0].string().orEmpty()
    fun number(index: Int) = (row[index] as JsonPrimitive).double
    return Place(icao, row[1].string().orEmpty().ifEmpty { icao }, row[2].string().orEmpty(), Spot(number(3), number(4)))
}

/** Call from one thread. [asset] reads a bundled file. */
class RouteSearch(
    client: OkHttpClient,
    private val api: AircraftApi,
    private val userAgent: String,
    private val source: String = "https://advik1710.github.io/AirScope/assets/routes",
    private val asset: (String) -> String,
) {
    private val client = client.newBuilder().callTimeout(20, TimeUnit.SECONDS).build()
    private var airports: JsonArray? = null
    private val regions = object : LinkedHashMap<String, JsonObject>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, JsonObject>) = size > 6
    }

    private suspend fun rows(name: String) = withContext(Dispatchers.IO) { Json.parseToJsonElement(asset("$name.json")) as JsonArray }

    suspend fun places(codes: List<String>): List<Place?> {
        val main = airports ?: rows(AIRPORTS).also { airports = it }
        val found = codes.map { findPlace(it, main) }
        if (null !in found) return found
        // Some small airfields have airline flights too, but their list is large, so it is read only when needed.
        val airfields = rows(AIRFIELDS)
        return found.mapIndexed { index, place -> place ?: findPlace(codes[index], airfields) }
    }

    suspend fun live(from: Place, to: Place): List<Aircraft> {
        val listed = (region(from.icao.take(2))[from.icao] as? JsonObject)?.get(to.icao).string() ?: return emptyList()
        return api.callsigns(listed.split(" ")).filter {
            onRoute(from.spot, to.spot, Spot(it.lat, it.lon), it.heading, it.altitude == Altitude.Ground)
        }
    }

    suspend fun scheduled(from: Place, to: Place): List<Flight>? = api.schedule(from.icao, to.icao)

    private suspend fun region(name: String): JsonObject {
        regions[name]?.let { return it }
        try {
            val reply = client.fetch(Request.Builder().url("$source/$name.json").header("User-Agent", userAgent).build())
            // There is no route file for a region without listed flights.
            if (reply.code == 404) return JsonObject(emptyMap())
            if (!reply.ok) throw IOException("The route list answered ${reply.code}.")
            val routes = withContext(Dispatchers.Default) { parseJson(reply.body) } as? JsonObject ?: throw IOException("The route list is not readable.")
            regions[name] = routes
            return routes
        } catch (error: IOException) {
            throw ApiError(NO_LIST, cause = error)
        } catch (error: IllegalArgumentException) {
            throw ApiError(NO_LIST, cause = error)
        }
    }

    private companion object {
        const val NO_LIST = "Could not load the route list. Check your connection and try again."
    }
}
