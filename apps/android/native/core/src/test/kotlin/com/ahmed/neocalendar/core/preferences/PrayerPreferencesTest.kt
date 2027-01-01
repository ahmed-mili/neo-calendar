package com.ahmed.neocalendar.core.preferences

import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Test

private fun prefs(text: String): JsonObject = Json.parseToJsonElement(text).jsonObject

class PrayerPreferencesTest {
    @Test fun choosingAMosqueWritesOneEntryAndKeepsTheOthers() {
        val start = prefs("""{"firstDay":1,"prayerMosques":{"Etudes":"bellerive"}}""")
        val next = withPrayerMosque(start, "Islam", "montagne-haute")
        assertEquals(prefs("""{"firstDay":1,"prayerMosques":{"Etudes":"bellerive","Islam":"montagne-haute"}}"""), next)
    }

    @Test fun choosingNoneRemovesTheEntryInsteadOfWritingAnEmptyString() {
        val start = prefs("""{"prayerMosques":{"Islam":"bellerive"}}""")
        assertEquals(prefs("""{"prayerMosques":{}}"""), withPrayerMosque(start, "Islam", null))
    }

    @Test fun theLineColourAndItsResetOnlyTouchTheirOwnEntry() {
        val coloured = withPrayerColor(prefs("{}"), "Islam", "#4aabe0")
        assertEquals(prefs("""{"prayerColors":{"Islam":"#4aabe0"}}"""), coloured)
        assertEquals(prefs("""{"prayerColors":{}}"""), withPrayerColor(coloured, "Islam", null))
    }

    @Test fun jumuaSessionsAreStoredAsAListAndRemovedToFollowTheMosque() {
        val chosen = withPrayerJumua(prefs("""{"prayerMosques":{"Islam":"bellerive"}}"""), "Islam", listOf("12:30", "13:30"))
        assertEquals(prefs("""{"prayerMosques":{"Islam":"bellerive"},"prayerJumua":{"Islam":["12:30","13:30"]}}"""), chosen)
        assertEquals(prefs("""{"prayerMosques":{"Islam":"bellerive"},"prayerJumua":{}}"""), withPrayerJumua(chosen, "Islam", null))
    }
}
