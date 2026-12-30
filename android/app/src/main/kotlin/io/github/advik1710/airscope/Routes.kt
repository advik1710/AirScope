package io.github.advik1710.airscope

import java.util.concurrent.TimeUnit
import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.atan2
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.doubleOrNull
import okhttp3.OkHttpClient
import okhttp3.Request

/** An airport on a listed route. */
data class Stop(val code: String, val name: String, val lat: Double, val lon: Double)

data class Leg(val from: Stop, val to: Stop)

/** How far, in nautical miles, an aircraft may be from the direct path before the listed route is not believed. */
internal const val MAX_DETOUR = 100.0

/** Only airline callsigns have listed routes: three letters, then a flight number that starts with a digit. */
fun routePath(callsign: String): String? {
    val code = callsign.trim().uppercase()
    return if (Regex("[A-Z]{3}[0-9][A-Z0-9]{0,4}").matches(code)) "${code.take(2)}/$code.json" else null
}

fun parseRoute(data: JsonElement): List<Stop>? {
    val listed = (data as? JsonObject)?.get("_airports") as? JsonArray ?: return null
    val stops = listed.map { item ->
        val airport = item as? JsonObject ?: return null
        fun text(vararg keys: String) = keys.firstNotNullOfOrNull { key -> airport[key].string()?.trim()?.ifEmpty { null } }
        fun number(key: String) = (airport[key] as? JsonPrimitive)?.takeIf { !it.isString }?.doubleOrNull
        // A stop that cannot be placed would join two airports with no flight between them.
        Stop(text("iata", "icao") ?: return null, text("name", "location").orEmpty(), number("lat") ?: return null, number("lon") ?: return null)
    }
    return stops.takeIf { it.size >= 2 }
}

internal fun distance(a: Spot, b: Spot): Double {
    val half = sin(Math.toRadians(a.lat - b.lat) / 2).pow(2) +
        cos(Math.toRadians(a.lat)) * cos(Math.toRadians(b.lat)) * sin(Math.toRadians(a.lon - b.lon) / 2).pow(2)
    return 2 * 3440.065 * asin(min(1.0, sqrt(half)))
}

internal fun bearing(from: Spot, to: Spot): Double {
    val turn = Math.toRadians(to.lon - from.lon)
    val start = Math.toRadians(from.lat)
    val end = Math.toRadians(to.lat)
    return Math.toDegrees(atan2(sin(turn) * cos(end), cos(start) * sin(end) - sin(start) * cos(end) * cos(turn)))
}

/**
 * The leg of a listed route that the aircraft can be flying now, or null when none fits its position.
 * A route with stops can pass the same place twice, so the heading decides between legs that fit.
 */
fun currentLeg(stops: List<Stop>, here: Spot, heading: Double?, onGround: Boolean): Leg? {
    val legs = stops.zipWithNext().filter { (from, to) -> from.code != to.code }.mapNotNull { (from, to) ->
        val start = Spot(from.lat, from.lon)
        val end = Spot(to.lat, to.lon)
        val detour = distance(here, start) + distance(here, end) - distance(start, end)
        val off = heading?.let { abs(wrapLongitude(bearing(here, end) - it)) } ?: 0.0
        if (detour > MAX_DETOUR) null else Leg(from, to) to detour + off
    }
    // On the ground between two legs, nothing tells whether it has just arrived or is about to leave.
    if (legs.size > 1 && (onGround || heading == null)) return null
    return legs.minByOrNull { it.second }?.first
}

class RouteApi(
    client: OkHttpClient,
    private val clock: () -> Long,
    private val userAgent: String,
    private val source: String = "https://vrs-standing-data.adsb.lol/routes",
) {
    private class Cached(val stops: List<Stop>?, val at: Long)

    private val client = client.newBuilder().callTimeout(8, TimeUnit.SECONDS).build()
    private val cache = object : LinkedHashMap<String, Cached>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Cached>) = size > 200
    }
    private var pausedUntil = Long.MIN_VALUE

    /** Call from one thread. Throws when the lookup itself fails. */
    suspend fun find(callsign: String): List<Stop>? {
        val path = routePath(callsign) ?: return null
        cache[path]?.let { if (clock() - it.at < CACHE_MS) return it.stops }
        if (clock() < pausedUntil) return null
        val reply = client.fetch(Request.Builder().url("$source/$path").header("User-Agent", userAgent).build())
        if (reply.code == 429) pausedUntil = clock() + PAUSE_MS
        if (!reply.ok && reply.code != 404) return null
        val stops = if (reply.ok) parseRoute(parseJson(reply.body)) else null
        cache.remove(path)
        cache[path] = Cached(stops, clock())
        return stops
    }

    private companion object {
        const val CACHE_MS = 12 * 60 * 60 * 1000L
        const val PAUSE_MS = 60_000L
    }
}
