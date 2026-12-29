package io.github.advik1710.airscope

import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class PhotosTest {
    private fun body(src: String = "https://t.plnspttrs.net/1.jpg", link: String = "https://www.planespotters.net/photo/1", author: String = "A. Person") =
        """{"photos":[{"thumbnail_large":{"src":"$src"},"link":"$link","photographer":"$author"}]}"""

    private fun parse(text: String) = parsePhoto(Json.parseToJsonElement(text))

    @Test fun prefersTheRegistration() {
        assertEquals("reg/D-ABCD", photoPath("d-abcd", "abc123"))
        assertEquals("hex/ABC123", photoPath("", "abc123"))
        assertNull(photoPath("", "~abc12"))
    }

    @Test fun requiresCreditAndKnownHosts() {
        assertEquals("A. Person", parse(body())!!.author)
        assertNull(parse(body(src = "https://evilplnspttrs.net/1.jpg")))
        assertNull(parse(body(src = "http://t.plnspttrs.net/1.jpg")))
        assertNull(parse(body(link = "https://example.com/")))
        assertNull(parse(body(author = " ")))
        assertNull(parse("""{"photos":[]}"""))
    }

    @Test fun cachesAnswersAndPausesAfterARateLimit() = runBlocking {
        val server = MockWebServer()
        var now = 0L
        val api = PhotoApi(OkHttpClient(), { now }, "AirScope", server.url("/photos").toString())
        server.enqueue(MockResponse().setBody(body()))
        server.enqueue(MockResponse().setResponseCode(429))
        server.enqueue(MockResponse().setBody(body()))
        assertNotNull(api.find("D-ABCD", ""))
        assertNotNull(api.find("D-ABCD", ""))
        assertNull(api.find("D-ABCE", ""))
        assertNull(api.find("D-ABCE", ""))
        assertEquals(2, server.requestCount)
        now = 60_001
        assertNotNull(api.find("D-ABCE", ""))
        assertEquals("/photos/reg/D-ABCD", server.takeRequest().path)
        server.shutdown()
    }

    @Test fun doesNotCacheAnAnswerThatIsNotJson() {
        val server = MockWebServer()
        val api = PhotoApi(OkHttpClient(), { 0L }, "AirScope", server.url("/photos").toString())
        server.enqueue(MockResponse().setBody("<html>"))
        server.enqueue(MockResponse().setBody(body()))
        assertThrows(SerializationException::class.java) { runBlocking { api.find("D-ABCD", "") } }
        assertNotNull(runBlocking { api.find("D-ABCD", "") })
        server.shutdown()
    }

    @Test fun everyTypeHasACreditedPhotoFile() {
        val text = File("../../desktop/assets/type-photos.json").readText()
        val photos = TypePhotos(text)
        val root = Json.parseToJsonElement(text).jsonObject
        for ((group, exact) in listOf("exact" to true, "closest" to false)) {
            for (type in (root[group] as JsonObject).keys) {
                val photo = photos.forType(" ${type.lowercase()} ")!!
                assertEquals(type, exact, photo.exact)
                assertTrue(type, File("../../assets/aircraft/${photo.file}").isFile)
                assertTrue(type, listOf(photo.name, photo.author, photo.license, photo.source).all { it.isNotEmpty() })
            }
        }
        assertNull(photos.forType("ZZZZ"))
    }
}
