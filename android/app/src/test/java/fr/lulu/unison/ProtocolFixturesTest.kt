package fr.lulu.unison

import fr.lulu.unison.account.Remote
import fr.lulu.unison.model.PlayAnchor
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.model.RepeatMode
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.model.Track
import fr.lulu.unison.session.Cmd
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.jsonObject
import org.junit.Assert.assertEquals
import org.junit.Test
import java.io.File

/**
 * Le protocole du canal temps réel, tel qu'écrit dans `protocol/fixtures/remote.json` et testé aussi par l'app PC
 * (`tests/fixtures.rs`) : les deux apps ne peuvent plus s'écarter sans qu'un test casse.
 */
class ProtocolFixturesTest {
    private val fixtures = Json.parseToJsonElement(fixtureFile("remote.json").readText()).jsonObject

    /** Le dépôt est un monorepo : on remonte depuis le dossier du module jusqu'à `protocol/`. */
    private fun fixtureFile(name: String): File {
        var dir: File? = File("").absoluteFile
        while (dir != null) {
            val f = File(dir, "protocol/fixtures/$name")
            if (f.isFile) return f
            dir = dir.parentFile
        }
        error("protocol/fixtures/$name introuvable")
    }

    /** Un hôte refuse toute autre version : le téléphone et le PC doivent parler la même. */
    @Test fun theSessionProtocolMatchesTheDesktop() {
        val session = Json.parseToJsonElement(fixtureFile("session.json").readText()).jsonObject
        assertEquals(session.getValue("protocol").toString().toInt(), fr.lulu.unison.model.JoinInfo.PROTOCOL)
    }

    private val track = Track("a", "Titre", "Artiste", "Album", "https://example.com/a.jpg", 200_000, false)

    private val item = QueueItem("u", track, "me")
    private val snapshot = SessionSnapshot(
        queue = listOf(item), anchor = PlayAnchor(item, 5_000, 0, true), repeat = RepeatMode.ALL,
    )

    private val expected: Map<String, Remote.Message> = mapOf(
        "hello" to Remote.Message.Hello("pc"),
        "stateIdle" to Remote.Message.State("pc", "Bureau", null, 0, false, 2),
        "statePlaying" to Remote.Message.State("pc", "Bureau", track, 10_000, true, 2),
        "play" to Remote.Message.Command("pc", "phone", Remote.Action.Play),
        "pause" to Remote.Message.Command("pc", "phone", Remote.Action.Pause),
        "next" to Remote.Message.Command("pc", "phone", Remote.Action.Next),
        "previous" to Remote.Message.Command("pc", "phone", Remote.Action.Previous),
        "seek" to Remote.Message.Command("pc", "phone", Remote.Action.Seek(5_000)),
        "watch" to Remote.Message.Watch("pc", "phone"),
        "cmd" to Remote.Message.Control("pc", "phone", Cmd.PlayTracks(listOf(track))),
        "transfer" to Remote.Message.Transfer("pc", "phone", snapshot),
        "changed" to Remote.Message.Changed("pc"),
        "bye" to Remote.Message.Bye("pc"),
    )

    private fun list(side: String) = fixtures.getValue(side).jsonObject

    @Test fun androidSendsExactlyItsFixtures() {
        val mine = list("fromAndroid")
        for ((name, message) in expected) assertEquals(name, mine.getValue(name), Remote.encode(message))
        assertEquals(expected.size, mine.size)
    }

    @Test fun androidReadsWhatBothAppsSend() {
        for (side in listOf("fromPc", "fromAndroid")) {
            val list = list(side)
            for ((name, message) in expected) assertEquals("$side.$name", message, Remote.decode(list.getValue(name) as JsonObject))
        }
    }
}
