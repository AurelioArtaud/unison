package fr.lulu.unison

import fr.lulu.unison.session.SessionManager
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * [SessionManager.blocksControl] est la condition que [SessionManager.control] regarde pour refuser de piloter un
 * autre appareil, et que AppGraph regarde aussi pour savoir quand réessayer : les deux doivent s'accorder.
 */
class SessionManagerTest {
    @Test fun controlIsBlockedByAGuestASharedSessionOrAPendingInvite() {
        assertFalse(SessionManager.blocksControl(guest = false, shared = false, hasJoinInfo = false))
        assertTrue(SessionManager.blocksControl(guest = true, shared = false, hasJoinInfo = false))
        assertTrue(SessionManager.blocksControl(guest = false, shared = true, hasJoinInfo = false))
        assertTrue(SessionManager.blocksControl(guest = false, shared = false, hasJoinInfo = true))
    }

    /** Un appareil qui ne fait que relayer un autre (listenHere faux) ne joue pas « localement », même seul. */
    @Test fun aDeviceMirroringAnotherDoesNotPlayLocally() {
        assertTrue(SessionManager.playsLocally(shared = false, blindTest = false, guest = false, listenHere = true))
        assertFalse(SessionManager.playsLocally(shared = false, blindTest = false, guest = false, listenHere = false))
        // Mais un appareil qui en pilote un autre garde sa propre file : il doit pouvoir revenir ici ou en changer.
        assertTrue(SessionManager.playsLocally(shared = false, blindTest = false, guest = false, listenHere = false, controlling = true))
        assertFalse(SessionManager.playsLocally(shared = true, blindTest = false, guest = false, listenHere = false, controlling = true))
        assertFalse(SessionManager.playsLocally(shared = true, blindTest = false, guest = false, listenHere = true))
        assertFalse(SessionManager.playsLocally(shared = false, blindTest = true, guest = false, listenHere = true))
        assertFalse(SessionManager.playsLocally(shared = false, blindTest = false, guest = true, listenHere = true))
    }
}
