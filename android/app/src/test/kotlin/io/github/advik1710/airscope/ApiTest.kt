package io.github.advik1710.airscope

import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.SocketPolicy
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class ApiTest {
    private val server = MockWebServer()
    private var skipped = 0L
    private val clock = { System.nanoTime() / 1_000_000 + skipped }
    private val one = """{"ac":[{"hex":"ABC123","flight":"TEST1  ","lat":50,"lon":6}]}"""

    @After fun stop() = server.shutdown()

    private fun api(spacing: Long = 0, timeout: Long = 5000) =
        AircraftApi(OkHttpClient(), clock, server.url("/").toString().removeSuffix("/"), spacing, timeout)

    private fun answer(code: Int, body: String = "") = server.enqueue(MockResponse().setResponseCode(code).setBody(body))
    private fun paths() = List(server.requestCount) { server.takeRequest().path }
    private fun failure(block: suspend () -> Unit) = assertThrows(ApiError::class.java) { runBlocking { block() } }

    @Test fun asksForABoundedArea() = runBlocking {
        answer(200, one); answer(200, one)
        val api = api()
        assertEquals("TEST1", api.nearby(50.12345, -6.0, 900.0).single().displayName)
        api.nearby(0.0, 0.0, 0.2)
        assertEquals(listOf("/v2/point/50.123/-6.000/250", "/v2/point/0.000/0.000/1"), paths())
    }

    @Test fun picksTheSearchEndpoint() = runBlocking {
        val api = api()
        repeat(4) { answer(200, one) }
        answer(404); answer(200, one); answer(404)
        api.search("ABC123"); api.search("reg: abc123"); api.search("d-abcd"); api.search("ba 12!")
        assertEquals(1, api.search("n123ab").size)
        assertTrue(api.search("NOPE1").isEmpty())
        assertTrue(api.search(" !! ").isEmpty())
        assertEquals(
            listOf("/v2/hex/abc123", "/v2/reg/ABC123", "/v2/reg/D-ABCD", "/v2/callsign/BA%2012",
                "/v2/callsign/N123AB", "/v2/reg/N123AB", "/v2/callsign/NOPE1"),
            paths(),
        )
    }

    @Test fun waitsAfterARateLimit() {
        server.enqueue(MockResponse().setResponseCode(429).setHeader("Retry-After", "7"))
        val api = api()
        assertEquals(7.0, failure { api.nearby(1.0, 1.0, 50.0) }.retryAfter!!, 0.0)
        assertTrue(failure { api.search("TEST1") }.retryAfter!! in 1.0..7.0)
        assertEquals("nothing is sent during the pause", 1, server.requestCount)
        skipped = 8000
        answer(200, one)
        assertEquals(1, runBlocking { api.nearby(1.0, 1.0, 50.0) }.size)
    }

    @Test fun rateLimitDefaultsToAMinuteAndEndsWithTheConnection() {
        answer(429)
        val api = api()
        assertEquals(60.0, failure { api.nearby(1.0, 1.0, 50.0) }.retryAfter!!, 0.0)
        api.worker = ""
        answer(200, one)
        assertEquals(1, runBlocking { api.nearby(1.0, 1.0, 50.0) }.size)
    }

    @Test fun explainsFailures() {
        val api = api(timeout = 400)
        answer(503); answer(400); answer(200, "<html>")
        server.enqueue(MockResponse().setSocketPolicy(SocketPolicy.NO_RESPONSE))
        val messages = List(4) { failure { api.nearby(1.0, 1.0, 50.0) }.message }
        assertEquals("The aircraft data source is temporarily unavailable.", messages[0])
        assertEquals("Aircraft request failed (400).", messages[1])
        assertTrue(messages[2]!!.startsWith("Could not reach"))
        assertTrue(messages[3]!!.startsWith("The request timed out"))
        api.worker = "https://not a host"
        assertEquals("Could not reach the aircraft data source. Check your connection or try again shortly.", failure { api.nearby(1.0, 1.0, 50.0) }.message)
    }

    @Test fun spacesRequests() = runBlocking {
        repeat(3) { answer(200, one) }
        val api = api(spacing = 150)
        val start = clock()
        List(3) { async { api.nearby(1.0, 1.0, 50.0) } }.awaitAll()
        assertTrue(clock() - start >= 300)
    }

    @Test fun checksWorkerAddresses() {
        assertEquals("https://a.example", cleanWorkerUrl(" https://a.example/ "))
        assertEquals("", cleanWorkerUrl("  "))
        assertThrows(IllegalArgumentException::class.java) { cleanWorkerUrl("http://a.example") }
    }

    @Test fun readsAircraft() {
        val list = parseAircraft(Json.parseToJsonElement("""{"ac":[
            {"hex":" AbC123 ","r":"D-ABCD","lat":50,"lon":6,"alt_baro":"ground","seen":9,"seen_pos":2.5},
            {"hex":"b","lat":1,"lon":2,"alt_baro":"30000","track":90},
            {"hex":"c","lat":"1","lon":2}, {"hex":"d","lat":91,"lon":2}, {"hex":null,"lat":1,"lon":2}, {"hex":"e"}, 5]}"""), 1000)
        assertEquals(listOf("abc123", "b"), list.map { it.hex })
        assertEquals("D-ABCD", list[0].displayName)
        assertEquals(Band.GROUND, list[0].band)
        assertEquals("On ground", list[0].altitudeText)
        assertEquals(4.5, list[0].age(3000)!!, 1e-9)
        assertEquals("B", list[1].displayName)
        assertEquals(Band.CRUISE, list[1].band)
        assertEquals("30,000 ft", list[1].altitudeText)
        assertNull(list[1].age(3000))
        assertTrue(parseAircraft(Json.parseToJsonElement("[]"), 0).isEmpty())
        assertFalse(leftArea(list[0], 50.0, 6.0, 90.0))
        assertTrue(leftArea(list[0], 52.0, 6.0, 90.0))
    }

    @Test fun describesAges() {
        assertEquals(
            listOf("Age unavailable", "Age unavailable", "59 sec ago", "1 min ago", "2 hr ago"),
            listOf(null, -1.0, 59.9, 61.0, 7300.0).map(::formatAge),
        )
    }
}
