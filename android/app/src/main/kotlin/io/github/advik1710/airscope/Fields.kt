package io.github.advik1710.airscope

import java.math.BigDecimal
import java.math.RoundingMode
import java.time.Instant
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import kotlin.math.abs
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

// Turns one raw ADS-B record into labelled, readable sections.
// Mirrors frontend/js/fields.js; tests/fixtures/fields.json keeps the versions in step.

data class Reading(val label: String, val value: String)
data class Section(val title: String, val rows: List<Reading>)
data class Description(val sections: List<Section>, val missing: List<String>)

private typealias Format = (List<JsonElement?>) -> String?
private class Row(val label: String, val keys: List<String>, val format: Format)

private val SOURCES = mapOf(
    "adsb_icao" to "ADS-B transponder", "adsb_icao_nt" to "ADS-B, not a transponder", "adsr_icao" to "ADS-B rebroadcast",
    "tisb_icao" to "TIS-B", "adsc" to "ADS-C by satellite", "mlat" to "Multilateration", "other" to "Other",
    "mode_s" to "Mode S, no position", "adsb_other" to "ADS-B, non-ICAO address",
    "adsr_other" to "ADS-B rebroadcast, non-ICAO address", "tisb_other" to "TIS-B, non-ICAO address",
    "tisb_trackfile" to "TIS-B radar track",
)
private val CATEGORIES = mapOf(
    "A0" to "not specified", "A1" to "light", "A2" to "small", "A3" to "large", "A4" to "high vortex", "A5" to "heavy",
    "A6" to "high performance", "A7" to "rotorcraft", "B0" to "not specified", "B1" to "glider", "B2" to "lighter than air",
    "B3" to "parachutist", "B4" to "ultralight", "B6" to "drone", "B7" to "space vehicle", "C0" to "not specified",
    "C1" to "emergency vehicle", "C2" to "service vehicle", "C3" to "point obstacle", "C4" to "cluster obstacle",
    "C5" to "line obstacle",
)
private val EMERGENCIES = mapOf(
    "none" to "None", "general" to "General emergency", "lifeguard" to "Medical flight", "minfuel" to "Minimum fuel",
    "nordo" to "No radio", "unlawful" to "Unlawful interference", "downed" to "Downed aircraft", "reserved" to "Reserved",
)
private val MODES = mapOf(
    "autopilot" to "Autopilot", "vnav" to "VNAV", "althold" to "Altitude hold", "approach" to "Approach",
    "lnav" to "LNAV", "tcas" to "TCAS",
)
private val FLAGS = listOf(1 to "Military", 2 to "Interesting", 4 to "PIA", 8 to "LADD")
private val SIL_TYPES = mapOf("unknown" to "Unknown", "perhour" to "Per flight hour", "persample" to "Per sample")
private val NAC_P = listOf(
    "unknown", "under 10 nmi", "under 4 nmi", "under 2 nmi", "under 1 nmi", "under 0.5 nmi", "under 0.3 nmi",
    "under 0.1 nmi", "under 0.05 nmi", "under 30 m", "under 10 m", "under 3 m",
)
private val NAC_V = listOf("unknown", "under 10 m/s", "under 3 m/s", "under 1 m/s", "under 0.3 m/s")
private val RISK = listOf("unknown", "1 in 1,000", "1 in 100,000", "1 in 10 million")
private val GVA = listOf("unknown", "under 150 m", "under 45 m")

internal fun JsonElement?.number(): Double? =
    (this as? JsonPrimitive)?.takeIf { !it.isString }?.content?.toDoubleOrNull()?.takeIf { it.isFinite() }

internal fun JsonElement?.string(): String? = (this as? JsonPrimitive)?.takeIf { it.isString }?.content

private fun JsonElement?.text(): String? = string()?.trim()?.ifEmpty { null }

// BigDecimal rounds the exact value half up, as JavaScript's toFixed does.
private fun fixed(value: Double, digits: Int): String =
    BigDecimal(abs(value)).setScale(digits, RoundingMode.HALF_UP).toPlainString()

internal fun formatNumber(value: Double, digits: Int = 0): String {
    val text = fixed(value, digits)
    val whole = text.substringBefore('.')
    val grouped = whole.reversed().chunked(3).joinToString(",").reversed() + text.drop(whole.length)
    return if (value < 0 && text.any { it in '1'..'9' }) "-$grouped" else grouped
}

private fun unit(suffix: String, digits: Int = 0): Format = { (value) -> value.number()?.let { formatNumber(it, digits) + suffix } }

