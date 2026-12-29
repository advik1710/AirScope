package io.github.advik1710.airscope

import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.SerializationException
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class RoutesTest {
    // The website and the Windows app run the same cases.
    private val cases = Json.parseToJsonElement(File("../../tests/fixtures/routes.json").readText()).jsonObject
    private val body = """{"_airports":[{"iata":"VCE","icao":"LIPZ","name":"Venice","lat":45.505,"lon":12.352},{"iata":"","icao":"EGLL","location":"London","lat":51.471,"lon":-0.462}]}"""

    private fun parse(text: String) = parseRoute(Json.parseToJsonElement(text))

    @Test fun onlyAirlineCallsignsAreLookedUp() {
        for (case in cases.getValue("paths").jsonArray.map { it.jsonObject }) {
            assertEquals("$case", case["path"].string(), routePath(case["callsign"].string().orEmpty()))
        }
    }

    @Test fun findsTheLegBeingFlown() {
        val airports = cases.getValue("airports").jsonObject
        for (case in cases.getValue("legs").jsonArray.map { it.jsonObject }) {
            val stops = case.getValue("stops").jsonArray.map { code ->
                val at = airports.getValue(code.string()!!).jsonObject
                Stop(code.string()!!, "", at.getValue("lat").jsonPrimitive.double, at.getValue("lon").jsonPrimitive.double)
            }
            val plane = case.getValue("aircraft").jsonObject
            fun number(key: String) = plane.getValue(key).jsonPrimitive.double
            val heading = if ("heading" in plane) number("heading") else null
            val leg = currentLeg(stops, Spot(number("lat"), number("lon")), heading, plane["altitude"].string() == "ground")
            assertEquals(case["name"].string(), (case["leg"] as? JsonArray)?.map { it.string() }, leg?.let { listOf(it.from.code, it.to.code) })
        }
    }

    @Test fun everyStopMustBePlaced() {
        assertEquals(listOf("VCE" to "Venice", "EGLL" to "London"), parse(body)!!.map { it.code to it.name })
        assertNull(parse(body.replace("51.471", "null")))
        assertNull(parse("""{"_airports":[{"iata":"VCE","lat":45.5,"lon":12.3}]}"""))
        assertNull(parse("{}"))
    }

    @Test fun remembersAnswersAndPausesAfterARateLimit() = runBlocking {
        val server = MockWebServer()
        var now = 0L
        val api = RouteApi(OkHttpClient(), { now }, "AirScope", server.url("/routes").toString())
        server.enqueue(MockResponse().setBody(body))
        server.enqueue(MockResponse().setResponseCode(404))
        server.enqueue(MockResponse().setResponseCode(429))
        server.enqueue(MockResponse().setBody(body))
        repeat(2) { assertNotNull(api.find("BAW593")) }
        repeat(2) { assertNull(api.find("BAW594")) }
        repeat(2) { assertNull(api.find("BAW595")) }
        assertNull(api.find("N123AB"))
        assertEquals(3, server.requestCount)
        now = 60_001
        assertNotNull(api.find("BAW595"))
        assertEquals("/routes/BA/BAW593.json", server.takeRequest().path)
        server.shutdown()
    }

    @Test fun doesNotRememberAnAnswerThatIsNotJson() {
        val server = MockWebServer()
        val api = RouteApi(OkHttpClient(), { 0L }, "AirScope", server.url("/routes").toString())
        server.enqueue(MockResponse().setBody("<html>"))
        server.enqueue(MockResponse().setBody(body))
        assertThrows(SerializationException::class.java) { runBlocking { api.find("BAW593") } }
        assertNotNull(runBlocking { api.find("BAW593") })
        server.shutdown()
    }

    @Test fun everyAirportBecomesAPin() {
        for ((file, sizes) in listOf(AIRPORTS to setOf(0, 1), AIRFIELDS to setOf(2))) {
            val rows = File("../../assets/airports/$file.json").readText()
            val features = Json.parseToJsonElement(airportGeoJson(rows)).jsonObject.getValue("features").jsonArray
            assertEquals(Json.parseToJsonElement(rows).jsonArray.size, features.size)
            val properties = features.map { it.jsonObject.getValue("properties") as JsonObject }
            assertTrue(properties.all { !it["code"].string().isNullOrEmpty() && !it["name"].string().isNullOrEmpty() })
            assertEquals(sizes, properties.map { it.getValue("size").jsonPrimitive.double.toInt() }.toSet())
        }
        val row = """[["EGLL","LHR","A \"B\"",51.4,-0.4,0],["00AA","","C",1,2,2]]"""
        val made = Json.parseToJsonElement(airportGeoJson(row)).jsonObject.getValue("features").jsonArray.map { it.jsonObject }
        assertEquals(listOf("LHR", "00AA"), made.map { it.getValue("properties").jsonObject["code"].string() })
        assertEquals("[-0.4,51.4]", made[0].getValue("geometry").jsonObject["coordinates"].toString())
    }
}
