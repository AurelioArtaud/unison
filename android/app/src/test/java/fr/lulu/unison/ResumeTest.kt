package fr.lulu.unison

import fr.lulu.unison.account.Resume
import fr.lulu.unison.model.Track
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class ResumeTest {
    private fun track(id: String) = Track(id, id, "x", "", "", 200_000)
    private fun playing(id: String, position: Long, playing: Boolean) = Resume.Playing(track(id), position, playing)
    private fun remote(device: String, position: Long, playing: Boolean, changedAt: Long) =
        Resume.Remote(device, "PC", track("a"), position, playing, changedAt)

    @Test fun aDeviceThatHasNotPlayedStaysSilent() {
        assertFalse(Resume.Publisher().due(playing("a", 30_000, false), 0))
        assertTrue(Resume.Publisher().due(playing("a", 0, true), 0))
    }

    @Test fun changesAreSentAtOnceAndProgressFromTimeToTime() {
        val p = Resume.Publisher()
        p.sent(playing("a", 0, true), 0)
        assertFalse(p.due(playing("a", 4_000, true), 4_000))
        assertTrue(p.due(playing("a", 15_000, true), 15_000))
        assertTrue(p.due(playing("a", 90_000, true), 4_000))
        assertTrue(p.due(playing("b", 0, true), 4_000))
        assertTrue(p.due(playing("a", 4_000, false), 4_000))
        p.sent(playing("a", 4_000, false), 4_000)
        assertFalse(p.due(playing("a", 4_000, false), 600_000))
    }

    @Test fun offersTheOtherDeviceAtTheRightPosition() {
        val live = Resume.offer(remote("pc", 10_000, true, 1_000), "phone", 11_000)!!
        assertEquals(20_000L, live.positionMs)
        assertTrue(live.live)
        val stale = Resume.offer(remote("pc", 10_000, true, 0), "phone", 600_000)!!
        assertEquals(10_000L, stale.positionMs)
        assertFalse(stale.live)
    }

    @Test fun noOfferForOwnOldOrFinishedPlayback() {
        assertNull(Resume.offer(remote("phone", 10_000, false, 0), "phone", 1_000))
        assertNull(Resume.offer(remote("pc", 10_000, false, 0), "phone", 13 * 3_600_000L))
        assertNull(Resume.offer(remote("pc", 198_000, false, 0), "phone", 1_000))
    }

    @Test fun aFileFromTheOtherDevicesStorageIsNotOffered() {
        val r = Resume.Remote("pc", "PC", track("local:abc123"), 10_000, true, 1_000)
        org.junit.Assert.assertNull(Resume.offer(r, "phone", 2_000))
    }
}
