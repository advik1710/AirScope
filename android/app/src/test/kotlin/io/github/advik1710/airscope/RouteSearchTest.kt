package io.github.advik1710.airscope

import java.io.File
import kotlinx.coroutines.runBlocking
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.boolean
import kotlinx.serialization.json.double
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import okhttp3.OkHttpClient
import okhttp3.mockwebserver.Dispatcher
import okhttp3.mockwebserver.MockResponse
import okhttp3.mockwebserver.MockWebServer
import okhttp3.mockwebserver.RecordedRequest
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertThrows
import org.junit.Assert.assertTrue
import org.junit.Test

class RouteSearchTest {
    // The website and the Windows app run the same cases.
    private val cases = Json.parseToJsonElement(File("../../tests/fixtures/route-search.json").readText()).jsonObject
    private fun asset(name: String) = File("../../assets/airports/$name").readText()

    /** Runs [block] against a server that gives each path its own answer, and returns the paths that were asked for. */
    private fun serve(answers: Map<String, MockResponse>, worker: Boolean = false, block: suspend (RouteSearch, AircraftApi) -> Unit): List<String> {
        val asked = mutableListOf<String>()
        MockWebServer().use { server ->
            server.dispatcher = object : Dispatcher() {
                override fun dispatch(request: RecordedRequest): MockResponse {
                    synchronized(asked) { asked += request.path!! }
                    return answers[request.path] ?: MockResponse().setResponseCode(404)
                }
            }
            val base = server.url("").toString().removeSuffix("/")
            val api = AircraftApi(OkHttpClient(), { System.nanoTime() / 1_000_000 }, base, spacingMs = 0, defaultWorker = base)
            if (worker) api.worker = base
            runBlocking { block(RouteSearch(OkHttpClient(), api, "AirScope", "$base/routes", ::asset), api) }
        }
        return asked
    }

    @Test fun recognizesRoutes() {
        for (case in cases.getValue("queries").jsonArray.map { it.jsonObject }) {
            assertEquals("$case", (case["codes"] as? JsonArray)?.map { it.string() }, routeQuery(case["text"].string()!!))
        }
    }

    @Test fun showsOnlyAircraftFlyingTheRoute() {
        fun spot(item: JsonObject) = Spot(item.getValue("lat").jsonPrimitive.double, item.getValue("lon").jsonPrimitive.double)
        val airports = cases.getValue("airports").jsonObject
        for (case in cases.getValue("live").jsonArray.map { it.jsonObject }) {
            val plane = case.getValue("aircraft").jsonObject
            fun airport(key: String) = spot(airports.getValue(case[key].string()!!).jsonObject)
            val shown = onRoute(airport("from"), airport("to"), spot(plane), plane["heading"]?.jsonPrimitive?.double, plane["altitude"].string() == "ground")
            assertEquals(case["name"].string(), case.getValue("shown").jsonPrimitive.boolean, shown)
        }
    }

    @Test fun findsAirportsByEitherCode() {
        serve(emptyMap()) { search, _ ->
            val (heathrow, kennedy, nowhere) = search.places(listOf("LHR", "KJFK", "QQQ"))
            assertEquals("EGLL" to "LHR", heathrow!!.icao to heathrow.code)
            assertEquals("KJFK" to "JFK", kennedy!!.icao to kennedy.code)
            assertNull(nowhere)
        }
    }

    @Test fun looksUpListedCallsigns() {
        fun plane(hex: String, callsign: String, heading: Int) = """{"hex":"$hex","flight":"$callsign","lat":53,"lon":-30,"track":$heading,"alt_baro":36000}"""
        val answers = mapOf(
            "/routes/EG.json" to MockResponse().setBody("""{"EGLL":{"KJFK":"BAW117 VIR3"}}"""),
            "/v2/callsign/BAW117,VIR3" to MockResponse().setBody("""{"ac":[${plane("400001", "BAW117", 270)},${plane("400002", "VIR3", 85)}]}"""),
        )
        val asked = serve(answers) { search, _ ->
            val (from, to) = search.places(listOf("LHR", "JFK")).map { it!! }
            assertEquals(listOf("BAW117"), search.live(from, to).map { it.callsign })
            assertTrue(search.live(from, to.copy(icao = "ZZZZ")).isEmpty())
            // No file exists for this region.
            assertTrue(search.live(to, from).isEmpty())
        }
        assertEquals(1, asked.count { it == "/routes/EG.json" })
    }

    @Test fun asksForAtMost100CallsignsAtOnce() {
        val asked = serve(emptyMap()) { _, api -> api.callsigns(List(150) { "ABC$it" }) }
        assertEquals(listOf(100, 50), asked.map { it.split(",").size })
    }

    @Test fun readsTimetables() {
        val body = """{"flights":[{"number":"BA 117","airline":"British Airways","departs":"Wed 08:25","arrives":"Wed 11:20"},{"number":""}]}"""
        serve(mapOf("/api/schedule/EGLL/KJFK" to MockResponse().setBody(body), "/api/schedule/EGLL/LFPG" to MockResponse().setResponseCode(501), "/api/schedule/EGLL/EHAM" to MockResponse().setResponseCode(503), "/api/schedule/EGLL/EDDF" to MockResponse().setBody("<html>"))) { _, api ->
            assertEquals(listOf(Flight("BA 117", "British Airways", "Wed 08:25", "Wed 11:20")), api.schedule("EGLL", "KJFK"))
            assertNull(api.schedule("EGLL", "LFPG"))
            for (code in listOf("EHAM", "EDDF")) assertThrows(ApiError::class.java) { runBlocking { api.schedule("EGLL", code) } }
        }
    }

    @Test fun explainsAnOldWorker() {
        serve(mapOf("/api/v2/callsign/BAW117,VIR3" to MockResponse().setResponseCode(400)), worker = true) { _, api ->
            val error = assertThrows(ApiError::class.java) { runBlocking { api.callsigns(listOf("BAW117", "VIR3")) } }
            assertTrue(error.message!!.contains("out of date"))
        }
    }

    @Test fun reportsAMissingRouteList() {
        serve(mapOf("/routes/EG.json" to MockResponse().setResponseCode(500))) { search, _ ->
            val (from, to) = search.places(listOf("LHR", "JFK")).map { it!! }
            assertThrows(ApiError::class.java) { runBlocking { search.live(from, to) } }
        }
    }
}
