package fr.lulu.unison.sync

import fr.lulu.unison.library.Library
import fr.lulu.unison.model.Track
import fr.lulu.unison.wrapped.PlayEventRow
import fr.lulu.unison.wrapped.WrappedLog
import kotlinx.coroutines.CompletableDeferred
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.channels.Channel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.withContext
import kotlinx.coroutines.withTimeout
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.long
import kotlinx.serialization.json.put
import org.java_websocket.client.WebSocketClient
import org.java_websocket.drafts.Draft_6455
import org.java_websocket.handshake.ServerHandshake
import java.io.File
import java.net.URI
import java.security.MessageDigest
import java.security.SecureRandom
import javax.crypto.Mac
import javax.crypto.spec.SecretKeySpec

/** Un ordinateur Unison appairé : où le joindre sur le réseau local, et le code partagé qui prouve qu'on se connaît. */
data class PcPairing(val host: String, val port: Int, val secret: String) {
    companion object {
        const val DEFAULT_PORT = 41414

        /**
         * Lit ce que l'ordinateur affiche : « 192.168.1.23:41414 K7QX-M2PD-9T4A » (le port est facultatif, le code
         * peut avoir des tirets ou des espaces).
         */
        fun parse(text: String): PcPairing? {
            if (text.trim().startsWith(SCHEME)) return fromLink(text.trim())
            val m = Regex("""^\s*([A-Za-z0-9._-]+)(?::(\d{1,5}))?[\s#/,;]+([A-Za-z0-9\- ]{8,})\s*$""").matchEntire(text) ?: return null
            val port = m.groupValues[2].ifEmpty { DEFAULT_PORT.toString() }.toInt().takeIf { it in 1..65535 } ?: return null
            val secret = normalize(m.groupValues[3])
            return if (secret.length >= 8) PcPairing(m.groupValues[1], port, secret) else null
        }

        const val SCHEME = "unison://sync"

        /** Le lien du QR code de l'ordinateur : `unison://sync?h=192.168.1.23&p=41414&k=K7QX-M2PD-9T4A`. */
        private fun fromLink(link: String): PcPairing? {
            val query = link.substringAfter('?', "").substringBefore('#')
            val args = query.split('&').mapNotNull { it.split('=', limit = 2).takeIf { kv -> kv.size == 2 }?.let { kv -> kv[0] to java.net.URLDecoder.decode(kv[1], "UTF-8") } }.toMap()
            val host = args["h"]?.takeIf { Regex("[A-Za-z0-9._-]{1,253}").matches(it) } ?: return null
            val port = (args["p"] ?: DEFAULT_PORT.toString()).toIntOrNull()?.takeIf { it in 1..65535 } ?: return null
            val secret = normalize(args["k"].orEmpty()).takeIf { it.length >= 8 } ?: return null
            return PcPairing(host, port, secret)
        }

        fun normalize(code: String) = code.uppercase().filter { it.isLetterOrDigit() }
    }
}

data class PcSyncUi(
    val pairing: PcPairing? = null,
    val busy: Boolean = false,
    /** Dernière synchro réussie, en millisecondes ; 0 si jamais. */
    val lastAt: Long = 0,
    /** Ce que la dernière tentative a donné, à afficher tel quel. */
    val message: String? = null,
)

class SyncException(message: String, cause: Throwable? = null) : Exception(message, cause)

/**
 * Synchro des écoutes avec l'application Unison d'un ordinateur du même réseau Wi-Fi. Le téléphone se connecte au
 * serveur de l'ordinateur, chacun prouve qu'il connaît le code d'appairage (sans l'envoyer), puis ils s'échangent
 * les écoutes que l'autre n'a pas encore. Aucun serveur tiers : tout reste entre les deux appareils.
 */
