package fr.lulu.unison

import fr.lulu.unison.account.Account
import fr.lulu.unison.account.Remote
import fr.lulu.unison.account.Resume
import fr.lulu.unison.model.Track
import fr.lulu.unison.session.Cmd
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.model.PlayAnchor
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

    @Test fun aLibraryChangeElsewhereAsksForASync() {
        val changed = Remote.Message.Changed("phone")
        assertEquals("""{"kind":"changed","from":"phone"}""", Remote.encode(changed).toString())
        assertEquals(changed, Remote.decode(Remote.encode(changed)))
        val devices = Remote.Devices()
        assertEquals(Remote.Reaction.Sync, devices.receive(changed, "pc", 0))
        assertEquals(Remote.Reaction.Nothing, devices.receive(changed, "phone", 0))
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
        assertFalse(Remote.stateDue(said, Resume.Playing(track, 10_000, true), 10_000))
        assertTrue(Remote.stateDue(said, Resume.Playing(track, 20_000, true), 20_000))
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

    private fun queue(id: String, playing: Boolean) = SessionSnapshot(
        anchor = PlayAnchor(QueueItem("uid-$id", track.copy(id = id), "me"), 1_000, 0, playing),
    )

    /** Un faux lecteur : une file, et ce qu'on lui a demandé. [isMine] simule un invité quand faux. */
    private inner class Fake(start: Resume.Playing? = null, private val isMine: Boolean = true) : Remote.Player {
        @Volatile var queue: SessionSnapshot = start?.let { queue(it.track.id, it.playing) } ?: SessionSnapshot()
        val done = CopyOnWriteArrayList<Remote.Action>()
        fun current() = queue.anchor.item?.let { it.track.id to queue.anchor.playing }
        override fun playing() = queue.anchor.item?.let { Resume.Playing(it.track, queue.anchor.positionMs, queue.anchor.playing) }
        override fun perform(action: Remote.Action) {
            done.add(action)
            if (action == Remote.Action.Pause) apply(Cmd.Pause)
        }
        override fun snapshot() = queue
        override fun apply(cmd: Cmd) {
            if (cmd == Cmd.Pause) queue = queue.copy(anchor = queue.anchor.copy(playing = false))
            if (cmd is Cmd.PlayTracks) queue = queue(cmd.tracks.first().id, true)
        }
        override fun take(snapshot: SessionSnapshot) { queue = snapshot }
        override fun mine() = isMine
    }

    @Test fun theQueueIsOnlySentAgainWhenItChanges() {
        val playing = queue("a", true)
        assertTrue(Remote.snapshotDue(null, playing, 0))
        val later = playing.copy(anchor = playing.anchor.copy(positionMs = playing.anchor.positionMs + 60_000))
        assertFalse(Remote.snapshotDue(playing to 0L, later, 60_000))
        assertFalse(Remote.snapshotDue(queue("a", false) to 0L, queue("a", false), 60_000))
        assertTrue(Remote.snapshotDue(playing to 0L, queue("b", true), 1_000))
        assertTrue(Remote.snapshotDue(queue("a", false) to 0L, queue("a", false), 120_000))
    }

    /** [Remote.Player.mine] renvoie faux pour un invité : le choix ne doit alors rien changer. */
    @Test fun aGuestCannotChooseADevice() {
        val account = Account(File(tmp.root, "account.json"), OkHttpClient(), "http://localhost", "key")
        val remote = Remote(account, OkHttpClient(), "phone", "phone", "http://localhost", "key")
        val player = Fake(Resume.Playing(track, 1_000, true), isMine = false)
        remote.choose("pc", player)
        assertEquals(null, remote.target.value)
        assertEquals("a" to true, player.current())
    }

    /** Un fichier qui n'existe que sur ce téléphone ne peut pas suivre sur un autre appareil : il doit se mettre en
     * pause au lieu de continuer à jouer tout seul pendant qu'on pilote la file (vide) de l'autre appareil. */
    @Test fun aLocalOnlyTrackIsPausedWhenSwitchingDevice() {
        val account = Account(File(tmp.root, "account.json"), OkHttpClient(), "http://localhost", "key")
        val remote = Remote(account, OkHttpClient(), "phone", "phone", "http://localhost", "key")
        val player = Fake(Resume.Playing(track.copy(id = "local:a"), 1_000, true))
        remote.choose("pc", player)
        assertEquals("pc", remote.target.value)
        assertEquals("local:a" to false, player.current())
    }

    @Test fun playbackMovesToTheChosenDeviceAndBack() = runBlocking {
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
        val pcPlayer = Fake()
        val phonePlayer = Fake(Resume.Playing(track, 1_000, true))
        // Un seul fil, comme dans l'app, où le choix et le lecteur passent par le fil principal.
        val jobs = listOf(launch { pc.run(pcPlayer) }, launch { phone.run(phonePlayer) })
        try {
            withTimeout(10_000) {
                while (phone.devices.value.none { it.id == "pc" && it.pickable }) delay(25)

                // Choisi d'un seul côté : la musique passe sur le PC, qui n'a rien eu à faire.
                phone.choose("pc", phonePlayer)
                while (pcPlayer.current() != "a" to true) delay(25)
                assertEquals("a" to false, phonePlayer.current())
                while (phone.mirror.value.anchor.item?.track?.id != "a") delay(25)

                // Un titre lancé depuis le téléphone part sur le PC.
                phone.sendCmd("pc", Cmd.PlayTracks(listOf(track.copy(id = "b"))))
                while (phone.mirror.value.anchor.item?.track?.id != "b") delay(25)
                assertEquals("b" to true, pcPlayer.current())

                // Retour sur le téléphone : il continue la lecture, le PC s'arrête.
                phone.choose(null, phonePlayer)
                assertEquals("b" to true, phonePlayer.current())
                while (pcPlayer.current() != "b" to false) delay(25)
            }
        } finally {
            jobs.forEach { it.cancelAndJoin() }
            relay.sockets.forEach { it.close(1000, null) }
            server.close()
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

    @Test fun anIdlePhoneLeavesTheChannelAndComesBack() = runBlocking {
        val relay = Relay()
        val server = MockWebServer()
        repeat(3) { server.enqueue(MockResponse.Builder().webSocketUpgrade(relay).build()) }
        server.start()
        val url = server.url("/").toString().trimEnd('/')
        val file = File(tmp.root, "account.json")
        file.writeText("""{"userId":"user-1","email":"a@b.c","accessToken":"t","refreshToken":"r","expiresAt":4000000000000}""")
        val http = OkHttpClient()
        fun remote(id: String) = Remote(Account(file, http, url, "key"), http, id, id, url, "key")
        val pc = remote("pc")
        val phone = remote("phone")
        val active = kotlinx.coroutines.flow.MutableStateFlow(true)
        val jobs = listOf(
            launch(Dispatchers.Default) { pc.run(Fake()) },
            launch(Dispatchers.Default) { phone.run(Fake(Resume.Playing(track, 1_000, false)), active) },
        )
        try {
            withTimeout(10_000) {
                while (pc.devices.value.none { it.id == "phone" }) delay(25)
                // En arrière-plan sans musique : le téléphone dit au revoir et coupe.
                active.value = false
                while (pc.devices.value.any { it.id == "phone" }) delay(25)
                assertTrue(phone.devices.value.isEmpty())
                active.value = true
                while (pc.devices.value.none { it.id == "phone" }) delay(25)
            }
        } finally {
            jobs.forEach { it.cancelAndJoin() }
            relay.sockets.forEach { it.close(1000, null) }
            server.close()
        }
    }
}
