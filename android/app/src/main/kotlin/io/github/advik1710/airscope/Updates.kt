package io.github.advik1710.airscope

import java.util.concurrent.TimeUnit
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import okhttp3.OkHttpClient
import okhttp3.Request

const val RELEASES = "https://github.com/advik1710/AirScope/releases"
private const val FILE = "airscope.apk"

sealed interface UpdateState {
    data object Idle : UpdateState
    data object Checking : UpdateState
    data object Current : UpdateState
    data class Newer(val version: String, val url: String) : UpdateState
    data object Failed : UpdateState
}

private fun parts(version: String): List<Int>? {
    if (!Regex("[0-9]+\\.[0-9]+\\.[0-9]+").matches(version)) return null
    return version.split('.').map { it.toIntOrNull() ?: return null }
}

/** Null means the release cannot be understood. The Windows app follows the same rules in updates.rs. */
fun readRelease(release: JsonElement, current: String): UpdateState? {
    val fields = release as? JsonObject ?: return null
    val tag = fields["tag_name"].string() ?: return null
    val found = parts(tag.removePrefix("v")) ?: return null
    val installed = parts(current) ?: return null
    val assets = fields["assets"] as? JsonArray ?: return null
    val difference = found.zip(installed) { a, b -> a.compareTo(b) }.firstOrNull { it != 0 } ?: 0
    // A release may carry only the other app.
    if (difference <= 0 || assets.none { (it as? JsonObject)?.get("name").string() == FILE }) return UpdateState.Current
    return UpdateState.Newer(found.joinToString("."), "$RELEASES/download/$tag/$FILE")
}

class UpdateApi(
    client: OkHttpClient,
    private val userAgent: String,
    private val source: String = "https://api.github.com/repos/advik1710/AirScope/releases/latest",
) {
    private val client = client.newBuilder().callTimeout(12, TimeUnit.SECONDS).build()

    /** Throws when GitHub cannot be reached or sends something else. */
    suspend fun check(current: String): UpdateState {
        val reply = client.fetch(Request.Builder().url(source).header("User-Agent", userAgent).header("Accept", "application/vnd.github+json").build())
        return if (reply.ok) readRelease(parseJson(reply.body), current) ?: UpdateState.Failed else UpdateState.Failed
    }
}
