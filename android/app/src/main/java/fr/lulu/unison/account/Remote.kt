package fr.lulu.unison.account

import fr.lulu.unison.library.LocalTrackId
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.model.Track
import fr.lulu.unison.session.Cmd
import fr.lulu.unison.session.ProtocolJson
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.selects.onTimeout
import kotlinx.coroutines.selects.select
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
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
 * Contrôle à distance, façon Spotify Connect : depuis un appareil, on choisit sur lequel du compte la musique se joue.
 * Celui qui pilote affiche la file de l'autre à la place de la sienne et lui envoie ses commandes, sans jouer de son.
 * Les appareils se parlent par un canal temps réel privé de Supabase. Même protocole que `remote.rs` dans l'app PC.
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
        data class State(val from: String, val name: String, val track: Track?, val positionMs: Long, val playing: Boolean, val v: Int = 0) : Message
        /** Commande des versions 2.17 et antérieures, toujours comprise. */
        data class Command(val from: String, val to: String, val action: Action) : Message
        data class Bye(val from: String) : Message
        /** « J'ai changé des favoris ou des playlists » : les autres se synchronisent tout de suite. */
        data class Changed(val from: String) : Message
        /** « Je te pilote » : envoie-moi ta file, et tiens-moi au courant. */
        data class Watch(val from: String, val to: String) : Message
        /** La file de l'appareil piloté. La position de l'ancre est celle au moment de l'envoi. */
        data class Snapshot(val from: String, val to: String, val snapshot: SessionSnapshot) : Message
        data class Control(val from: String, val to: String, val cmd: Cmd) : Message
        /** « Continue ma lecture » : la file à jouer. */
        data class Transfer(val from: String, val to: String, val snapshot: SessionSnapshot) : Message
    }

    /** Un autre appareil du compte ; [positionMs] est estimée au moment de la liste. */
    data class Device(
        val id: String, val name: String, val track: Track?, val positionMs: Long, val playing: Boolean,
        /** Faux pour un appareil à mettre à jour : il se voit, mais ne peut pas être choisi. */
        val pickable: Boolean = false,
    )

    /** Ce qu'un message reçu demande de faire. */
    sealed interface Reaction {
        data object Nothing : Reaction
        data object SendState : Reaction
        data class Perform(val action: Action) : Reaction
        data object Sync : Reaction
        /** Cet appareil nous pilote. */
        data class Watched(val by: String) : Reaction
        data class Apply(val cmd: Cmd) : Reaction
        data class Take(val snapshot: SessionSnapshot) : Reaction
        /** La file d'un appareil, à afficher si c'est celui qu'on pilote. */
        data class Mirror(val from: String, val snapshot: SessionSnapshot) : Reaction
    }

    /** Les autres appareils entendus récemment. */
    class Devices {
        private val seen = mutableMapOf<String, Pair<Device, Long>>()

        fun receive(m: Message, me: String, at: Long): Reaction {
            when (m) {
                is Message.Hello -> if (m.from != me) return Reaction.SendState
                is Message.State -> if (m.from != me) seen[m.from] = Device(m.from, m.name, m.track, m.positionMs, m.playing, m.v >= VERSION) to at
                is Message.Command -> if (m.to == me && m.from != me) return Reaction.Perform(m.action)
                is Message.Bye -> seen.remove(m.from)
                is Message.Changed -> if (m.from != me) return Reaction.Sync
                is Message.Watch -> if (m.to == me && m.from != me) return Reaction.Watched(m.from)
                is Message.Control -> if (m.to == me && m.from != me) return Reaction.Apply(m.cmd)
                is Message.Transfer -> if (m.to == me && m.from != me) return Reaction.Take(m.snapshot)
                is Message.Snapshot -> if (m.to == me && m.from != me) return Reaction.Mirror(m.from, m.snapshot)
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
        /** La file d'ici, avec la position du moment dans l'ancre ; null pendant une session à plusieurs. */
        fun snapshot(): SessionSnapshot?
        fun apply(cmd: Cmd)
        /** Continue ici la lecture d'un autre appareil. */
        fun take(snapshot: SessionSnapshot)
        /** Faux si on ne pilote pas vraiment la lecture ici (invité d'une session, à plusieurs, ou blind test) :
         * on ne peut alors ni afficher ni choisir un autre appareil. */
        fun mine(): Boolean
    }

    private val _devices = MutableStateFlow<List<Device>>(emptyList())
    val devices: StateFlow<List<Device>> = _devices.asStateFlow()
    private val outbox = Channel<Message>(Channel.UNLIMITED)
    private val _changed = MutableSharedFlow<Unit>(extraBufferCapacity = 1)
    /** Un autre appareil annonce un changement de la bibliothèque. */
    val changed: SharedFlow<Unit> = _changed.asSharedFlow()

    private val _target = MutableStateFlow<String?>(null)
    /** L'appareil qu'on pilote, ou null si la musique se joue ici. */
    val target: StateFlow<String?> = _target.asStateFlow()
    private val _mirror = MutableStateFlow(SessionSnapshot())
    /** La file de l'appareil piloté, ancrée sur l'horloge d'ici. */
    val mirror: StateFlow<SessionSnapshot> = _mirror.asStateFlow()
    @Volatile private var since = 0L
    @Volatile private var watchedAt = 0L

    /** Envoie [cmd] à l'appareil [to]. */
    fun sendCmd(to: String, cmd: Cmd) { outbox.trySend(Message.Control(deviceId, to, cmd)) }

    /** Choisit où la musique se joue : null pour ici. La lecture en cours suit. */
    fun choose(to: String?, player: Player) {
        // Un invité d'une session à plusieurs ne pilote pas vraiment la lecture : le choix ne mènerait à rien,
        // mais figerait l'interface sur un appareil qui ne joue en fait jamais (SessionManager.control() refuse).
        if (!player.mine()) return
        val current = _target.value
        if (current == to) return
        // La lecture qui est en cours en ce moment, ici ou sur l'appareil piloté.
        val playing = if (current == null) player.snapshot() else _mirror.value.let { s ->
            s.copy(anchor = s.anchor.copy(positionMs = s.anchor.positionAt(now())))
        }
        val moving = playing?.takeIf(::movable)
        // Un fichier qui n'est que sur ce téléphone ne peut pas suivre sur l'autre appareil (moving == null) : on le
        // met quand même en pause, sinon il continue de jouer tout seul pendant qu'on pilote une file vide ailleurs.
        if (playing != null) if (current == null) player.apply(Cmd.Pause) else sendCmd(current, Cmd.Pause)
        if (to == null) {
            release()
            moving?.let(player::take)
        } else {
            _mirror.value = SessionSnapshot()
            since = now()
            watchedAt = 0
            _target.value = to
            moving?.let { outbox.trySend(Message.Transfer(deviceId, to, trimmed(it))) }
            outbox.trySend(Message.Watch(deviceId, to))
        }
    }

    /** Arrête de piloter, sans rien déplacer. */
    fun release() {
        _target.value = null
        _mirror.value = SessionSnapshot()
    }

    /** Demande à l'appareil [to] de faire [action]. */
    fun send(to: String, action: Action) { outbox.trySend(Message.Command(deviceId, to, action)) }

    /** Prévient les autres appareils qu'on vient d'envoyer des favoris ou des playlists. */
    fun announceChanged() { outbox.trySend(Message.Changed(deviceId)) }

    /**
     * Reste sur le canal tant qu'un compte est connecté et que [active] le demande (app à l'écran, ou musique en
     * cours), et s'y reconnecte après une coupure. Inactif, le téléphone dit au revoir et coupe : pas de réseau ni de
     * batterie pour rien en arrière-plan.
     */
    suspend fun run(player: Player, active: StateFlow<Boolean> = MutableStateFlow(true)) {
        var wait = 1L
        while (true) {
            if (!active.value) active.first { it }
            val user = account.session.value?.userId
            if (user != null) {
                // Une commande donnée pendant qu'on était coupé n'a plus de sens.
                while (outbox.tryReceive().isSuccess) Unit
                val started = now()
                var failed = false
                try {
                    session(user, player, active)
                } catch (e: CancellationException) {
                    throw e
                } catch (e: Exception) {
                    failed = true
                    System.err.println("contrôle à distance : ${e.message}")
                } finally {
                    _devices.value = emptyList()
                }
                // Une connexion qui a tenu, ou quittée volontairement, repart vite ; un refus répété s'espace.
                wait = if (!failed || now() - started > 60_000) 1 else (wait * 2).coerceAtMost(60)
            } else wait = 1
            delay(wait * 1000)
        }
    }

    @OptIn(ExperimentalCoroutinesApi::class)
    private suspend fun session(user: String, player: Player, active: StateFlow<Boolean>) {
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
        // Ceux qui nous pilotent (et quand ils l'ont dit), et la dernière file qu'on leur a envoyée.
        val watchers = mutableMapOf<String, Long>()
        var sent: Pair<SessionSnapshot, Long>? = null
        // Après une reconnexion, on laisse à l'appareil piloté le temps de se redire présent.
        since = now()
        watchedAt = 0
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
                                // Un appareil qui (re)arrive n'a pas forcément notre file : elle repart aussi.
                                Reaction.SendState -> { said = null; sent = null }
                                is Reaction.Perform -> player.perform(r.action)
                                Reaction.Sync -> _changed.tryEmit(Unit)
                                // Celui qui nous pilote ne peut pas être piloté par nous en même temps.
                                is Reaction.Watched -> {
                                    release()
                                    if (watchers.put(r.by, now()) == null) sent = null
                                }
                                is Reaction.Apply -> { release(); player.apply(r.cmd) }
                                is Reaction.Take -> { release(); player.take(r.snapshot) }
                                is Reaction.Mirror -> if (_target.value == r.from) {
                                    _mirror.value = r.snapshot.copy(anchor = r.snapshot.anchor.copy(hostTimeMs = now()))
                                }
                                Reaction.Nothing, null -> Unit
                            }
                        }
                    }
                }
                // Déconnexion, changement de compte, ou app plus utilisée : on quitte le canal.
                if (account.session.value?.userId != user || !active.value) {
                    // En arrière-plan le choix est gardé ; un autre compte, lui, n'a pas cet appareil.
                    if (account.session.value?.userId != user) release()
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
                        broadcast(Message.State(deviceId, name, playing?.track, playing?.positionMs ?: 0, playing?.playing == true, VERSION))
                        said = playing to at
                    }

                    // Côté piloté : la file part vers ceux qui nous pilotent, à chaque changement.
                    watchers.values.removeAll { at - it > 3 * WATCH_EVERY_MS }
                    if (watchers.isNotEmpty()) player.snapshot()?.let { snapshot ->
                        if (snapshotDue(sent, snapshot, at)) {
                            watchers.keys.forEach { broadcast(Message.Snapshot(deviceId, it, trimmed(snapshot))) }
                            sent = snapshot to at
                        }
                    }
                }
                _devices.value = devices.list(at)

                // Côté pilote : on lâche si l'autre disparaît, ou si la musique repart ici.
                val target = _target.value
                if (joined && target != null) {
                    val gone = at - since > 5_000 && _devices.value.none { it.id == target }
                    val here = player.snapshot()?.anchor?.playing != false
                    if (gone || here) release()
                    else if (at - watchedAt >= WATCH_EVERY_MS) {
                        watchedAt = at
                        broadcast(Message.Watch(deviceId, target))
                    }
                }
            }
        } finally {
            socket.close(1000, null)
        }
    }

    companion object {
        /**
         * Un appareil redit son état à ce rythme, même sans changement. Doit rester sous 25 s : c'est le délai après
         * lequel les versions d'avant décembre 2026 considèrent un appareil parti.
         */
        private const val STATE_EVERY_MS = 20_000L
        /** Sans nouvelles pendant ce temps, un appareil n'est plus là (deux battements manqués). */
        private const val GONE_AFTER_MS = 45_000L
        /** Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite. */
        private const val JUMP_MS = 2_000L
        private const val HEARTBEAT_EVERY_MS = 20_000L
        private const val TICK_MS = 300L
        /** Version annoncée dans l'état : à partir de 2, un appareil peut être choisi pour jouer la musique d'un autre. */
        const val VERSION = 2
        /** Celui qui pilote le redit à ce rythme ; sans nouvelles pendant trois fois ce temps, on ne lui envoie plus la file. */
        private const val WATCH_EVERY_MS = 5_000L
        /**
         * La file n'est renvoyée que quand elle change : elle pèse lourd sur le quota du serveur. Ce rappel rattrape un
         * message perdu.
         */
        private const val SNAPSHOT_EVERY_MS = 120_000L
        /** Deux envois de la file ne se suivent pas de plus près : un curseur tiré change la position à chaque tick. */
        private const val SNAPSHOT_MIN_GAP_MS = 1_000L
        /** Au-delà, la file envoyée est coupée : un message du canal a une taille limite. */
        private const val QUEUE_SENT = 200
        private const val HISTORY_SENT = 20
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

        /** La file a-t-elle assez changé pour être renvoyée à ceux qui pilotent ? */
        fun snapshotDue(last: Pair<SessionSnapshot, Long>?, now: SessionSnapshot, at: Long): Boolean {
            val (sent, sentAt) = last ?: return true
            if (at - sentAt < SNAPSHOT_MIN_GAP_MS) return false
            val a = sent.anchor
            val b = now.anchor
            val expected = a.positionMs + if (a.playing) at - sentAt else 0
            return at - sentAt >= SNAPSHOT_EVERY_MS || a.item?.uid != b.item?.uid || a.playing != b.playing ||
                abs(b.positionMs - expected) > JUMP_MS || sent.repeat != now.repeat || sent.shuffle != now.shuffle ||
                sent.autoplay != now.autoplay || sent.queue.map { it.uid } != now.queue.map { it.uid }
        }

        /** La file telle qu'on l'envoie : raccourcie, sans blind test ni les fichiers qui ne sont que sur ce téléphone. */
        private fun trimmed(s: SessionSnapshot) = s.copy(
            queue = s.queue.filterNot { LocalTrackId.isLocal(it.track.id) }.take(QUEUE_SENT),
            history = s.history.filterNot { LocalTrackId.isLocal(it.track.id) }.takeLast(HISTORY_SENT),
            queueOrder = s.queueOrder.take(QUEUE_SENT), blind = null,
        )

        /** La lecture en cours dans [s], si elle peut passer sur un autre appareil. */
        private fun movable(s: SessionSnapshot) =
            s.anchor.playing && s.anchor.item?.let { !LocalTrackId.isLocal(it.track.id) } == true

        private fun encode(s: SessionSnapshot) = ProtocolJson.encodeToJsonElement(SessionSnapshot.serializer(), s)

        private fun snapshot(e: JsonElement?): SessionSnapshot? =
            e?.let { runCatching { ProtocolJson.decodeFromJsonElement(SessionSnapshot.serializer(), it) }.getOrNull() }

        fun encode(m: Message): JsonObject = buildJsonObject {
            when (m) {
                is Message.Hello -> { put("kind", "hello"); put("from", m.from) }
                is Message.Bye -> { put("kind", "bye"); put("from", m.from) }
                is Message.Changed -> { put("kind", "changed"); put("from", m.from) }
                is Message.State -> {
                    put("kind", "state"); put("from", m.from); put("name", m.name)
                    m.track?.let { t ->
                        putJsonObject("track") {
                            put("id", t.id); put("title", t.title); put("artist", t.artist); put("album", t.album)
                            put("cover", t.cover); put("durationMs", t.durationMs); put("explicit", t.explicit)
                        }
                    }
                    put("positionMs", m.positionMs); put("playing", m.playing); put("v", m.v)
                }
                is Message.Watch -> { put("kind", "watch"); put("from", m.from); put("to", m.to) }
                is Message.Control -> {
                    put("kind", "cmd"); put("from", m.from); put("to", m.to)
                    put("cmd", ProtocolJson.encodeToJsonElement(Cmd.serializer(), m.cmd))
                }
                is Message.Snapshot -> { put("kind", "snapshot"); put("from", m.from); put("to", m.to); put("snapshot", encode(m.snapshot)) }
                is Message.Transfer -> { put("kind", "transfer"); put("from", m.from); put("to", m.to); put("snapshot", encode(m.snapshot)) }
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
                "changed" -> Message.Changed(from)
                "state" -> Message.State(from, o.string("name"), (o["track"] as? JsonObject)?.let(::track), o.long("positionMs"), o.flag("playing"), o.long("v").toInt())
                "watch" -> Message.Watch(from, o.string("to"))
                "cmd" -> o["cmd"]?.let { runCatching { ProtocolJson.decodeFromJsonElement(Cmd.serializer(), it) }.getOrNull() }
                    ?.let { Message.Control(from, o.string("to"), it) }
                "snapshot" -> snapshot(o["snapshot"])?.let { Message.Snapshot(from, o.string("to"), it) }
                "transfer" -> snapshot(o["snapshot"])?.let { Message.Transfer(from, o.string("to"), it) }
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
