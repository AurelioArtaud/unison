package fr.lulu.unison.account

import fr.lulu.unison.model.Track
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.selects.onTimeout
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.WebSocket
import okhttp3.WebSocketListener
import kotlin.math.abs

/**
 * Contrôle à distance : les appareils connectés au même compte se voient et se commandent en direct, par un canal
 * temps réel privé de Supabase. Même protocole que `remote.rs` dans l'app PC.
 */
class Remote(
    private val account: Account,
    private val http: OkHttpClient,
    private val deviceId: String,
    private val name: String,
    private val baseUrl: String = Backend.URL,
    private val key: String = Backend.KEY,
    private val now: () -> Long = System::currentTimeMillis,
) {
    sealed interface Action {
        data object Play : Action
        data object Pause : Action
        data object Next : Action
        data object Previous : Action
        data class Seek(val positionMs: Long) : Action
    }

    sealed interface Message {
        /** « Qui est là ? » : les autres répondent avec leur état. */
        data class Hello(val from: String) : Message
        data class State(val from: String, val name: String, val track: Track?, val positionMs: Long, val playing: Boolean) : Message
        data class Command(val from: String, val to: String, val action: Action) : Message
        data class Bye(val from: String) : Message
    }

    /** Un autre appareil du compte ; [positionMs] est estimée au moment de la liste. */
    data class Device(val id: String, val name: String, val track: Track?, val positionMs: Long, val playing: Boolean)

    /** Ce qu'un message reçu demande de faire. */
    sealed interface Reaction {
        data object Nothing : Reaction
        data object SendState : Reaction
        data class Perform(val action: Action) : Reaction
    }

    /** Les autres appareils entendus récemment. */
    class Devices {
        private val seen = mutableMapOf<String, Pair<Device, Long>>()

        fun receive(m: Message, me: String, at: Long): Reaction {
            when (m) {
                is Message.Hello -> if (m.from != me) return Reaction.SendState
                is Message.State -> if (m.from != me) seen[m.from] = Device(m.from, m.name, m.track, m.positionMs, m.playing) to at
                is Message.Command -> if (m.to == me && m.from != me) return Reaction.Perform(m.action)
                is Message.Bye -> seen.remove(m.from)
            }
            return Reaction.Nothing
        }

        /** Les appareils présents, avec leur position avancée jusqu'à [at] ; ceux qui jouent d'abord. */
        fun list(at: Long): List<Device> = seen.values
            .filter { (_, heard) -> at - heard <= GONE_AFTER_MS }
            .map { (d, heard) ->
                if (!d.playing) return@map d
                val position = d.positionMs + (at - heard).coerceAtLeast(0)
                val duration = d.track?.durationMs ?: 0
                d.copy(positionMs = if (duration > 0) position.coerceAtMost(duration) else position)
            }
            .sortedWith(compareByDescending<Device> { it.playing }.thenBy { it.id })

        fun clear() = seen.clear()
    }

    /** Le lecteur de cet appareil, vu par la télécommande. */
    interface Player {
        /** Ce qui joue ici ; null s'il n'y a rien à montrer (rien de lancé, ou session à plusieurs). */
        fun playing(): Resume.Playing?
        fun perform(action: Action)
    }

    private val _devices = MutableStateFlow<List<Device>>(emptyList())
    val devices: StateFlow<List<Device>> = _devices.asStateFlow()
    private val outbox = Channel<Message>(Channel.UNLIMITED)

    /** Demande à l'appareil [to] de faire [action]. */
    fun send(to: String, action: Action) { outbox.trySend(Message.Command(deviceId, to, action)) }

    /** Reste sur le canal tant qu'un compte est connecté, et s'y reconnecte après une coupure. */
    suspend fun run(player: Player) {
        var wait = 1L
        while (true) {
            val user = account.session.value?.userId
            if (user != null) {
                // Une commande donnée pendant qu'on était coupé n'a plus de sens.
                while (outbox.tryReceive().isSuccess) Unit
                val started = now()
                try {
                    session(user, player)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    System.err.println("contrôle à distance : ${e.message}")
                } finally {
                    _devices.value = emptyList()
                }
                // Une connexion qui a tenu repart vite ; un refus répété s'espace.
                wait = if (now() - started > 60_000) 1 else (wait * 2).coerceAtMost(60)
            } else wait = 1
            delay(wait * 1000)
        }
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    private suspend fun session(user: String, player: Player) {
        var token = withContext(Dispatchers.IO) { account.accessToken() } ?: return
        val incoming = Channel<String>(Channel.UNLIMITED)
        val request = Request.Builder().url("$baseUrl/realtime/v1/websocket?apikey=$key&vsn=1.0.0").build()
        val socket = http.newWebSocket(request, object : WebSocketListener() {
            override fun onMessage(webSocket: WebSocket, text: String) { incoming.trySend(text) }
            override fun onClosing(webSocket: WebSocket, code: Int, reason: String) { incoming.close(IllegalStateException("connexion fermée")) }
            override fun onFailure(webSocket: WebSocket, t: Throwable, response: Response?) { incoming.close(IllegalStateException(t.message)) }
        })
        val topic = "realtime:unison:$user"
        var reference = 0
        fun frame(to: String, event: String, payload: JsonObject) {
            reference++
            socket.send(buildJsonObject {
                put("topic", to); put("event", event); put("payload", payload); put("ref", reference.toString()); put("join_ref", "1")
            }.toString())
        }
        fun broadcast(m: Message) = frame(topic, "broadcast", buildJsonObject {
            put("type", "broadcast"); put("event", EVENT); put("payload", encode(m))
        })
        val devices = Devices()
        var joined = false
        var said: Pair<Resume.Playing?, Long>? = null
        var beatAt = now()
        try {
            frame(topic, "phx_join", buildJsonObject {
                putJsonObject("config") {
                    putJsonObject("broadcast") { put("self", false); put("ack", false) }
                    putJsonObject("presence") { put("enabled", false) }
                    put("private", true)
                }
                put("access_token", token)
            })
            while (true) {
                var text: String? = null
                var command: Message? = null
                select<Unit> {
                    incoming.onReceive { text = it }
                    if (joined) outbox.onReceive { command = it }
                    onTimeout(TICK_MS) {}
                }
                command?.let { broadcast(it) }
                val v = text?.let { runCatching { Json.parseToJsonElement(it).jsonObject }.getOrNull() }
                if (v != null && v.string("topic") == topic) {
                    val payload = v["payload"] as? JsonObject
                    when (v.string("event")) {
                        "phx_reply" -> if (!joined) {
                            check(payload?.string("status") == "ok") { "canal refusé : ${payload?.get("response")}" }
                            joined = true
                            broadcast(Message.Hello(deviceId))
                        }
                        "phx_error", "phx_close" -> error("canal fermé")
                        "broadcast" -> if (payload?.string("event") == EVENT) {
                            val message = (payload["payload"] as? JsonObject)?.let(::decode)
                            when (val r = message?.let { devices.receive(it, deviceId, now()) }) {
                                Reaction.SendState -> said = null
                                is Reaction.Perform -> player.perform(r.action)
                                Reaction.Nothing, null -> Unit
                            }
                        }
                    }
                }
                // Déconnexion ou changement de compte : on quitte le canal.
                if (account.session.value?.userId != user) {
                    if (joined) broadcast(Message.Bye(deviceId))
                    return
                }
                val at = now()
                if (!joined) check(at - beatAt < 15_000) { "pas de réponse du canal" }
                if (at - beatAt >= HEARTBEAT_EVERY_MS) {
                    beatAt = at
                    frame("phoenix", "heartbeat", JsonObject(emptyMap()))
                    // Le jeton du compte expire : le canal doit recevoir le nouveau.
                    val fresh = withContext(Dispatchers.IO) { account.accessToken() }
                    if (fresh != null && fresh != token) {
                        token = fresh
                        frame(topic, "access_token", buildJsonObject { put("access_token", fresh) })
                    }
                }
                if (joined) {
                    val playing = player.playing()
                    if (stateDue(said, playing, at)) {
                        broadcast(Message.State(deviceId, name, playing?.track, playing?.positionMs ?: 0, playing?.playing == true))
                        said = playing to at
                    }
                }
                _devices.value = devices.list(at)
            }
        } finally {
            socket.close(1000, null)
        }
    }

    companion object {
        /** Un appareil redit son état à ce rythme, même sans changement. */
        private const val STATE_EVERY_MS = 10_000L
        /** Sans nouvelles pendant ce temps, un appareil n'est plus là. */
        private const val GONE_AFTER_MS = 25_000L
        /** Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite. */
        private const val JUMP_MS = 2_000L
        private const val HEARTBEAT_EVERY_MS = 20_000L
        private const val TICK_MS = 300L
        /** Nom de l'événement diffusé sur le canal. */
        private const val EVENT = "unison"

        /** Faut-il redire son état ? [last] est ce qui a été dit, et quand. */
        fun stateDue(last: Pair<Resume.Playing?, Long>?, now: Resume.Playing?, at: Long): Boolean {
            val (said, saidAt) = last ?: return true
            if (at - saidAt >= STATE_EVERY_MS) return true
            if (said == null || now == null) return said != now
            val expected = said.positionMs + if (said.playing) at - saidAt else 0
            return said.track.id != now.track.id || said.playing != now.playing || abs(now.positionMs - expected) > JUMP_MS
        }

        fun encode(m: Message): JsonObject = buildJsonObject {
            when (m) {
                is Message.Hello -> { put("kind", "hello"); put("from", m.from) }
                is Message.Bye -> { put("kind", "bye"); put("from", m.from) }
                is Message.State -> {
                    put("kind", "state"); put("from", m.from); put("name", m.name)
                    m.track?.let { t ->
                        putJsonObject("track") {
                            put("id", t.id); put("title", t.title); put("artist", t.artist); put("album", t.album)
                            put("cover", t.cover); put("durationMs", t.durationMs); put("explicit", t.explicit)
                        }
                    }
                    put("positionMs", m.positionMs); put("playing", m.playing)
                }
                is Message.Command -> {
                    put("kind", "command"); put("from", m.from); put("to", m.to)
                    put("action", when (m.action) {
                        Action.Play -> "play"
                        Action.Pause -> "pause"
                        Action.Next -> "next"
                        Action.Previous -> "previous"
                        is Action.Seek -> "seek"
                    })
                    if (m.action is Action.Seek) put("positionMs", m.action.positionMs)
                }
            }
        }

        /** Null pour un message incomplet ou d'un genre inconnu (une version plus récente de l'app). */
        fun decode(o: JsonObject): Message? {
            val from = o.string("from").ifEmpty { return null }
            return when (o.string("kind")) {
                "hello" -> Message.Hello(from)
                "bye" -> Message.Bye(from)
                "state" -> Message.State(from, o.string("name"), (o["track"] as? JsonObject)?.let(::track), o.long("positionMs"), o.flag("playing"))
                "command" -> {
                    val action = when (o.string("action")) {
                        "play" -> Action.Play
                        "pause" -> Action.Pause
                        "next" -> Action.Next
                        "previous" -> Action.Previous
                        "seek" -> Action.Seek(o.long("positionMs"))
                        else -> return null
                    }
                    Message.Command(from, o.string("to"), action)
                }
                else -> null
            }
        }

        private fun track(o: JsonObject): Track? {
            val id = o.string("id").ifEmpty { return null }
            return Track(id, o.string("title"), o.string("artist"), o.string("album"), o.string("cover"), o.long("durationMs"), o.flag("explicit"))
        }

        private fun JsonObject.string(name: String) = runCatching { this[name]?.jsonPrimitive?.contentOrNull }.getOrNull().orEmpty()
        private fun JsonObject.long(name: String) = runCatching { this[name]?.jsonPrimitive?.longOrNull }.getOrNull() ?: 0L
        private fun JsonObject.flag(name: String) = runCatching { this[name]?.jsonPrimitive?.booleanOrNull }.getOrNull() ?: false
    }
}
