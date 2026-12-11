package fr.lulu.unison

import com.sun.net.httpserver.HttpServer
import fr.lulu.unison.account.Account
import fr.lulu.unison.account.AccountResult
import fr.lulu.unison.account.EmailLink
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.net.InetSocketAddress

/** Le compte face à un faux serveur d'authentification qui répond comme Supabase. */
class AccountTest {
    @get:Rule val tmp = TemporaryFolder()

    private var reply = 200 to ""
    private val requests = mutableListOf<String>()
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/") { exchange ->
            requests += "${exchange.requestMethod} ${exchange.requestURI}"
            val bytes = reply.second.toByteArray()
            exchange.sendResponseHeaders(reply.first, bytes.size.toLong())
            exchange.responseBody.use { it.write(bytes) }
        }
        start()
    }
    private var time = 1_000_000L

    @After fun stop() = server.stop(0)

    private fun account(file: File = File(tmp.root, "account.json")) =
        Account(file, OkHttpClient(), "http://127.0.0.1:${server.address.port}", "key") { time }

    private fun tokens(access: String) =
        """{"access_token":"$access","refresh_token":"r","expires_in":3600,"user":{"id":"u1","email":"a@b.fr"}}"""

    @Test fun signInKeepsTheSessionAcrossRestarts() = runBlocking {
        reply = 200 to tokens("one")
        assertEquals(AccountResult.SignedIn, account().signIn("a@b.fr", "secret123"))
        assertEquals("a@b.fr", account().session.value?.email)
        assertTrue("le mot de passe ne doit pas être écrit", "secret123" !in File(tmp.root, "account.json").readText())
    }

    @Test fun signUpWithoutSessionAsksToConfirmTheEmail() = runBlocking {
        reply = 200 to """{"id":"u1","email":"a@b.fr"}"""
        val account = account()
        assertEquals(AccountResult.ConfirmEmail, account.signUp("a@b.fr", "secret123"))
        assertNull(account.session.value)
    }

    @Test fun wrongPasswordIsExplained() = runBlocking {
        reply = 400 to """{"error_code":"invalid_credentials"}"""
        assertEquals(AccountResult.Failed("E-mail ou mot de passe incorrect"), account().signIn("a@b.fr", "nope"))
    }

    @Test fun anExpiredTokenIsRenewed() = runBlocking {
        reply = 200 to tokens("one")
        val account = account()
        account.signIn("a@b.fr", "secret123")
        assertEquals("one", account.accessToken())
        time += 3_600_000
        reply = 200 to tokens("two")
        assertEquals("two", account.accessToken())
    }

    @Test fun aRevokedSessionSignsOutButAServerErrorDoesNot() = runBlocking {
        reply = 200 to tokens("one")
        val account = account()
        account.signIn("a@b.fr", "secret123")
        time += 3_600_000
        reply = 500 to ""
        assertNull(account.accessToken())
        assertEquals("u1", account.session.value?.userId)
        reply = 400 to """{"error_code":"refresh_token_not_found"}"""
        assertNull(account.accessToken())
        assertNull(account.session.value)
    }

    private val confirmLink = "https://unison.lthb.fr/auth/confirm/#access_token=A1&refresh_token=R1&expires_in=3600&token_type=bearer&type=signup"

    @Test fun signUpAsksForTheConfirmationPageAsRedirect() = runBlocking {
        reply = 200 to """{"id":"u1","email":"a@b.fr"}"""
        account().signUp("a@b.fr", "secret123")
        assertTrue(requests.last(), requests.last().contains("redirect_to=https%3A%2F%2Funison.lthb.fr%2Fauth%2Fconfirm%2F"))
    }

    @Test fun theConfirmationLinkSignsInTheAccountCreatedOnThisPhone() = runBlocking {
        reply = 200 to """{"id":"u1","email":"a@b.fr"}"""
        val account = account()
        assertEquals(AccountResult.ConfirmEmail, account.signUp("A@b.fr ", "secret123"))
        assertEquals(AccountResult.SignedIn, account.completeEmailLink(confirmLink))
        assertEquals("GET /auth/v1/user", requests.last())
        assertEquals("u1", account.session.value?.userId)
        assertEquals("A1", account.accessToken())
        // The link is single-use on this phone: the pending sign-up is gone.
        assertTrue(account.completeEmailLink(confirmLink) is AccountResult.Failed)
    }

    @Test fun aLinkForAnAccountNotCreatedHereIsRefused() = runBlocking {
        reply = 200 to """{"id":"evil","email":"attacker@x.fr"}"""
        val account = account()
        reply = 200 to """{"id":"u1","email":"a@b.fr"}"""
        account.signUp("a@b.fr", "secret123")
        reply = 200 to """{"id":"evil","email":"attacker@x.fr"}"""
        assertTrue(account.completeEmailLink("unison://auth/callback?access_token=X&refresh_token=Y") is AccountResult.Failed)
        assertNull(account.session.value)
    }

    @Test fun anExpiredLinkIsExplained() = runBlocking {
        val result = account().completeEmailLink("unison://auth/callback?error=access_denied&error_code=otp_expired&error_description=Email+link+is+invalid")
        assertTrue(result is AccountResult.Failed && "expiré" in result.message)
    }

    @Test fun onlyConfirmationLinksAreRecognised() {
        assertTrue(EmailLink.matches(confirmLink))
        assertTrue(EmailLink.matches("unison://auth/callback?access_token=a"))
        assertFalse(EmailLink.matches("unison://join?x=1"))
        assertFalse(EmailLink.matches("https://evil.example/auth/confirm#access_token=a"))
        assertEquals("R1", EmailLink.params(confirmLink)?.get("refresh_token"))
        assertEquals("a b", EmailLink.params("unison://auth/callback?error_description=a+b")?.get("error_description"))
    }

    @Test fun deletingTheAccountForgetsItHere() = runBlocking {
        reply = 200 to tokens("one")
        val account = account()
        account.signIn("a@b.fr", "secret123")
        reply = 200 to ""
        assertEquals(AccountResult.SignedIn, account.deleteAccount())
        assertNull(account.session.value)
        assertTrue(!File(tmp.root, "account.json").exists())
    }

    @Test fun aRefusedDeletionKeepsTheSession() = runBlocking {
        reply = 200 to tokens("one")
        val account = account()
        account.signIn("a@b.fr", "secret123")
        reply = 500 to """{"code":"XX000","message":"boom"}"""
        assertTrue(account.deleteAccount() is AccountResult.Failed)
        assertEquals("u1", account.session.value?.userId)
    }

    @Test fun deletingWithoutAccountAsksToSignIn() = runBlocking {
        assertTrue(account().deleteAccount() is AccountResult.Failed)
    }
}
