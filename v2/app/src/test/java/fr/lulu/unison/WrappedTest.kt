package fr.lulu.unison

import fr.lulu.unison.wrapped.Persona
import fr.lulu.unison.wrapped.PlayEventRow
import fr.lulu.unison.wrapped.WrappedCard
import fr.lulu.unison.wrapped.WrappedPeriod
import fr.lulu.unison.wrapped.WrappedQuiz
import fr.lulu.unison.wrapped.WrappedShare
import fr.lulu.unison.wrapped.WrappedStats
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDateTime
import java.time.ZoneId
import kotlin.random.Random

class WrappedTest {
    private val zone = ZoneId.of("Europe/Paris")

    private fun at(y: Int, m: Int, d: Int, h: Int = 12, min: Int = 0) =
        LocalDateTime.of(y, m, d, h, min).atZone(zone).toInstant().toEpochMilli()

    private fun event(id: String, artist: String, time: Long, durationMs: Long = 180_000) =
        PlayEventRow(trackId = id, title = "Titre $id", artist = artist, album = "", cover = "c-$id", durationMs = durationMs, playedAt = time)

    // --- Périodes ---

    @Test fun periodKeysRoundTrip() {
        assertEquals("2026-11", WrappedPeriod(2026, 11).key)
        assertEquals("2026", WrappedPeriod(2026).key)
        assertEquals(WrappedPeriod(2026, 3), WrappedPeriod.parse("2026-03"))
        assertEquals(WrappedPeriod(2026), WrappedPeriod.parse("2026"))
        assertNull(WrappedPeriod.parse("2026-13"))
        assertNull(WrappedPeriod.parse("abc"))
        assertNull(WrappedPeriod.parse("2026-01-02"))
    }

    @Test fun monthAndYearBounds() {
        val nov = WrappedPeriod(2026, 11)
        assertEquals(at(2026, 11, 1, 0), nov.start(zone))
        assertEquals(at(2026, 12, 1, 0), nov.end(zone))
        assertEquals(at(2027, 1, 1, 0), WrappedPeriod(2026, 12).end(zone))
        val year = WrappedPeriod(2026)
        assertEquals(at(2027, 1, 1, 0), year.end(zone))
        assertFalse(year.isOver(at(2026, 12, 31, 23, 59), zone))
        assertTrue(year.isOver(at(2027, 1, 1, 0, 0), zone))
        assertEquals(365, year.days())
        assertEquals(30, nov.days())
    }

    @Test fun allPeriodsListYearBeforeItsLastMonth() {
        val list = WrappedPeriod.all(at(2025, 11, 20), at(2026, 2, 3), zone).map { it.key }
        assertEquals(listOf("2026", "2026-02", "2026-01", "2025", "2025-12", "2025-11"), list)
        assertTrue(WrappedPeriod.all(null, at(2026, 2, 3), zone).isEmpty())
    }

    // --- Statistiques ---

    @Test fun tooFewPlaysGiveNothing() {
        val events = (1..4).map { event("a$it", "A", at(2026, 11, it)) }
        assertNull(WrappedStats.compute(WrappedPeriod(2026, 11), events, emptySet(), zone))
    }

    @Test fun rankingsAndCounts() {
        val nov = WrappedPeriod(2026, 11)
        val events = buildList {
            repeat(4) { add(event("t1", "Daft Punk", at(2026, 11, 1 + it, 22))) }
            repeat(2) { add(event("t2", "Daft Punk", at(2026, 11, 10 + it, 22))) }
            add(event("t3", " daft punk ", at(2026, 11, 20, 22)))
            add(event("t4", "Justice", at(2026, 11, 21, 8)))
            add(event("t5", "Phoenix", at(2026, 11, 22, 8)))
            // Hors période : ignoré.
            add(event("t6", "Autre", at(2026, 10, 31, 23)))
            add(event("t6", "Autre", at(2026, 12, 1, 0)))
        }
        val w = WrappedStats.compute(nov, events, setOf("justice"), zone)!!
        assertEquals(9, w.plays)
        assertEquals(5, w.distinctTracks)
        assertEquals(3, w.distinctArtists)
        assertEquals(2, w.newArtists) // Justice était déjà connu
        assertEquals("Daft Punk", w.topArtists.first().name)
        assertEquals(7, w.topArtists.first().plays)
        assertEquals("t1", w.topTracks.first().track.id)
        assertEquals(4, w.topTracks.first().plays)
        assertEquals(22, w.peakHour)
        assertEquals(7, w.hours[22])
    }

