package io.github.advik1710.airscope

import java.util.concurrent.TimeUnit
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.OkHttpClient
import okhttp3.Request

data class Photo(val src: String, val link: String, val author: String)

/** A photo of the same aircraft type, in the manufacturer's livery. */
data class TypePhoto(
    val file: String,
    val name: String,
    val author: String,
    val license: String,
    val licenseUrl: String,
    val source: String,
    val exact: Boolean,
) {
    val caption: String
        get() = if (exact) "$name in manufacturer livery, not this aircraft" else "Closest match: $name in manufacturer livery"
}

class TypePhotos(json: String) {
    private val root = Json.parseToJsonElement(json) as JsonObject

    fun forType(type: String): TypePhoto? {
        val code = type.trim().uppercase()
        val exact = root.child("exact")?.get(code).string()
        val slug = exact ?: root.child("closest")?.get(code).string() ?: return null
        val photo = root.child("photos")?.child(slug) ?: return null
        fun text(key: String) = photo[key].string().orEmpty()
        return TypePhoto("$slug.webp", text("name"), text("author"), text("license"), text("licenseUrl"), text("source"), exact != null)
    }
}

/**
 * Prefer the registration. An ICAO24 address can be reassigned to another airframe, so it is only
 * used when the feed has no registration. Addresses starting with "~" are not real ICAO24 codes.
 */
fun photoPath(registration: String, hex: String): String? {
    val reg = registration.trim().uppercase()
    if (Regex("[A-Z0-9-]{2,12}").matches(reg)) return "reg/$reg"
    val code = hex.trim().uppercase()
    return if (Regex("[0-9A-F]{6}").matches(code)) "hex/$code" else null
}

/** The photo may only be shown with its credit and its link, so all three are required. */
fun parsePhoto(data: JsonElement): Photo? {
    val photo = ((data as? JsonObject)?.get("photos") as? JsonArray)?.firstOrNull() as? JsonObject ?: return null
    val image = photo.child("thumbnail_large")?.get("src").string() ?: photo.child("thumbnail")?.get("src").string()
    val src = safeUrl(image, "plnspttrs.net") ?: return null
    val link = safeUrl(photo["link"].string(), "planespotters.net") ?: return null
    val author = photo["photographer"].string()?.trim()?.ifEmpty { null } ?: return null
    return Photo(src, link, author)
}

private fun JsonObject.child(key: String): JsonObject? = get(key) as? JsonObject

private fun safeUrl(value: String?, domain: String): String? {
    val url = value?.toHttpUrlOrNull() ?: return null
    val known = url.host == domain || url.host.endsWith(".$domain")
    return if (url.isHttps && known) url.toString() else null
}

class PhotoApi(
    client: OkHttpClient,
    private val clock: () -> Long,
    private val userAgent: String,
    private val source: String = "https://api.planespotters.net/pub/photos",
) {
    private class Cached(val photo: Photo?, val at: Long)

    private val client = client.newBuilder().callTimeout(8, TimeUnit.SECONDS).build()
    private val cache = object : LinkedHashMap<String, Cached>() {
        override fun removeEldestEntry(eldest: MutableMap.MutableEntry<String, Cached>) = size > 200
    }
    private var pausedUntil = Long.MIN_VALUE

    /** Call from one thread. Throws when the lookup itself fails. */
    suspend fun find(registration: String, hex: String): Photo? {
        val path = photoPath(registration, hex) ?: return null
        cache[path]?.let { if (clock() - it.at < CACHE_MS) return it.photo }
        if (clock() < pausedUntil) return null
        val reply = get("$source/$path")
        if (reply.code == 429) pausedUntil = clock() + PAUSE_MS
        if (!reply.ok) return null
        val photo = parsePhoto(parseJson(reply.body))
        cache.remove(path)
        cache[path] = Cached(photo, clock())
        return photo
    }

    suspend fun image(photo: Photo): ByteArray? = get(photo.src).takeIf { it.ok }?.body

    private suspend fun get(url: String) = client.fetch(Request.Builder().url(url).header("User-Agent", userAgent).build())

    private companion object {
        const val CACHE_MS = 12 * 60 * 60 * 1000L
        const val PAUSE_MS = 60_000L
    }
}
