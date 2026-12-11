package fr.lulu.unison

import com.sun.net.httpserver.HttpServer
import fr.lulu.unison.account.Account
import fr.lulu.unison.account.AccountResult
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import org.junit.After
import org.junit.Assert.assertEquals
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
    private val server = HttpServer.create(InetSocketAddress("127.0.0.1", 0), 0).apply {
        createContext("/") { exchange ->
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
