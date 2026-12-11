package fr.lulu.unison

import fr.lulu.unison.account.Account
import fr.lulu.unison.account.Remote
import fr.lulu.unison.account.Resume
import fr.lulu.unison.model.Track
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.cancelAndJoin
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import mockwebserver3.MockResponse
import mockwebserver3.MockWebServer
import okhttp3.OkHttpClient
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.util.concurrent.CopyOnWriteArrayList

class RemoteTest {
    @get:Rule val tmp = TemporaryFolder()

    private val track = Track("a", "a", "x", "", "", 200_000)

    @Test fun messagesHaveTheShapeThePcExpects() {
        val command = Remote.Message.Command("a", "b", Remote.Action.Seek(5))
        assertEquals("""{"kind":"command","from":"a","to":"b","action":"seek","positionMs":5}""", Remote.encode(command).toString())
        assertEquals(command, Remote.decode(Remote.encode(command)))
        val state = Remote.Message.State("a", "PC", track, 10, true)
        assertEquals(state, Remote.decode(Remote.encode(state)))
        // Le PC écrit « track: null » quand rien ne joue.
        val idle = Json.parseToJsonElement("""{"kind":"state","from":"a","name":"PC","track":null,"positionMs":0,"playing":false}""")
        assertEquals(Remote.Message.State("a", "PC", null, 0, false), Remote.decode(idle.jsonObject))
    }

    @Test fun aDeviceAdvancesWhilePlayingAndDisappearsWhenSilent() {
        val devices = Remote.Devices()
        devices.receive(Remote.Message.State("pc", "PC", track, 10_000, true), "phone", 1_000)
        assertEquals(13_000L, devices.list(4_000).single().positionMs)
        assertTrue(devices.list(60_000).isEmpty())
    }

    @Test fun stateIsRepeatedOnChangeAndFromTimeToTime() {
        val said = Resume.Playing(track, 0, true) to 0L
        assertFalse(Remote.stateDue(said, Resume.Playing(track, 3_000, true), 3_000))
        assertTrue(Remote.stateDue(said, Resume.Playing(track, 3_000, false), 3_000))
        assertTrue(Remote.stateDue(said, null, 3_000))
        assertTrue(Remote.stateDue(said, Resume.Playing(track, 10_000, true), 10_000))
        assertFalse(Remote.stateDue(null to 0L, null, 3_000))
    }

    /** Un faux serveur temps réel : accepte les canaux et relaie les diffusions aux autres connexions. */
    private class Relay : WebSocketListener() {
        val sockets = CopyOnWriteArrayList<WebSocket>()

        override fun onOpen(webSocket: WebSocket, response: Response) { sockets.add(webSocket) }

        override fun onMessage(webSocket: WebSocket, text: String) {
            val v = Json.parseToJsonElement(text).jsonObject
            when (v["event"]!!.jsonPrimitive.content) {
                "phx_join" -> webSocket.send("""{"topic":${v["topic"]},"event":"phx_reply","payload":{"status":"ok","response":{}},"ref":${v["ref"]}}""")
                "broadcast" -> sockets.filter { it !== webSocket }.forEach { it.send(text) }
            }
        }
    }

    private class Fake(@Volatile var now: Resume.Playing? = null) : Remote.Player {
        val done = CopyOnWriteArrayList<Remote.Action>()
        override fun playing() = now
        override fun perform(action: Remote.Action) {
            done.add(action)
            if (action == Remote.Action.Pause) now = now?.copy(playing = false)
        }
    }

    @Test fun oneDeviceSeesAndPausesTheOther() = runBlocking {
        val relay = Relay()
        val server = MockWebServer()
        repeat(2) { server.enqueue(MockResponse.Builder().webSocketUpgrade(relay).build()) }
        server.start()
        val url = server.url("/").toString().trimEnd('/')
        val file = File(tmp.root, "account.json")
        file.writeText("""{"userId":"user-1","email":"a@b.c","accessToken":"t","refreshToken":"r","expiresAt":4000000000000}""")
        val http = OkHttpClient()
        fun remote(id: String) = Remote(Account(file, http, url, "key"), http, id, id, url, "key")
        val pc = remote("pc")
        val phone = remote("phone")
        val pcPlayer = Fake(Resume.Playing(track, 1_000, true))
        val jobs = listOf(
            launch(Dispatchers.Default) { pc.run(pcPlayer) },
            launch(Dispatchers.Default) { phone.run(Fake()) },
        )
        try {
            withTimeout(10_000) {
                while (phone.devices.value.none { it.id == "pc" && it.playing }) delay(25)
                phone.send("pc", Remote.Action.Pause)
                while (Remote.Action.Pause !in pcPlayer.done) delay(25)
                while (phone.devices.value.none { it.id == "pc" && !it.playing }) delay(25)
            }
        } finally {
            jobs.forEach { it.cancelAndJoin() }
            relay.sockets.forEach { it.close(1000, null) }
            server.close()
        }
    }
}
