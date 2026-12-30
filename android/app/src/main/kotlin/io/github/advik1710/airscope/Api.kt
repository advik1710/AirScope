package io.github.advik1710.airscope

import java.io.IOException
import java.io.InterruptedIOException
import java.util.Locale
import java.util.concurrent.TimeUnit
import kotlin.math.ceil
import kotlin.math.roundToInt
import kotlinx.coroutines.delay
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import okhttp3.OkHttpClient
import okhttp3.Request

/** Used for timetables unless the user has a Worker, because reading them needs a key that an app cannot keep secret. */
private const val DEFAULT_WORKER = "https://airscope-api.advikalok17.workers.dev"

/** [retryAfter] is set, in seconds, only when the source is rate limiting. */
class ApiError(message: String, val retryAfter: Double? = null, cause: Throwable? = null) : Exception(message, cause)

/** Returns the address to store, or an empty string for the default connection. */
fun cleanWorkerUrl(value: String): String {
    val clean = value.trim().removeSuffix("/")
    require(clean.isEmpty() || clean.startsWith("https://", ignoreCase = true)) { "Use an HTTPS Worker URL." }
    return clean
}

/** A departure from a timetable. The times are already written for the reader, local to each airport. */
data class Flight(val number: String, val airline: String, val departs: String, val arrives: String)

fun parseSchedule(data: JsonElement): List<Flight> {
    val listed = (data as? JsonObject)?.get("flights") as? JsonArray ?: throw SerializationException("Expected a list of flights.")
    return listed.mapNotNull { item ->
        val flight = item as? JsonObject ?: return@mapNotNull null
        fun text(key: String) = flight[key].string().orEmpty()
        Flight(text("number"), text("airline"), text("departs"), text("arrives")).takeIf { it.number.isNotEmpty() }
    }
}