private fun signed(suffix: String, digits: Int = 0): Format = { (value) ->
    value.number()?.let {
        val text = formatNumber(it, digits)
        (if (it > 0 && text.any { c -> c in '1'..'9' }) "+" else "") + text + suffix
    }
}

private val text: Format = { (value) -> value.text() }
private fun named(names: Map<String, String>): Format = { (value) -> value.text()?.let { names[it] ?: it } }

private fun level(names: List<String> = emptyList()): Format = { (value) ->
    value.number()?.let { number ->
        val name = if (number % 1.0 == 0.0) names.getOrNull(number.toInt()) else null
        plainNumber(number) + (name?.let { ", $it" } ?: "")
    }
}

private val yesNo: Format = { (value) ->
    val content = (value as? JsonPrimitive)?.takeIf { !it.isString }?.content
    when {
        content == "true" || value.number() == 1.0 -> "Yes"
        content == "false" || value.number() == 0.0 -> "No"
        else -> null
    }
}

private fun coordinate(value: Double) = (if (value < 0) "-" else "") + fixed(value, 4)

private val coordinates: Format = { (lat, lon) ->
    val north = lat.number()
    val east = lon.number()
    if (north != null && east != null) "${coordinate(north)}, ${coordinate(east)}" else null
}

private val altitude: Format = { values -> if (values[0].string() == "ground") "On ground" else unit(" ft")(values) }

private fun list(names: Map<String, String> = emptyMap()): Format = { (value) ->
    (value as? JsonArray)?.joinToString(", ") { item -> item.string()?.let { names[it] ?: it } ?: stringify(item) }
        ?.ifEmpty { "None" }
}

private val degrees: Format = { (value) -> value.number()?.let { "${Math.floorMod(Math.round(it), 360L)}°" } }

private val flags: Format = { (value) ->
    value.number()?.let { number ->
        FLAGS.filter { (bit, _) -> number.toLong() and bit.toLong() != 0L }.joinToString(", ") { it.second }.ifEmpty { "None" }
    }
}

private val roll: Format = { (value) ->
    value.number()?.let {
        val size = formatNumber(abs(it), 1)
        if (size == "0.0") "Level" else "$size° ${if (it < 0) "left" else "right"}"
    }
}

private val UTC: DateTimeFormatter = DateTimeFormatter.ofPattern("uuuu-MM-dd HH:mm 'UTC'").withZone(ZoneOffset.UTC)
private const val MAX_DATE_SECONDS = 8.64e12

private val utc: Format = { (value) ->
    value.number()?.takeIf { abs(it) <= MAX_DATE_SECONDS }?.let { UTC.format(Instant.ofEpochMilli((it * 1000).toLong())) }
}

private val lastPosition: Format = { (value) ->
    (value as? JsonObject)?.let { position ->
        val place = coordinates(listOf(position["lat"], position["lon"]))
        val age = position["seen_pos"].number()
        if (place != null && age != null) "$place, ${formatNumber(age)} s old" else place
    }
}

private val category: Format = { (value) -> value.text()?.let { code -> CATEGORIES[code]?.let { "$code, $it" } ?: code } }

private val radius: Format = { values -> if (values[0].number() == 0.0) "Unknown" else unit(" m")(values) }

private fun row(label: String, format: Format, vararg keys: String) = Row(label, keys.toList(), format)

