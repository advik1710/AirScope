package io.github.advik1710.airscope

import java.io.File
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test

class FieldsTest {
    // The website and the Windows app are tested against the same file.
    @Test fun matchesTheSharedFixture() {
        val cases = Json.parseToJsonElement(File("../../tests/fixtures/fields.json").readText()).jsonArray
        assertTrue(cases.isNotEmpty())
        cases.forEachIndexed { index, case ->
            val raw = case.jsonObject.getValue("raw").jsonObject
            assertEquals("case $index", case.jsonObject.getValue("expected"), describeAircraft(raw).toJson())
            assertEquals("case $index emergency", case.jsonObject.getValue("emergency"), JsonPrimitive(isEmergency(raw)))
        }
    }

    private fun Description.toJson() = JsonObject(mapOf(
        "sections" to JsonArray(sections.map { section ->
            JsonObject(mapOf(
                "title" to JsonPrimitive(section.title),
                "rows" to JsonArray(section.rows.map { JsonObject(mapOf("label" to JsonPrimitive(it.label), "value" to JsonPrimitive(it.value))) }),
            ))
        }),
        "missing" to JsonArray(missing.map { JsonPrimitive(it) }),
    ))
}
