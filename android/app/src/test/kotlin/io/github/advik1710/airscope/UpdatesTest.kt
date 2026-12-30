package io.github.advik1710.airscope

import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Test

class UpdatesTest {
    private fun release(tag: String, files: List<String>) =
        """{"tag_name":"$tag","assets":[${files.joinToString(",") { """{"name":"$it"}""" }}]}"""

    // The Windows app runs the same cases.
    @Test fun findsNewerReleases() {
        for (case in Json.parseToJsonElement(File("../../tests/fixtures/updates.json").readText()).jsonArray.map { it.jsonObject }) {
            val tag = case["tag"].string()!!
            val body = release(tag, case.getValue("files").jsonArray.map { it.string()!! })
            val expected = when (val answer = case["answer"].string()!!) {
                "current" -> UpdateState.Current
                "unreadable" -> null
                else -> UpdateState.Newer(answer, "https://github.com/advik1710/AirScope/releases/download/$tag/airscope.apk")
            }
            assertEquals(case["name"].string(), expected, readRelease(Json.parseToJsonElement(body), case["current"].string()!!))
        }
        assertNull(readRelease(Json.parseToJsonElement("""{"message":"Not Found"}"""), "0.2.0"))
    }

    @Test fun reportsAFailedCheck() {
        val server = MockWebServer()
        val api = UpdateApi(OkHttpClient(), "AirScope", server.url("/latest").toString())
        server.enqueue(MockResponse().setResponseCode(403).setBody("{}"))
        server.enqueue(MockResponse().setBody("<html>"))
        server.enqueue(MockResponse().setBody(release("v0.3.0", listOf("airscope.apk"))))
        assertEquals(UpdateState.Failed, runBlocking { api.check("0.2.0") })
        assertThrows(SerializationException::class.java) { runBlocking { api.check("0.2.0") } }
        assertEquals(UpdateState.Current, runBlocking { api.check("0.3.0") })
        assertEquals("AirScope", server.takeRequest().getHeader("User-Agent"))
        server.shutdown()
    }

    @Test fun thisVersionCanBeCompared() {
        assertEquals(UpdateState.Current, readRelease(Json.parseToJsonElement(release("v0.0.0", emptyList())), BuildConfig.VERSION_NAME))
    }
}