class PcSync(
    private val scope: CoroutineScope,
    private val file: File,
    private val library: Library,
    private val log: WrappedLog,
    private val deviceId: String,
    private val deviceName: suspend () -> String,
) {
    private val _ui = MutableStateFlow(PcSyncUi())
    val ui: StateFlow<PcSyncUi> = _ui.asStateFlow()
    private val lock = Mutex()
    private var lastAttempt = 0L

    init {
        runCatching {
            val o = Json.parseToJsonElement(file.readText()).jsonObject
            _ui.value = PcSyncUi(
                PcPairing(o["host"]!!.jsonPrimitive.content, o["port"]!!.jsonPrimitive.int, o["secret"]!!.jsonPrimitive.content),
                lastAt = o["lastAt"]?.jsonPrimitive?.long ?: 0,
            )
        }
    }

    private fun persist() {
        val u = _ui.value
        val p = u.pairing
        runCatching {
            if (p == null) file.delete()
            else file.writeText(buildJsonObject { put("host", p.host); put("port", p.port); put("secret", p.secret); put("lastAt", u.lastAt) }.toString())
        }
    }

    /** Appaire ce téléphone à l'ordinateur et fait une première synchro ; renvoie un message d'erreur, ou null. */
    suspend fun pair(text: String): String? {
        val p = PcPairing.parse(text) ?: return "Code illisible. Recopie l'adresse et le code affichés sur l'ordinateur."
        _ui.update { it.copy(pairing = p, lastAt = 0, message = null) }
        persist()
        val error = run(manual = true)
        if (error != null) { _ui.update { it.copy(pairing = null, message = null) }; persist() }
        return error
    }

    fun unpair() {
        _ui.update { PcSyncUi() }
        persist()
    }

    fun syncNow() { scope.launch { run(manual = true) } }

    /** Au retour dans l'app : synchronise sans bruit si c'est le moment. */
    fun syncIfDue() {
        if (_ui.value.pairing == null || System.currentTimeMillis() - lastAttempt < AUTO_EVERY_MS) return
        scope.launch { run(manual = false) }
    }

    private suspend fun run(manual: Boolean): String? {
        if (!lock.tryLock()) return null
        try {
            val p = _ui.value.pairing ?: return null
            lastAttempt = System.currentTimeMillis()
            _ui.update { it.copy(busy = true) }
            return try {
                val (sent, got) = withTimeout(TOTAL_TIMEOUT_MS) { exchange(p) }
                _ui.update { it.copy(lastAt = System.currentTimeMillis(), message = result(sent, got)) }
                persist()
                null
            } catch (t: Throwable) {
                val msg = (t as? SyncException)?.message ?: "L'ordinateur est injoignable. Est-il allumé, avec Unison ouvert, sur le même Wi-Fi ?"
                if (manual) _ui.update { it.copy(message = msg) }
                msg
            } finally {
                _ui.update { it.copy(busy = false) }
            }
        } finally {
            lock.unlock()
        }
    }

    private fun result(sent: Int, got: Int) = when {
        sent == 0 && got == 0 -> "À jour"
        else -> listOfNotNull("$got reçue${if (got > 1) "s" else ""}".takeIf { got > 0 }, "$sent envoyée${if (sent > 1) "s" else ""}".takeIf { sent > 0 })
            .joinToString(" · ").replaceFirstChar { it.uppercase() }
    }

    /** Une conversation complète avec l'ordinateur : renvoie (écoutes envoyées, écoutes reçues). */
    private suspend fun exchange(p: PcPairing): Pair<Int, Int> = withContext(Dispatchers.IO) {
        val inbox = Channel<String>(Channel.UNLIMITED)
        val opened = CompletableDeferred<Unit>()
        val socket = object : WebSocketClient(URI("ws://${p.host}:${p.port}/"), Draft_6455(), emptyMap(), CONNECT_TIMEOUT_MS) {
            override fun onOpen(handshake: ServerHandshake) { opened.complete(Unit) }
            override fun onMessage(message: String) { inbox.trySend(message) }
            override fun onClose(code: Int, reason: String?, remote: Boolean) { opened.completeExceptionally(SyncException("Connexion fermée")); inbox.close() }
            override fun onError(ex: Exception) { opened.completeExceptionally(ex); inbox.close() }
        }
        try {
            socket.connect()
            opened.await()
            suspend fun next(): JsonObject {
                val text = inbox.receiveCatching().getOrNull() ?: throw SyncException("L'ordinateur a fermé la connexion. Le code est peut-être incorrect.")
                return runCatching { Json.parseToJsonElement(text).jsonObject }.getOrElse { throw SyncException("Réponse illisible de l'ordinateur") }
            }
            fun send(o: JsonObject) = socket.send(o.toString())

            // Poignée de main : chacun prouve qu'il connaît le code, sans jamais l'envoyer.
            val nc = randomHex()
            send(buildJsonObject { put("t", "hello"); put("v", 1); put("dev", deviceId); put("name", deviceName().take(24)); put("nc", nc) })
            val challenge = next()
            if (challenge["t"]?.jsonPrimitive?.contentOrNull != "challenge") throw SyncException("L'ordinateur n'a pas compris la demande")
            val ns = challenge["ns"]?.jsonPrimitive?.contentOrNull.orEmpty()
            if (!sameProof(challenge["proof"]?.jsonPrimitive?.contentOrNull.orEmpty(), hmac(p.secret, "S$nc$ns"))) {
                throw SyncException("Le code ne correspond pas à cet ordinateur")
            }
            send(buildJsonObject { put("t", "auth"); put("proof", hmac(p.secret, "C$ns$nc")) })
            if (next()["t"]?.jsonPrimitive?.contentOrNull != "ok") throw SyncException("Code refusé par l'ordinateur")

            // Échange : on dit ce qu'on a, l'autre envoie ce qui nous manque, et inversement.
            send(buildJsonObject { put("t", "have"); put("have", buildJsonObject { log.have().forEach { (d, m) -> put(d, m) } }) })
            var sent = 0
            var got = 0
            var sentEnd = false
            var peerEnd = false
            while (!(sentEnd && peerEnd)) {
                val msg = next()
                when (msg["t"]?.jsonPrimitive?.contentOrNull) {
                    "have" -> {
                        val theirs = msg["have"]?.jsonObject.orEmpty().mapNotNull { (d, v) -> v.jsonPrimitive.contentOrNull?.toLongOrNull()?.let { d to it } }.toMap()
                        for ((device, max) in log.have()) {
                            var from = theirs[device] ?: 0L
                            while (from < max && sent < MAX_EVENTS) {
                                val rows = log.after(device, from, CHUNK)
                                if (rows.isEmpty()) break
                                send(buildJsonObject { put("t", "events"); put("list", buildJsonArray { rows.forEach { add(it.toJson()) } }) })
                                sent += rows.size
                                from = rows.last().seq
                            }
                        }
                        send(buildJsonObject { put("t", "end") })
                        sentEnd = true
                    }
                    "events" -> {
                        if (got >= MAX_EVENTS) throw SyncException("Trop d'écoutes d'un coup")
                        val rows = msg["list"]?.jsonArray.orEmpty().take(CHUNK).mapNotNull { it.asEvent() }
                        for (row in log.apply(rows)) {
                            library.mergePlay(Track(row.trackId, row.title, row.artist, row.album, row.cover, row.durationMs), row.playedAt)
                            got++
                        }
                    }
                    "end" -> peerEnd = true
                }
            }
            sent to got
        } finally {
            inbox.close()
            runCatching { socket.close(1000) }
        }
    }

    private fun PlayEventRow.toJson() = buildJsonObject {
        put("d", device); put("s", seq); put("i", trackId); put("ti", title); put("a", artist)
        put("al", album); put("c", cover); put("du", durationMs); put("at", playedAt)
    }

    /** Une écoute reçue vient de l'extérieur : tout est borné avant d'entrer dans la base. */
    private fun kotlinx.serialization.json.JsonElement.asEvent(): PlayEventRow? = runCatching {
        val o = jsonObject
        fun str(k: String, max: Int) = o[k]?.jsonPrimitive?.contentOrNull.orEmpty().take(max)
        val device = str("d", 64)
        val seq = o["s"]!!.jsonPrimitive.long
        val at = o["at"]!!.jsonPrimitive.long
        val id = str("i", 128)
        if (!device.matches(DEVICE) || seq <= 0 || at <= 0 || id.isBlank()) null
        else PlayEventRow(
            trackId = id, title = str("ti", 300), artist = str("a", 300), album = str("al", 300), cover = str("c", 600),
            durationMs = (o["du"]?.jsonPrimitive?.long ?: 0).coerceIn(0, 86_400_000), playedAt = at, device = device, seq = seq,
        )
    }.getOrNull()

    internal companion object {
        const val CONNECT_TIMEOUT_MS = 6_000
        const val TOTAL_TIMEOUT_MS = 90_000L
        const val AUTO_EVERY_MS = 5 * 60_000L
        const val CHUNK = 300
        const val MAX_EVENTS = 200_000
        val DEVICE = Regex("[A-Za-z0-9_-]{1,64}")

        fun randomHex(): String = ByteArray(16).also { SecureRandom().nextBytes(it) }.joinToString("") { "%02x".format(it) }

        internal fun hmac(secret: String, message: String): String {
            val mac = Mac.getInstance("HmacSHA256")
            mac.init(SecretKeySpec(secret.toByteArray(Charsets.UTF_8), "HmacSHA256"))
            return mac.doFinal(message.toByteArray(Charsets.UTF_8)).joinToString("") { "%02x".format(it) }
        }

        fun sameProof(a: String, b: String) = MessageDigest.isEqual(a.toByteArray(), b.toByteArray())
    }
}