    @Test fun listeningTimeIsCappedByTheGapBeforeTheNextTrack() {
        val nov = WrappedPeriod(2026, 11)
        // Quatre titres sautés au bout d'une minute, puis un titre de trois minutes écouté en entier.
        val events = (0 until 4).map { event("s$it", "A", at(2026, 11, 5, 12, it)) } +
            event("full", "A", at(2026, 11, 5, 12, 4)) + event("last", "A", at(2026, 11, 5, 13, 0))
        val w = WrappedStats.compute(nov, events, emptySet(), zone)!!
        // 4 × 1 min + 3 min + 3 min (le dernier titre garde sa durée)
        assertEquals(10, w.minutes)
    }

    @Test fun streakAndBusiestDay() {
        val days = listOf(1, 2, 3, 5, 6, 10).map { java.time.LocalDate.of(2026, 11, it) }
        assertEquals(3, WrappedStats.longestStreak(days))
        assertEquals(0, WrappedStats.longestStreak(emptyList()))
        val events = (1..6).map { event("t$it", "A$it", at(2026, 11, it, 9)) } + event("x", "B", at(2026, 11, 3, 10))
        val w = WrappedStats.compute(WrappedPeriod(2026, 11), events, emptySet(), zone)!!
        assertEquals(6, w.activeDays)
        assertEquals(6, w.longestStreak)
        assertEquals(java.time.LocalDate.of(2026, 11, 3), w.busiestDay)
    }

    @Test fun yearHasMonthlyMinutes() {
        val events = (1..12).flatMap { m -> (1..5).map { event("m$m-$it", "A", at(2026, m, it, 12)) } }
        val w = WrappedStats.compute(WrappedPeriod(2026), events, emptySet(), zone)!!
        assertEquals(12, w.monthlyMinutes.size)
        assertTrue(w.monthlyMinutes.all { it > 0 })
        assertTrue(WrappedStats.compute(WrappedPeriod(2026, 3), events, emptySet(), zone)!!.monthlyMinutes.isEmpty())
    }

    @Test fun personas() {
        val period = WrappedPeriod(2026, 11)
        val none = emptyList<fr.lulu.unison.wrapped.RankedArtist>()
        fun hours(vararg at: Pair<Int, Int>) = MutableList(24) { 0 }.also { h -> at.forEach { (hour, n) -> h[hour] = n } }
        assertEquals(Persona.NightOwl, WrappedStats.persona(period, 100, none, emptyList(), 30, hours(23 to 50, 14 to 50), 3))
        assertEquals(Persona.EarlyBird, WrappedStats.persona(period, 100, none, emptyList(), 30, hours(7 to 50, 14 to 50), 3))
        assertEquals(Persona.Balanced, WrappedStats.persona(period, 100, none, emptyList(), 5, hours(14 to 100), 3))
        assertEquals(Persona.Explorer, WrappedStats.persona(period, 100, none, emptyList(), 80, hours(14 to 100), 3))
        assertEquals(Persona.Marathon, WrappedStats.persona(period, 100, none, emptyList(), 5, hours(14 to 100), 25))
        val loyal = listOf(fr.lulu.unison.wrapped.RankedArtist("A", 50, 100, ""))
        assertEquals(Persona.Loyal, WrappedStats.persona(period, 100, loyal, emptyList(), 5, hours(14 to 100), 3))
    }

    // --- Partage ---

    private val card = WrappedCard(
        name = "Léa", period = "2026-11", minutes = 1243, plays = 400, artistCount = 57,
        artists = listOf("Daft Punk", "Justice", "Phoenix", "Air", "M83"),
        tracks = listOf("One More Time", "D.A.N.C.E.", "1901", "La Femme d'argent", "Midnight City"),
        trackArtists = listOf("Daft Punk", "Justice", "Phoenix", "Air", "M83"),
        peakHour = 22, peakDay = 6, streak = 9, persona = Persona.NightOwl.name,
        artistPlays = listOf(120, 80, 60, 40, 20), trackPlays = listOf(120, 50, 40, 30, 10),
        newArtists = 19, activeDays = 25, bestMonth = 11,
    )

    @Test fun cardSurvivesTheLink() {
        val link = WrappedShare.link(card)
        assertTrue(link.startsWith("unison://wrapped?d="))
        val data = WrappedShare.extract("Regarde ça !\n$link\nmerci")
        assertEquals(card, WrappedShare.decode(data!!))
        assertTrue("lien court : ${link.length}", link.length < 700)
    }

    @Test fun brokenLinksAreRefused() {
        assertNull(WrappedShare.extract("unison://join?s=1"))
        assertNull(WrappedShare.decode(""))
        assertNull(WrappedShare.decode("n'importe quoi"))
        assertNull(WrappedShare.decode("AAAA"))
        assertNull(WrappedShare.decode("x".repeat(7000)))
    }

