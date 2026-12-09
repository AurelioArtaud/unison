package fr.lulu.unison

import fr.lulu.unison.sync.PcPairing
import fr.lulu.unison.sync.PcSync
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

class PcSyncTest {
    @Test fun readsWhatTheComputerShows() {
        assertEquals(PcPairing("192.168.1.23", 41414, "K7QXM2PD9T4A"), PcPairing.parse("192.168.1.23:41414 K7QX-M2PD-9T4A"))
        assertEquals(PcPairing("192.168.1.23", 41414, "K7QXM2PD9T4A"), PcPairing.parse("  192.168.1.23  k7qx m2pd 9t4a "))
        assertEquals(PcPairing("pc.local", 5000, "K7QXM2PD9T4A"), PcPairing.parse("pc.local:5000#K7QX-M2PD-9T4A"))
    }

    @Test fun readsTheQrLink() {
        assertEquals(PcPairing("192.168.1.23", 41414, "K7QXM2PD9T4A"), PcPairing.parse("unison://sync?h=192.168.1.23&p=41414&k=K7QX-M2PD-9T4A"))
        assertEquals(PcPairing("pc", 41414, "K7QXM2PD9T4A"), PcPairing.parse("unison://sync?h=pc&k=K7QXM2PD9T4A"))
        assertNull(PcPairing.parse("unison://sync?h=bad host&p=41414&k=K7QX-M2PD-9T4A"))
        assertNull(PcPairing.parse("unison://sync?h=pc&p=41414"))
    }

    @Test fun refusesWhatIsNotACode() {
        assertNull(PcPairing.parse(""))
        assertNull(PcPairing.parse("192.168.1.23"))
        assertNull(PcPairing.parse("192.168.1.23:99999 K7QX-M2PD-9T4A"))
        assertNull(PcPairing.parse("192.168.1.23 K7QX"))
    }

    /** Même vecteur que `proof_matches_the_android_side` côté Rust : les deux applications doivent s'entendre. */
    @Test fun proofMatchesTheComputerSide() {
        assertEquals("e2c8048a37c9cda926a542fbd55626fc2f8342da95e371636d4c7c3b94dd85a1", PcSync.hmac("K7QXM2PD9T4A", "Sabc"))
    }
}
