package fr.lulu.unison

import fr.lulu.unison.model.BlindConfig
import fr.lulu.unison.model.BlindPhase
import fr.lulu.unison.model.Member
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.model.Track
import fr.lulu.unison.session.BlindLogic
import fr.lulu.unison.session.Cmd
import fr.lulu.unison.session.Msg
import fr.lulu.unison.session.SessionLogic
import fr.lulu.unison.session.decodeMsg
import fr.lulu.unison.session.encode
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class BlindTestTest {
    private var clock = 1_000L
    private var n = 0
    // « random = 0 » : le tirage est déterministe, la bonne réponse est toujours en première position.
    private val logic = SessionLogic(now = { clock }, newUid = { "u${++n}" }, shuffler = { it }, random = { 0 })

    private val host = Member("h", "Hôte", 1, isHost = true)
    private val guest = Member("g", "Invité", 2)
    private val tracks = (1..6).map { Track("id$it", "Titre $it", "Artiste $it", durationMs = 200_000) }
    private val config = BlindConfig(rounds = 3, clipSeconds = 20)

    private fun solo() = SessionSnapshot(members = listOf(host))
    private fun duo() = SessionSnapshot(members = listOf(host, guest))
    private fun started(s: SessionSnapshot = solo()) = logic.apply(s, Cmd.BlindStart(tracks, config), "h")

    /** Avance l'horloge de [ms] et laisse l'hôte faire avancer la partie. */
    private fun tick(s: SessionSnapshot, ms: Long): SessionSnapshot { clock += ms; return logic.blindTick(s) }

    @Test fun startBuildsRoundsWithFourChoicesAndTheCorrectOne() {
        val s = started()
        val g = s.blind!!
        assertEquals(3, g.rounds.size)
        g.rounds.forEach { r ->
            assertEquals(4, r.choices.size)
            assertEquals(r.choices.distinct().size, r.choices.size)
            assertEquals(BlindLogic.label(r.track), r.choices[r.correct])
        }
        // Le premier extrait est programmé après le compte à rebours, et joue à l'endroit prévu.
        assertEquals(clock + BlindLogic.FIRST_DELAY_MS, g.roundStartMs)
        assertEquals(g.roundStartMs, s.anchor.hostTimeMs)
        assertEquals(g.rounds[0].track, s.anchor.item?.track)
        assertEquals(g.rounds[0].offsetMs, s.anchor.positionMs)
    }

    @Test fun needsAtLeastFourDifferentTracks() {
        val few = logic.apply(solo(), Cmd.BlindStart(tracks.take(3), config), "h")
        assertNull(few.blind)
        val dupes = logic.apply(solo(), Cmd.BlindStart(List(8) { tracks[0] }, config), "h")
        assertNull(dupes.blind)
    }

    @Test fun onlyTheHostStartsOrEnds() {
        assertNull(logic.apply(duo(), Cmd.BlindStart(tracks, config), "g").blind)
        val s = started(duo())
        assertNotNull(logic.apply(s, Cmd.BlindEnd, "g").blind)
        assertNull(logic.apply(s, Cmd.BlindEnd, "h").blind)
    }

    @Test fun queueIsFrozenDuringTheGameAndComesBackAfter() {
        val before = logic.apply(solo(), Cmd.AddTrack(tracks[0]), "h")
        val s = logic.apply(before, Cmd.BlindStart(tracks, config), "h")
        assertEquals(s, logic.apply(s, Cmd.Skip, "h"))
        assertEquals(s, logic.apply(s, Cmd.AddTrack(tracks[1]), "h"))
        assertEquals(s, logic.advance(s))
        assertEquals(false, logic.isOverdue(s.copy(anchor = s.anchor.copy(positionMs = 10_000_000, hostTimeMs = 0))))
        val ended = logic.apply(s, Cmd.BlindEnd, "h")
        assertNull(ended.blind)
        // Le titre qui jouait avant la partie et la file reviennent, en pause.
        assertEquals(before.anchor.item, ended.anchor.item)
        assertEquals(before.queue, ended.queue)
        assertEquals(false, ended.anchor.playing)
    }

    @Test fun fasterCorrectAnswersScoreMore() {
        assertEquals(1_000, BlindLogic.points(0, 20_000))
        assertEquals(550, BlindLogic.points(10_000, 20_000))
        assertEquals(100, BlindLogic.points(20_000, 20_000))
        assertEquals(100, BlindLogic.points(99_000, 20_000))
    }

    @Test fun answersAreIgnoredBeforeStartAndAfterTheFirst() {
        var s = started(duo())
        val g0 = s.blind!!
        // Pendant le compte à rebours.
        assertEquals(s, logic.apply(s, Cmd.BlindAnswer(0, 0), "h"))
        clock = g0.roundStartMs + 2_000
        s = logic.apply(s, Cmd.BlindAnswer(0, g0.rounds[0].correct), "h")
        assertEquals(2_000, s.blind!!.guessOf("h")!!.elapsedMs)
        // La seconde réponse du même joueur ne change rien ; une mauvaise manche ou proposition non plus.
        val again = logic.apply(s, Cmd.BlindAnswer(0, 3), "h")
        assertEquals(s, again)
        assertEquals(s, logic.apply(s, Cmd.BlindAnswer(1, 0), "g"))
        assertEquals(s, logic.apply(s, Cmd.BlindAnswer(0, 9), "g"))
        assertEquals(s, logic.apply(s, Cmd.BlindAnswer(0, 0), "inconnu"))
    }

    @Test fun roundRevealsWhenEveryoneAnswered() {
        var s = started(duo())
        val g = s.blind!!
        clock = g.roundStartMs + 1_000
        s = logic.apply(s, Cmd.BlindAnswer(0, g.rounds[0].correct), "h")
        assertEquals(BlindPhase.GUESS, s.blind!!.phase)
        clock += 4_000
        s = logic.apply(s, Cmd.BlindAnswer(0, (g.rounds[0].correct + 1) % 4), "g")
        val r = s.blind!!
        assertEquals(BlindPhase.REVEAL, r.phase)
        assertEquals(BlindLogic.points(1_000, config.clipMs), r.scores.first { it.memberId == "h" }.points)
        assertEquals(1, r.scores.first { it.memberId == "h" }.correct)
        assertEquals(0, r.scores.first { it.memberId == "g" }.points)
        assertEquals(clock + BlindLogic.REVEAL_MS, r.deadlineMs)
        assertEquals("h", r.ranking.first().memberId)
    }

    @Test fun roundRevealsAtTheDeadlineWithoutAnswers() {
        var s = started()
        s = tick(s, BlindLogic.FIRST_DELAY_MS + 1_000)
        assertEquals(BlindPhase.GUESS, s.blind!!.phase)
        s = tick(s, config.clipMs)
        assertEquals(BlindPhase.REVEAL, s.blind!!.phase)
        assertEquals(0, s.blind!!.scores.single().points)
    }

    @Test fun gameRunsToTheRankingAndStopsTheMusic() {
        var s = started()
        repeat(3) { i ->
            val g = s.blind!!
            assertEquals(i, g.round)
            clock = g.roundStartMs + 500
            s = logic.apply(s, Cmd.BlindAnswer(i, g.rounds[i].correct), "h") // seul : la manche se révèle aussitôt
            assertEquals(BlindPhase.REVEAL, s.blind!!.phase)
            s = tick(s, BlindLogic.REVEAL_MS)
        }
        val g = s.blind!!
        assertEquals(BlindPhase.DONE, g.phase)
        assertEquals(3 * BlindLogic.points(500, config.clipMs), g.scores.single().points)
        assertEquals(3, g.scores.single().correct)
        assertEquals(3, g.scores.single().bestStreak)
        assertEquals(500L, g.scores.single().averageMs)
        assertNull(s.anchor.item)
        // Plus rien ne bouge une fois la partie finie.
        assertEquals(s, logic.blindTick(tick(s, 60_000)))
    }

    @Test fun nextRoundStartsAfterACountdownOnANewTrack() {
        var s = started()
        val first = s.anchor.item!!
        s = tick(s, BlindLogic.FIRST_DELAY_MS + config.clipMs)
        s = tick(s, BlindLogic.REVEAL_MS)
        val g = s.blind!!
        assertEquals(1, g.round)
        assertEquals(BlindPhase.GUESS, g.phase)
        assertEquals(clock + BlindLogic.BETWEEN_DELAY_MS, g.roundStartMs)
        assertEquals(g.rounds[1].track, s.anchor.item?.track)
        assertTrue(s.anchor.item!!.uid != first.uid)
    }

    @Test fun lateJoinerAppearsInTheRanking() {
        var s = started()
        s = s.copy(members = s.members + guest)
        s = tick(s, BlindLogic.FIRST_DELAY_MS + config.clipMs)
        assertEquals(setOf("h", "g"), s.blind!!.scores.map { it.memberId }.toSet())
    }

    @Test fun unreadableTrackSkipsTheRound() {
        val s = started()
        val skipped = logic.blindFailed(s, s.anchor.item!!.uid)
        assertEquals(1, skipped.blind!!.round)
        assertEquals(s, logic.blindFailed(s, "autre"))
    }

    @Test fun clipOffsetLeavesRoomForTheWholeRound() {
        // random = 0 : l'extrait part du plus tôt possible (hors intro) ; un titre trop court part du début.
        val short = tracks.map { it.copy(durationMs = 25_000) }
        val s = logic.apply(solo(), Cmd.BlindStart(short, config), "h")
        s.blind!!.rounds.forEach { assertEquals(0L, it.offsetMs) }
        started().blind!!.rounds.forEach { assertEquals(BlindLogic.MIN_OFFSET_MS, it.offsetMs) }
    }

    @Test fun streaksAreTrackedButGiveNoPoints() {
        var s = started()
        // Trouvé, trouvé, raté : série de 2 puis retour à 0.
        val outcomes = listOf(true, true, false)
        outcomes.forEachIndexed { i, ok ->
            val g = s.blind!!
            clock = g.roundStartMs + 500
            val r = g.rounds[i]
            s = logic.apply(s, Cmd.BlindAnswer(i, if (ok) r.correct else (r.correct + 1) % 4), "h")
            s = tick(s, BlindLogic.REVEAL_MS)
        }
        val me = s.blind!!.scores.single()
        assertEquals(listOf(true, true, false), me.history)
        assertEquals(0, me.streak)
        assertEquals(2, me.bestStreak)
        // Seules les bonnes réponses rapportent, sans bonus de série.
        assertEquals(2 * BlindLogic.points(500, config.clipMs), me.points)
    }

    @Test fun unansweredRoundBreaksTheStreak() {
        var s = started()
        val g0 = s.blind!!
        clock = g0.roundStartMs + 500
        s = logic.apply(s, Cmd.BlindAnswer(0, g0.rounds[0].correct), "h")
        s = tick(s, BlindLogic.REVEAL_MS)
        assertEquals(1, s.blind!!.scores.single().streak)
        s = tick(s, BlindLogic.BETWEEN_DELAY_MS + config.clipMs) // personne ne répond à la manche 2
        assertEquals(0, s.blind!!.scores.single().streak)
        assertEquals(1, s.blind!!.scores.single().bestStreak)
    }

    @Test fun gameTravelsThroughTheProtocol() {
        val s = started(duo())
        val text = Msg.State(s).encode()
        assertEquals(Msg.State(s), decodeMsg(text))
        val cmd = Msg.Command(Cmd.BlindStart(tracks, config))
        assertEquals(cmd, decodeMsg(cmd.encode()))
        assertEquals(Msg.Command(Cmd.BlindAnswer(2, 1)), decodeMsg(Msg.Command(Cmd.BlindAnswer(2, 1)).encode()))
        assertEquals(Msg.Command(Cmd.BlindEnd), decodeMsg(Msg.Command(Cmd.BlindEnd).encode()))
    }

    @Test fun theClipOnlyStartsWhenTheRoundDoes() {
        var s = started()
        assertEquals(false, s.anchor.playing)
        s = tick(s, BlindLogic.FIRST_DELAY_MS - 1)
        assertEquals(false, s.anchor.playing)
        s = tick(s, 1)
        assertEquals(true, s.anchor.playing)
        assertEquals(s.blind!!.roundStartMs, s.anchor.hostTimeMs)
    }

    @Test fun guestsDoNotReceiveTheAnswerNorTheRoundsToCome() {
        val s = started(duo())
        val full = s.blind!!
        val shown = s.forGuests().blind!!
        assertEquals(full.rounds.size, shown.rounds.size)
        assertEquals(-1, shown.rounds[0].correct)
        assertEquals(full.rounds[0].choices, shown.rounds[0].choices)
        assertTrue(shown.rounds.drop(1).all { it.track.id.isEmpty() && it.choices.isEmpty() && it.correct == -1 })
        // La révélation donne la bonne réponse, puis le classement final montre tout.
        val revealed = tick(s, BlindLogic.FIRST_DELAY_MS + config.clipMs)
        assertEquals(BlindPhase.REVEAL, revealed.blind!!.phase)
        assertEquals(full.rounds[0].correct, revealed.forGuests().blind!!.rounds[0].correct)
        assertEquals(-1, revealed.forGuests().blind!!.rounds[1].correct)
        // Une fois la partie jouée, rien n'est plus à cacher.
        val done = revealed.copy(blind = revealed.blind!!.copy(phase = BlindPhase.DONE))
        assertEquals(done, done.forGuests())
        // Sans partie, l'état part tel quel.
        assertEquals(solo(), solo().forGuests())
    }

    @Test fun theTrackThatWasPlayingComesBackAfterTheGame() {
        val before = logic.apply(solo(), Cmd.PlayTracks(tracks.take(2)), "h")
        val was = before.anchor.item
        assertNotNull(was)
        val over = logic.apply(started(before), Cmd.BlindEnd, "h")
        assertNull(over.blind)
        assertEquals(was, over.anchor.item)
        assertEquals(false, over.anchor.playing)
    }
}
