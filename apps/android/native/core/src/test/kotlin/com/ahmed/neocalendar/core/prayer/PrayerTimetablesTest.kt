package com.ahmed.neocalendar.core.prayer

import com.ahmed.neocalendar.core.description.AddLinkResult
import com.ahmed.neocalendar.core.description.addLinkMarkdown
import com.ahmed.neocalendar.core.description.appendMarkdownToDescription
import com.ahmed.neocalendar.core.description.attachmentFolderName
import com.ahmed.neocalendar.core.description.attachmentMarkdownPath
import com.ahmed.neocalendar.core.description.uniqueAttachmentName
import com.ahmed.neocalendar.core.workspace.FileWorkspaceStorage
import com.ahmed.neocalendar.core.workspace.readPrayerTimetables
import java.io.File
import java.time.LocalDate
import org.junit.Assert.assertEquals
import org.junit.Test

/** Les tables du dossier de notes (`.neo-calendar/prayer-timetables.json`), au même format que sur le PC. */
class PrayerTimetablesTest {
    private val json = """[
        {"id":"nord","name":"Mosquée nord","year":2026,"jumua":["13:00","14:00"],"days":{"01-01":[400,500,770,880,1020,1120],"01-02":[400,500,771,881,1021,1121]}},
        {"id":"sud","name":"Mosquée sud","year":2026,"jumua":["12:30","13:00"],"days":{"01-01":[401,501,771,881,1021,1121]}}
    ]"""
    private val tables = parsePrayerTimetables(json)

    private fun folderWith(contents: String?): File = java.nio.file.Files.createTempDirectory("prayer").toFile().also { root ->
        if (contents != null) File(root, ".neo-calendar").apply { mkdirs() }.resolve("prayer-timetables.json").writeText(contents)
    }

    @Test fun theMosquesComeFromTheDataFolderInItsOrder() {
        assertEquals(tables, readPrayerTimetables(FileWorkspaceStorage(folderWith(json))))
        assertEquals(listOf("nord", "sud"), tables.map { it.id })
    }

    @Test fun aMissingOrDamagedFileIsNoMosque() {
        assertEquals(emptyList<PrayerTimetable>(), readPrayerTimetables(FileWorkspaceStorage(folderWith(null))))
        assertEquals(emptyList<PrayerTimetable>(), readPrayerTimetables(FileWorkspaceStorage(folderWith("[{"))))
    }

    @Test fun aDayReadsTheMinutesOfTheTable() {
        assertEquals(listOf(400, 770, 880, 1020, 1120), prayersOn(tables.first(), LocalDate.of(2026, 1, 1)).map { it.minutes })
    }

    @Test fun fridayHasTheMosqueSessionsInsteadOfDhuhr() {
        val friday = prayersOn(tables.first(), LocalDate.of(2026, 1, 2))
        assertEquals(listOf("fajr", "jumua", "jumua", "asr", "maghrib", "isha"), friday.map { it.name.key })
        assertEquals(listOf(780, 840), friday.filter { it.name == PrayerName.Jumua }.map { it.minutes })
    }

    @Test fun jumuaChoicesListEachTimeOnceWithItsMosques() {
        val choices = jumuaChoices(tables)
        assertEquals(listOf("12:30", "13:00", "14:00"), choices.map { it.time })
        assertEquals(2, choices.first { it.time == "13:00" }.mosques.size)
    }

    @Test fun anUnknownIdIsNoMosque() {
        assertEquals(null, prayerTimetableById(tables, "nulle-part"))
        assertEquals(null, prayerTimetableById(tables, null))
    }

    @Test fun theAttachmentFolderIsTheDottedOneUnlessTheOtherAlreadyExists() {
        assertEquals(".attachments", attachmentFolderName(listOf("a.md")))
        assertEquals("attachments", attachmentFolderName(listOf("a.md", "attachments")))
        assertEquals(".attachments", attachmentFolderName(listOf("attachments", ".attachments")))
    }

    @Test fun aTakenAttachmentNameGetsACounterBeforeItsExtension() {
        val taken = listOf("a.png", "a (1).png", "LISEZMOI")
        assertEquals("b.png", uniqueAttachmentName(taken, "b.png"))
        assertEquals("a (2).png", uniqueAttachmentName(taken, "a.png"))
        assertEquals("LISEZMOI (1)", uniqueAttachmentName(taken, "LISEZMOI"))
    }

    @Test fun theLinkPathStartsAtTheDataFolder() {
        assertEquals("Etudes/.attachments/a.png", attachmentMarkdownPath("Etudes/note.md", ".attachments", "a.png"))
        assertEquals(".attachments/a.png", attachmentMarkdownPath("note.md", ".attachments", "a.png"))
    }

    @Test fun theLinkDialogRefusesWhatIsNotALinkAndWhatIsAlreadyThere() {
        assertEquals(AddLinkResult.Refused("Ça ne ressemble pas à un lien"), addLinkMarkdown("x", "pas un lien", emptyList()))
        assertEquals(AddLinkResult.Refused("Ce lien est déjà là"), addLinkMarkdown("", "https://a.fr/x/", listOf("https://a.fr/x")))
        assertEquals(AddLinkResult.Insert("[Mon \\] site](https://a.fr/x)"), addLinkMarkdown("Mon ] site", "https://a.fr/x", emptyList()))
        assertEquals(AddLinkResult.Insert("[a.fr/x](https://a.fr/x)"), addLinkMarkdown("  ", "a.fr/x", emptyList()))
    }

    @Test fun appendingALinkKeepsTheTextAndDoesNotRepeatIt() {
        assertEquals("texte\n[a](b)", appendMarkdownToDescription("texte\n", "[a](b)"))
        assertEquals("texte\n[a](b)", appendMarkdownToDescription("texte\n[a](b)", "[a](b)"))
    }
}