private val SECTIONS = listOf(
    "Altitude and speed" to listOf(
        row("Barometric altitude", altitude, "alt_baro"),
        row("Geometric altitude", unit(" ft"), "alt_geom"),
        row("Barometric climb rate", signed(" ft/min"), "baro_rate"),
        row("Geometric climb rate", signed(" ft/min"), "geom_rate"),
        row("Ground speed", unit(" kt"), "gs"),
        row("Indicated airspeed", unit(" kt"), "ias"),
        row("True airspeed", unit(" kt"), "tas"),
        row("Mach", unit("", 3), "mach"),
    ),
    "Direction" to listOf(
        row("Ground track", degrees, "track"),
        row("Calculated track", degrees, "calc_track"),
        row("True heading", degrees, "true_heading"),
        row("Magnetic heading", degrees, "mag_heading"),
        row("Turn rate", signed("°/s", 2), "track_rate"),
        row("Bank angle", roll, "roll"),
    ),
    "Autopilot settings" to listOf(
        row("Selected altitude", unit(" ft"), "nav_altitude_mcp"),
        row("FMS altitude", unit(" ft"), "nav_altitude_fms"),
        row("Selected heading", degrees, "nav_heading"),
        row("Altimeter setting", unit(" hPa", 1), "nav_qnh"),
        row("Modes on", list(MODES), "nav_modes"),
    ),
    "Weather, calculated" to listOf(
        row("Wind from", degrees, "wd"),
        row("Wind speed", unit(" kt"), "ws"),
        row("Outside air", unit(" °C"), "oat"),
        row("Total air", unit(" °C"), "tat"),
    ),
    "Identity and status" to listOf(
        row("Aircraft", text, "desc"),
        row("Category", category, "category"),
        row("Emergency", named(EMERGENCIES), "emergency"),
        row("Alert", yesNo, "alert"),
        row("Ident", yesNo, "spi"),
        row("Collision advisory", text, "acas_ra"),
        row("Database flags", flags, "dbFlags"),
        row("ADS-B version", level(), "version"),
    ),
    "Position" to listOf(
        row("Coordinates", coordinates, "lat", "lon"),
        row("Position age at update", unit(" s", 1), "seen_pos"),
        row("Distance from map center", unit(" nmi", 1), "dst"),
        row("Bearing from map center", degrees, "dir"),
        row("Last known position", lastPosition, "lastPosition"),
        row("Estimated position", coordinates, "rr_lat", "rr_lon"),
        row("GPS last reliable", utc, "gpsOkBefore"),
        row("GPS last reliable at", coordinates, "gpsOkLat", "gpsOkLon"),
    ),
    "Reception" to listOf(
        row("Source", named(SOURCES), "type"),
        row("Signal strength", unit(" dBFS", 1), "rssi"),
        row("Messages received", unit(""), "messages"),
        row("Last message at update", unit(" s", 1), "seen"),
        row("From multilateration", list(), "mlat"),
        row("From TIS-B", list(), "tisb"),
    ),
    "Accuracy and integrity" to listOf(
        row("Position accuracy (NACp)", level(NAC_P), "nac_p"),
        row("Velocity accuracy (NACv)", level(NAC_V), "nac_v"),
        row("Altitude accuracy (GVA)", level(GVA), "gva"),
        row("Position integrity (NIC)", level(), "nic"),
        row("Containment radius", radius, "rc"),
        row("Altitude cross-check", level(listOf("not checked", "checked")), "nic_baro"),
        row("Source integrity (SIL)", level(RISK), "sil"),
        row("SIL basis", named(SIL_TYPES), "sil_type"),
        row("Design assurance (SDA)", level(RISK), "sda"),
    ),
)

// The first five are shown in the strip above the sections.
private val KNOWN = setOf("hex", "flight", "r", "t", "squawk") + SECTIONS.flatMap { (_, rows) -> rows.flatMap { it.keys } }

fun describeAircraft(raw: JsonObject): Description {
    val missing = mutableListOf<String>()
    val sections = SECTIONS.map { (title, rows) ->
        Section(title, rows.mapNotNull { row ->
            val values = row.keys.map { key -> raw[key].takeIf { it !is JsonNull } }
            if (values.all { it == null }) {
                missing += row.label
                null
            } else {
                // Anything the formatter does not recognize is shown as sent rather than hidden.
                Reading(row.label, row.format(values) ?: plain(if (values.size > 1) JsonArray(values.map { it ?: JsonNull }) else values[0]!!))
            }
        })
    }
    // Fields added to the feed later still appear, under their original names.
    val extra = raw.filter { (key, value) -> key !in KNOWN && value !is JsonNull }.toSortedMap().map { (key, value) -> Reading(key, plain(value)) }
    return Description((sections + Section("Other fields", extra)).filter { it.rows.isNotEmpty() }, missing)
}

fun isEmergency(raw: JsonObject): Boolean {
    val emergency = raw["emergency"].takeIf { it !is JsonNull }
    return raw["squawk"].string() in setOf("7500", "7600", "7700") ||
        (emergency != null && emergency.string() !in setOf("none", "reserved", ""))
}

private fun plain(value: JsonElement): String = (value.string()?.trim() ?: stringify(value)).ifEmpty { "Empty" }

private fun plainNumber(value: Double): String =
    if (value == 0.0) "0" else BigDecimal(value.toString()).stripTrailingZeros().toPlainString()

private fun stringify(value: JsonElement): String = when (value) {
    is JsonObject -> value.entries.joinToString(",", "{", "}") { (key, item) -> "${JsonPrimitive(key)}:${stringify(item)}" }
    is JsonArray -> value.joinToString(",", "[", "]") { stringify(it) }
    is JsonPrimitive -> value.number()?.let(::plainNumber) ?: value.toString()
}
