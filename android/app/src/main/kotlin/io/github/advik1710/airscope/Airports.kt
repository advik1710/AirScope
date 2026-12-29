package io.github.advik1710.airscope

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonPrimitive

/** Airports appear in steps, so a wide view is not covered in pins. The website and the Windows app use the same zoom levels. */
enum class AirportSize(val zoom: Float) { LARGE(6f), MEDIUM(8f), SMALL(10f) }

const val AIRPORT_NAME_ZOOM = 11f

/** Large and medium airports. */
const val AIRPORTS = "airports"

/** Small ones, in a much larger file that is only read once the map is close enough to show them. */
const val AIRFIELDS = "airfields"

/** Rows are [ICAO or local code, IATA code, name, latitude, longitude, size], as scripts/export-airports.mjs writes them. */
fun airportGeoJson(rows: String): String = buildString {
    append("""{"type":"FeatureCollection","features":[""")
    (Json.parseToJsonElement(rows) as JsonArray).forEachIndexed { index, item ->
        val (code, iata, name, lat, lon) = item as JsonArray
        val shown = if (iata.string().isNullOrEmpty()) code else iata
        val size = item[5] as JsonPrimitive
        if (index > 0) append(',')
        // Printing a JSON value also escapes it.
        append("""{"type":"Feature","properties":{"code":$shown,"name":$name,"size":$size},"geometry":{"type":"Point","coordinates":[$lon,$lat]}}""")
    }
    append("]}")
}
