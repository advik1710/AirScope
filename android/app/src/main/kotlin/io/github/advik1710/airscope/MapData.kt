package io.github.advik1710.airscope

import kotlin.math.PI
import kotlin.math.atan
import kotlin.math.ln
import kotlin.math.pow
import kotlin.math.sinh
import kotlin.math.tan
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive

data class Area(val lat: Double, val lon: Double, val zoom: Double) {
    /** In nautical miles. The provider caps lookups at 250. */
    val radius: Double
        get() = when {
            zoom < 3 -> 250.0
            zoom < 5 -> 220.0
            zoom < 7 -> 160.0
            zoom < 9 -> 90.0
            else -> 45.0
        }
}

data class Spot(val lat: Double, val lon: Double)

fun wrapLongitude(lon: Double): Double = ((lon + 180) % 360 + 360) % 360 - 180

/** A point on the way between two positions, easing out and taking the short way around the globe. */
fun glide(from: Spot, to: Spot, progress: Double): Spot {
    if (progress >= 1) return to
    val eased = 1 - (1 - progress.coerceAtLeast(0.0)).pow(3)
    return Spot(from.lat + (to.lat - from.lat) * eased, from.lon + wrapLongitude(to.lon - from.lon) * eased)
}

/** The map center that shows [spot] moved left by [left] and up by [up], both in dp. */
fun centerFor(spot: Spot, zoom: Double, left: Double, up: Double): Spot {
    val world = 512 * 2.0.pow(zoom)
    val y = 0.5 - ln(tan(PI / 4 + Math.toRadians(spot.lat) / 2)) / (2 * PI) + up / world
    val lat = Math.toDegrees(atan(sinh(PI * (1 - 2 * y))))
    return Spot(lat, wrapLongitude(spot.lon + left / world * 360))
}

/** A phone often reconnects within seconds, so try again soon, then less and less often. */
fun retryDelay(failures: Int): Long = (15_000L shl (failures - 1).coerceIn(0, 4)).coerceAtMost(REFRESH_MS)

/** Shown until the real style has loaded, so aircraft never wait for the map images. */
const val BLANK_STYLE =
    """{"version":8,"sources":{},"layers":[{"id":"background","type":"background","paint":{"background-color":"#1d1e21"}}]}"""

/** The stock dark style draws land and sea almost the same black. Separate them so coastlines read. */
fun repaint(style: JsonObject): JsonObject {
    val land = "#1d1e21"
    val wood = "#212326"
    val water = "#0d0e10"
    val border = "#4a4b51"
    val paint = mapOf(
        "background" to ("background-color" to land), "water" to ("fill-color" to water),
        "landuse_park" to ("fill-color" to wood), "landcover_wood" to ("fill-color" to wood),
        "landuse_residential" to ("fill-color" to "#232427"), "boundary_state" to ("line-color" to "#35363b"),
        "boundary_country_z0-4" to ("line-color" to border), "boundary_country_z5-" to ("line-color" to border),
    )

    fun recolor(layer: JsonElement): JsonElement {
        val fields = layer as? JsonObject ?: return layer
        val id = fields["id"].string().orEmpty()
        val isLabel = fields["type"].string() == "symbol"
        val changes = when {
            isLabel && id.startsWith("place") -> mapOf("text-color" to "#96969c", "text-halo-color" to land)
            isLabel && id.startsWith("water_name") -> mapOf("text-color" to "#6d747d", "text-halo-color" to water)
            else -> paint[id]?.let { mapOf(it) } ?: return layer
        }
        val old = fields["paint"] as? JsonObject ?: emptyMap()
        return JsonObject(fields + ("paint" to JsonObject(old + changes.mapValues { JsonPrimitive(it.value) })))
    }

    val layers = style["layers"] as? JsonArray ?: throw IllegalArgumentException("The map style has no layers.")
    return JsonObject(style + ("layers" to JsonArray(layers.map(::recolor))))
}