    @Test fun receivedCardIsBounded() {
        val wild = card.copy(name = "N".repeat(200), peakHour = 99, peakDay = 0, persona = "Hacker", minutes = -5)
        val back = WrappedShare.decode(WrappedShare.encode(wild))!!
        assertEquals(24, back.name.length)
        assertEquals(23, back.peakHour)
        assertEquals(1, back.peakDay)
        assertEquals(Persona.Balanced.name, back.persona)
        assertEquals(0L, back.minutes)
        assertNull(WrappedShare.decode(WrappedShare.encode(card.copy(period = "2026-99"))))
    }

    // --- Quiz ---

    private fun List<fr.lulu.unison.wrapped.QuizQuestion>.right(start: String) =
        first { it.text.startsWith(start) }.let { it.options[it.answer] }

    @Test fun quizQuestionsAreWellFormed() {
        repeat(30) { seed ->
            val questions = WrappedQuiz.build(card, Random(seed))
            assertEquals(WrappedQuiz.MAX_QUESTIONS, questions.size)
            assertEquals(questions.size, questions.map { it.text }.toSet().size)
            for (q in questions) {
                assertTrue(q.text, q.options.size in 3..4)
                assertEquals(q.text, q.options.size, q.options.toSet().size)
                assertTrue(q.answer in q.options.indices)
            }
        }
    }

    @Test fun quizAnswersMatchTheCard() {
        // Sur plusieurs tirages, toutes les questions possibles ressortent au moins une fois.
        val all = (0 until 40).flatMap { WrappedQuiz.build(card, Random(it)) }
        fun right(start: String) = all.first { it.text.startsWith(start) }.let { it.options[it.answer] }
        assertEquals("Daft Punk", right("Quel est l'artiste"))
        assertEquals("Justice", right("Et qui occupe"))
        assertEquals("One More Time", right("Quel est le titre"))
        assertEquals("En soirée", right("À quel moment"))
        assertEquals("22 h", right("Et vers quelle heure"))
        assertEquals("Samedi", right("Quel jour"))
        assertEquals("57", right("Combien d'artistes"))
        assertEquals("9 jours", right("Quelle est la plus longue"))
        assertEquals(Persona.NightOwl.title, right("Quel type"))
        assertEquals("120 fois", right("Combien de fois"))
        assertEquals("19", right("Combien de nouveaux"))
        assertEquals("Novembre", all.first { it.text.startsWith("Quel a été le mois") }.let { it.options[it.answer] })
    }

    @Test fun wrongAnswersDoNotRepeatTheAnswerOfAnotherQuestion() {
        // Les mauvaises réponses ne viennent pas toutes du top de l'ami : les autres questions ne les donnent pas.
        repeat(30) { seed ->
            val q = WrappedQuiz.build(card, Random(seed)).firstOrNull { it.text.startsWith("Quel est l'artiste") } ?: return@repeat
            val outside = q.options.count { it !in card.artists }
            assertTrue("au moins une réponse hors du top : ${q.options}", outside >= 2)
        }
    }

    @Test fun quizWorksWithAThinCard() {
        val thin = card.copy(artists = listOf("A"), tracks = emptyList(), trackArtists = emptyList(), minutes = 3, artistCount = 1, streak = 1, plays = 5, artistPlays = emptyList(), trackPlays = emptyList(), newArtists = 0, activeDays = 0, bestMonth = 0)
        val questions = WrappedQuiz.build(thin, Random(0))
        assertTrue(questions.isNotEmpty())
        assertTrue(questions.none { it.text.contains("titre numéro un") })
        for (q in questions) assertTrue(q.answer in q.options.indices)
    }

    @Test fun oldCardsStillDecode() {
        val old = """{"v":1,"n":"Zoé","p":"2026-11","m":100,"c":50,"r":9,"a":["A","B","C"],"t":["x"],"u":["y"],"h":3,"d":2,"s":4,"e":"Loyal"}"""
        val deflater = java.util.zip.Deflater(9, true)
        deflater.setInput(old.toByteArray()); deflater.finish()
        val buf = ByteArray(512); val n = deflater.deflate(buf)
        val data = java.util.Base64.getUrlEncoder().withoutPadding().encodeToString(buf.copyOf(n))
        val back = WrappedShare.decode(data)!!
        assertEquals("Zoé", back.name)
        assertTrue(back.artistPlays.isEmpty())
        assertTrue(WrappedQuiz.build(back, Random(1)).isNotEmpty())
    }
}
