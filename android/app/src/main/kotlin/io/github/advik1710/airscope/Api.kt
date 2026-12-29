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
import okhttp3.OkHttpClient
import okhttp3.Request

/** [retryAfter] is set, in seconds, only when the source is rate limiting. */
class ApiError(message: String, val retryAfter: Double? = null, cause: Throwable? = null) : Exception(message, cause)

/** Returns the address to store, or an empty string for the default connection. */
fun cleanWorkerUrl(value: String): String {
    val clean = value.trim().removeSuffix("/")
    require(clean.isEmpty() || clean.startsWith("https://", ignoreCase = true)) { "Use an HTTPS Worker URL." }
    return clean
}

class AircraftApi(
    client: OkHttpClient,
    private val clock: () -> Long,
    private val source: String = "https://api.adsb.lol",
    private val spacingMs: Long = 1100,
    timeoutMs: Long = 12_000,
    private val userAgent: String = "AirScope",
) {
    private val client = client.newBuilder().callTimeout(timeoutMs, TimeUnit.MILLISECONDS).build()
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
        const val UNREACHABLE = "Could not reach the aircraft data source. Check your connection or try again shortly."
        val REG_PREFIX = Regex("^reg:\\s*", RegexOption.IGNORE_CASE)
        val HEX = Regex("[0-9a-fA-F]{6}")
        val NOT_ALLOWED = Regex("[^a-zA-Z0-9 -]")
        val US_REGISTRATION = Regex("N[1-9]\\d{0,4}[A-Z]{0,2}")
    }
}
