package fr.lulu.unison

import fr.lulu.unison.playback.SleepTimer
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SleepTimerTest {
    private var clock = 1_000_000L
    private val timer = SleepTimer { clock }

    @Test fun idleByDefault() {
        assertNull(timer.state.value)
        assertEquals(1f, timer.gain(), 0f)
        assertFalse(timer.due())
        assertFalse(timer.trackEnded())
        assertNull(timer.remainingMs())
    }

    @Test fun timedTimerCountsDownAndIsDue() {
        timer.startIn(5)
        assertEquals(5 * 60_000L, timer.remainingMs())
        clock += 4 * 60_000L
        assertFalse(timer.due())
        assertEquals(60_000L, timer.remainingMs())
        clock += 60_000L
        assertTrue(timer.due())
        assertEquals(0L, timer.remainingMs())
    }

    @Test fun volumeIsFullThenFadesLinearlyToZero() {
        timer.startIn(1)
        assertEquals(1f, timer.gain(), 0f)
        clock += 60_000L - SleepTimer.FADE_MS // début du fondu
        assertEquals(1f, timer.gain(), 0.0001f)
        clock += SleepTimer.FADE_MS / 2
        assertEquals(0.5f, timer.gain(), 0.0001f)
        clock += SleepTimer.FADE_MS / 2
        assertEquals(0f, timer.gain(), 0f)
        clock += 10_000L // jamais négatif
        assertEquals(0f, timer.gain(), 0f)
    }

    @Test fun newTimerReplacesTheOldOne() {
        timer.startIn(5)
        clock += 60_000L
        timer.startIn(30)
        assertEquals(30 * 60_000L, timer.remainingMs())
    }

    @Test fun customDurationsWork_andAreBounded() {
        timer.startIn(27)
        assertEquals(27 * 60_000L, timer.remainingMs())
        timer.startIn(0) // au moins une minute
        assertEquals(60_000L, timer.remainingMs())
        timer.startIn(100_000) // au plus 12 heures
        assertEquals(SleepTimer.MAX_MIN * 60_000L, timer.remainingMs())
    }

    @Test fun cancelDisarms() {
        timer.startIn(5)
        timer.cancel()
        assertNull(timer.state.value)
        assertFalse(timer.due())
        assertEquals(1f, timer.gain(), 0f)
    }

    @Test fun endOfTrackFiresOnceAtTheNextBoundaryWithoutFading() {
        timer.startAtTrackEnd()
        assertEquals(1f, timer.gain(), 0f)
        clock += 10 * 60_000L // ne dépend pas du temps
        assertFalse(timer.due())
        assertNull(timer.remainingMs())
        assertTrue(timer.trackEnded())
        assertNull(timer.state.value)
        assertFalse(timer.trackEnded())
    }

    @Test fun timedTimerIgnoresTrackBoundaries() {
        timer.startIn(30)
        assertFalse(timer.trackEnded())
        assertEquals(30 * 60_000L, timer.remainingMs())
    }
}
