package io.github.advik1710.airscope

import kotlin.math.abs
import kotlin.math.asin
import kotlin.math.cos
import kotlin.math.min
import kotlin.math.pow
import kotlin.math.sin
import kotlin.math.sqrt
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.contentOrNull

const val STALE_SECONDS = 300.0

sealed interface Altitude {
    data object Ground : Altitude
    data object Unknown : Altitude
    data class Feet(val value: Double) : Altitude
}

enum class Band { GROUND, LOW, MID, HIGH, CRUISE, UNKNOWN }

data class Aircraft(
    val hex: String,
    val callsign: String,
    val registration: String,
    val type: String,
    val lat: Double,
    val lon: Double,
    val altitude: Altitude,
    val heading: Double?,
    val squawk: String,
    /** Seconds since the position was measured, when the response arrived. */
    val seen: Double?,
    /** Monotonic clock, in milliseconds. */
    val receivedAt: Long,
    val raw: JsonObject,
) {
    val displayName: String get() = callsign.ifEmpty { registration.ifEmpty { hex.uppercase() } }

    val band: Band
        get() = when (altitude) {
            Altitude.Ground -> Band.GROUND
            Altitude.Unknown -> Band.UNKNOWN
            is Altitude.Feet -> when {
                altitude.value < 10_000 -> Band.LOW
                altitude.value < 20_000 -> Band.MID
                altitude.value < 30_000 -> Band.HIGH
                else -> Band.CRUISE
            }
        }

    val altitudeText: String
        get() = when (altitude) {
            Altitude.Ground -> "On ground"
            Altitude.Unknown -> "Unknown"
            is Altitude.Feet -> "${formatNumber(altitude.value)} ft"
        }

    /** The age keeps growing after the response arrived. */
    fun age(now: Long): Double? = seen?.let { it + (now - receivedAt) / 1000.0 }
}

fun formatAge(seconds: Double?): String = when {
    seconds == null || !seconds.isFinite() || seconds < 0 -> "Age unavailable"
    seconds < 60 -> "${seconds.toInt()} sec ago"
    seconds < 3600 -> "${(seconds / 60).toInt()} min ago"
    else -> "${(seconds / 3600).toInt()} hr ago"
}

/** Whether a missing aircraft may simply have flown out of the requested area. Distances are in nautical miles. */
fun leftArea(aircraft: Aircraft, lat: Double, lon: Double, radius: Double): Boolean {
    val margin = 30
    val earthRadius = 3440.065
    val rad = Math.PI / 180
    val half = sin((aircraft.lat - lat) * rad / 2).pow(2) +
        cos(lat * rad) * cos(aircraft.lat * rad) * sin((aircraft.lon - lon) * rad / 2).pow(2)
    return 2 * earthRadius * asin(min(1.0, sqrt(half))) > radius - margin
}

fun parseAircraft(payload: JsonElement, receivedAt: Long): List<Aircraft> {
    val records = (payload as? JsonObject)?.get("ac") as? JsonArray ?: return emptyList()
    return records.mapNotNull { element ->
        val raw = element as? JsonObject ?: return@mapNotNull null
        val lat = raw["lat"].realNumber() ?: return@mapNotNull null
        val lon = raw["lon"].realNumber() ?: return@mapNotNull null
        val hex = raw["hex"].plainText().lowercase()
        if (hex.isEmpty() || abs(lat) > 90 || abs(lon) > 180) return@mapNotNull null
        Aircraft(
            hex = hex,
            callsign = raw["flight"].plainText(),
            registration = raw["r"].plainText(),
            type = raw["t"].plainText(),
            lat = lat,
            lon = lon,
            altitude = if (raw["alt_baro"].string() == "ground") Altitude.Ground
            else raw["alt_baro"].finite()?.let(Altitude::Feet) ?: Altitude.Unknown,
            heading = raw["track"].finite(),
            squawk = raw["squawk"].plainText(),
            seen = raw["seen_pos"].finite() ?: raw["seen"].finite(),
            receivedAt = receivedAt,
            raw = raw,
        )
    }
}

private fun JsonElement?.plainText(): String = (this as? JsonPrimitive)?.contentOrNull?.trim().orEmpty()

/** Accepts numbers sent as text too. */
private fun JsonElement?.finite(): Double? =
    (this as? JsonPrimitive)?.contentOrNull?.toDoubleOrNull()?.takeIf { it.isFinite() }

private fun JsonElement?.realNumber(): Double? = (this as? JsonPrimitive)?.takeIf { !it.isString }.finite()