class AircraftApi(
    client: OkHttpClient,
    private val clock: () -> Long,
    private val source: String = "https://api.adsb.lol",
    private val spacingMs: Long = 1100,
    timeoutMs: Long = 12_000,
    private val userAgent: String = "AirScope",
    private val defaultWorker: String = DEFAULT_WORKER,
) {
    private val client = client.newBuilder().callTimeout(timeoutMs, TimeUnit.MILLISECONDS).build()
    // The Worker may have to ask the provider twice, a second apart.
    private val scheduleClient = client.newBuilder().callTimeout(25, TimeUnit.SECONDS).readTimeout(25, TimeUnit.SECONDS).build()
    private val turn = Mutex()
    private var nextRequestAt = Long.MIN_VALUE
    @Volatile private var pausedUntil = Long.MIN_VALUE

    /** A native app has no CORS limit, so it asks the source directly unless a Worker is set. */
    @Volatile var worker: String = ""
        set(value) {
            field = value
            // The pause belonged to the previous connection.
            pausedUntil = Long.MIN_VALUE
        }

    suspend fun nearby(lat: Double, lon: Double, radius: Double): List<Aircraft> {
        val bounded = radius.roundToInt().coerceIn(1, 250)
        return request(String.format(Locale.ROOT, "/v2/point/%.3f/%.3f/%d", lat, lon, bounded))
    }

    suspend fun search(query: String): List<Aircraft> {
        val trimmed = query.trim()
        val value = trimmed.replace(REG_PREFIX, "").trim()
        val explicitRegistration = REG_PREFIX.containsMatchIn(trimmed)
        if (!explicitRegistration && HEX.matches(value)) return request("/v2/hex/${value.lowercase()}")
        val clean = value.replace(NOT_ALLOWED, "").trim().uppercase()
        if (clean.isEmpty()) return emptyList()
        val encoded = clean.replace(" ", "%20")
        if (explicitRegistration || '-' in clean) return request("/v2/reg/$encoded")
        val found = request("/v2/callsign/$encoded")
        return if (found.isNotEmpty() || !US_REGISTRATION.matches(clean)) found else request("/v2/reg/$encoded")
    }

    /** Asks for up to 100 callsigns at a time, the most the source accepts. */
    suspend fun callsigns(callsigns: List<String>): List<Aircraft> =
        callsigns.chunked(100).flatMap { request("/v2/callsign/${it.joinToString(",")}") }.distinctBy { it.hex }

    /** Departures in the next day between two ICAO codes, or null when the Worker has no timetables. */
    suspend fun schedule(from: String, to: String): List<Flight>? {
        try {
            val request = Request.Builder().url("${worker.ifEmpty { defaultWorker }}/api/schedule/$from/$to")
                .header("Accept", "application/json").header("User-Agent", userAgent).build()
            val reply = scheduleClient.fetch(request)
            // An older Worker answers 404, and one without a key 501.
            if (reply.code == 404 || reply.code == 501) return null
            if (!reply.ok) throw ApiError(NO_TIMETABLE)
            return parseSchedule(parseJson(reply.body))
        } catch (error: IOException) {
            throw ApiError(NO_TIMETABLE, cause = error)
        } catch (error: IllegalArgumentException) {
            // Also covers an answer that is not JSON.
            throw ApiError(NO_TIMETABLE, cause = error)
        }
    }

    private suspend fun waitForTurn() = turn.withLock {
        while (clock() < nextRequestAt) delay(nextRequestAt - clock())
        nextRequestAt = clock() + spacingMs
    }

    private suspend fun request(path: String): List<Aircraft> {
        waitForTurn()
        // Asking again during a rate limit only prolongs it.
        val now = clock()
        if (now < pausedUntil) throw rateLimited(ceil((pausedUntil - now) / 1000.0))
        val usedWorker = worker
        val base = if (usedWorker.isEmpty()) source else "$usedWorker/api"
        try {
            val request = Request.Builder().url(base + path)
                .header("Accept", "application/json").header("User-Agent", userAgent).build()
            val reply = client.fetch(request)
            return when {
                reply.ok -> parseAircraft(parseJson(reply.body), clock())
                reply.code == 404 -> emptyList()
                reply.code == 429 -> {
                    val seconds = reply.retryAfter?.trim()?.toDoubleOrNull()?.takeIf { it.isFinite() && it > 0 } ?: 60.0
                    if (usedWorker == worker) pausedUntil = clock() + (seconds * 1000).toLong()
                    throw rateLimited(seconds)
                }
                // Workers from before route search accept only one callsign.
                reply.code == 400 && usedWorker.isNotEmpty() && ',' in path ->
                    throw ApiError("This Cloudflare Worker is out of date. Deploy the current version to look up live flights.")
                reply.code >= 500 -> throw ApiError("The aircraft data source is temporarily unavailable.")
                else -> throw ApiError("Aircraft request failed (${reply.code}).")
            }
        } catch (error: InterruptedIOException) {
            throw ApiError("The request timed out. Check your connection and try again.", cause = error)
        } catch (error: IOException) {
            throw ApiError(UNREACHABLE, cause = error)
        } catch (error: SerializationException) {
            throw ApiError(UNREACHABLE, cause = error)
        } catch (error: IllegalArgumentException) {
            // A Worker address that is not a valid URL.
            throw ApiError(UNREACHABLE, cause = error)
        }
    }

    private fun rateLimited(seconds: Double) =
        ApiError("The data source is rate limiting requests. Please wait before trying again.", seconds)

    private companion object {
        const val NO_TIMETABLE = "The timetable is not available right now. Try again later."
        const val UNREACHABLE = "Could not reach the aircraft data source. Check your connection or try again shortly."
        val REG_PREFIX = Regex("^reg:\\s*", RegexOption.IGNORE_CASE)
        val HEX = Regex("[0-9a-fA-F]{6}")
        val NOT_ALLOWED = Regex("[^a-zA-Z0-9 -]")
        val US_REGISTRATION = Regex("N[1-9]\\d{0,4}[A-Z]{0,2}")
    }
}
