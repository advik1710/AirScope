package io.github.advik1710.airscope

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class MapDataTest {
    @Test fun glidesTheShortWayAndEndsOnTarget() {
        val from = Spot(10.0, 179.0)
        val to = Spot(20.0, -179.0)
        assertEquals(from, glide(from, to, 0.0))
        assertEquals(18.75, glide(from, to, 0.5).lat, 1e-9)
        assertEquals(180.75, glide(from, to, 0.5).lon, 1e-9)
        assertEquals(to, glide(from, to, 1.0))
    }

    @Test fun centersBesideThePanel() {
        val spot = Spot(50.0, 6.0)
        val same = centerFor(spot, 8.0, 0.0, 0.0)
        assertEquals(50.0, same.lat, 1e-9)
        assertEquals(6.0, same.lon, 1e-9)
        // At zoom 0 the world is 512 dp wide, so 128 dp is a quarter of it.
        assertEquals(96.0, centerFor(spot, 0.0, 128.0, 0.0).lon, 1e-9)
        assertEquals(-66.51326, centerFor(Spot(0.0, 0.0), 0.0, 0.0, 128.0).lat, 1e-4)
        assertTrue("the center moves south, so the aircraft moves up", centerFor(spot, 8.0, 0.0, 100.0).lat < 50)
    }

    @Test fun retriesSoonThenLessOften() {
        assertEquals(listOf(15_000L, 30_000L, 60_000L, 120_000L, 180_000L, 180_000L), listOf(1, 2, 3, 4, 5, 100).map(::retryDelay))
    }

    @Test fun asksForASmallerAreaWhenZoomedIn() {
        assertEquals(listOf(250.0, 220.0, 160.0, 90.0, 45.0), listOf(2.9, 3.0, 5.0, 7.0, 9.0).map { Area(0.0, 0.0, it).radius })
    }

    @Test fun recolorsOnlyKnownLayers() {
        val style = Json.parseToJsonElement(
            """{"version":8,"layers":[{"id":"water","type":"fill","paint":{"fill-color":"red","fill-opacity":1}},
            {"id":"place_city","type":"symbol"},{"id":"road","type":"line","paint":{"line-color":"red"}}]}""",
        ) as JsonObject
        val expected = Json.parseToJsonElement(
            """{"version":8,"layers":[{"id":"water","type":"fill","paint":{"fill-color":"#0d0e10","fill-opacity":1}},
            {"id":"place_city","type":"symbol","paint":{"text-color":"#96969c","text-halo-color":"#1d1e21"}},
            {"id":"road","type":"line","paint":{"line-color":"red"}}]}""",
        )
        assertEquals(expected, repaint(style))
        assertEquals("a real style parses", 1, (repaint(Json.parseToJsonElement(BLANK_STYLE) as JsonObject)["layers"] as List<*>).size)
    }
}
