package io.github.advik1710.airscope

import java.io.IOException
import kotlin.coroutines.resume
import kotlin.coroutines.resumeWithException
import kotlinx.coroutines.suspendCancellableCoroutine
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonPrimitive
import okhttp3.Call
import okhttp3.Callback
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response

class Reply(val code: Int, val retryAfter: String?, val body: ByteArray) {
    val ok: Boolean get() = code in 200..299
}

/** Runs the request off the calling thread. Cancelling the coroutine cancels the request. */
suspend fun OkHttpClient.fetch(request: Request): Reply = suspendCancellableCoroutine { continuation ->
    val call = newCall(request)
    continuation.invokeOnCancellation { call.cancel() }
    call.enqueue(object : Callback {
        override fun onFailure(call: Call, e: IOException) {
            if (continuation.isActive) continuation.resumeWithException(e)
        }

        override fun onResponse(call: Call, response: Response) {
            val reply = try {
                response.use { Reply(it.code, it.header("Retry-After"), it.body?.bytes() ?: ByteArray(0)) }
            } catch (e: IOException) {
                return onFailure(call, e)
            }
            if (continuation.isActive) continuation.resume(reply)
        }
    })
}

/** The parser accepts a bare word such as `<html>` as a value, so a Wi-Fi login page would pass as an empty answer. */
fun parseJson(body: ByteArray): JsonElement {
    val element = Json.parseToJsonElement(body.decodeToString())
    if (element is JsonPrimitive) throw SerializationException("Expected an object or a list.")
    return element
}
