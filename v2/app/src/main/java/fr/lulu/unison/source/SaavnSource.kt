package fr.lulu.unison.source

import fr.lulu.unison.model.Track
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.OkHttpClient
import java.util.Base64
import java.util.concurrent.ConcurrentHashMap
import javax.crypto.Cipher
import javax.crypto.spec.SecretKeySpec

/**
 * JioSaavn comme source : la recherche passe par le petit serveur Rhythmax (celui de saavn.odskyler.com,
 * API publique à https://rthmx.vercel.app/api). Chaque titre renvoyé porte une adresse de flux chiffrée
 * (« encrypted_media_url »), déchiffrée ici en DES-ECB/PKCS5 avec la clé publique utilisée par le lecteur
 * officiel : on obtient alors l'adresse directe du fichier AAC chez saavncdn.com. Le débit (96, 160 ou
 * 320 kbps) se choisit en changeant le suffixe du nom de fichier ; par défaut, la meilleure qualité, et
 * l'« économie de données » plafonne à 96 kbps.
 */
class SaavnSource(
    http: OkHttpClient,
    policy: SourcePolicy,
    userAgent: String,
    private val now: () -> Long = System::currentTimeMillis,
) : MusicSource {
    override val id = SourceIds.SAAVN
    override val displayName = "JioSaavn"

    private val base: HttpUrl = API_BASE.toHttpUrl()
    private val rule = policy.ruleFor(base.toString()) ?: error("Adresse de l'API JioSaavn refusée")
    private val client = AddonClient(http, rule, userAgent)

    /** Ligne de résultat : le jeton JioSaavn (identifiant stable, visible dans « perma_url »), le titre et son flux chiffré. */
    data class Row(val token: String, val track: Track, val encryptedMediaUrl: String)

    private class Entry<T>(val value: T, val until: Long)

    private val searches = ConcurrentHashMap<String, Entry<List<Row>>>()
    /** Flux chiffrés déjà vus, par jeton : évite un aller-retour supplémentaire quand on lit juste après la recherche. */
    private val knownRows = ConcurrentHashMap<String, Row>()
    private val streams = ConcurrentHashMap<String, Entry<StreamInfo?>>()

    override suspend fun health(): SourceHealth = try {
        rowsFor(PROBE_QUERY)
        SourceHealth.Ok
    } catch (e: AddonException.Rejected) {
        SourceHealth.Rejected(e.message ?: "Refusée")
    } catch (e: AddonException) {
        SourceHealth.Unreachable(e.message ?: "Injoignable")
    }

    override suspend fun search(query: String, limit: Int): List<Track> = rowsFor(query).take(limit).map { it.track }

    /** Lignes brutes de la recherche (avec jeton et flux chiffré), gardées en mémoire quelques minutes. */
    suspend fun rowsFor(query: String): List<Row> {
        val q = query.trim().take(MAX_QUERY)
        if (q.isEmpty()) return emptyList()
        searches[q]?.takeIf { it.until > now() }?.let { return it.value }
        val url = base.newBuilder().addPathSegment("songs").addQueryParameter("q", q).build()
        val rows = try {
            parseSearch(client.get(url, AddonClient.MAX_SEARCH_BYTES))
        } catch (e: AddonException.NotFound) {
            emptyList()
        }
        rows.forEach { knownRows[it.token] = it }
        trim(knownRows, MAX_KNOWN)
        searches[q] = Entry(rows, now() + SEARCH_TTL_MS)
        trim(searches, MAX_SEARCHES)
        return rows
    }

    override suspend fun stream(trackId: String, request: StreamRequest): StreamInfo? {
        if (!TOKEN.matches(trackId)) return null
        val kbps = targetKbps(request)
        val key = "$trackId|$kbps"
        streams[key]?.takeIf { it.until > now() }?.let { return it.value }
        val row = knownRows[trackId] ?: try {
            fetchByToken(trackId)
        } catch (e: AddonException.NotFound) {
            null
        } ?: run {
            streams[key] = Entry(null, now() + MISS_TTL_MS)
            return null
        }
        val decrypted = decrypt(row.encryptedMediaUrl)?.takeIf { it.startsWith("https://") }
        val info = decrypted?.let { url ->
            StreamInfo(
                url = adjustQuality(url, kbps),
                expiresAtMs = now() + STREAM_LIFETIME_MS,
                mimeType = "audio/mp4",
                codec = "aac",
                container = "mp4",
                sampleRateHz = 44_100,
                bitrateKbps = kbps,
                sourceId = SourceIds.SAAVN,
                cacheKey = "saavn:${row.token}:$kbps",
            )
        }
        streams[key] = Entry(info, now() + if (info != null) STREAM_TTL_MS else MISS_TTL_MS)
        trim(streams, MAX_STREAMS)
        return info
    }

    override fun invalidate(trackId: String) {
        streams.keys.removeIf { it.startsWith("$trackId|") }
    }

    // --- API Rhythmax ---

    private suspend fun fetchByToken(token: String): Row? {
        val url = base.newBuilder().addPathSegment("song").addQueryParameter("token", token).build()
        val text = client.get(url, AddonClient.MAX_SEARCH_BYTES)
        val o = runCatching { Store.parseToJsonElement(text) }.getOrNull() as? JsonObject ?: return null
        return rowOf(o)?.also { knownRows[it.token] = it }
    }

    private fun parseSearch(text: String): List<Row> {
        val o = runCatching { Store.parseToJsonElement(text) }.getOrNull() as? JsonObject ?: return emptyList()
        val results = o["results"] as? JsonArray ?: return emptyList()
        return results.asSequence().mapNotNull { it as? JsonObject }
            .mapNotNull { rowOf(it) }.distinctBy { it.token }.take(MAX_TRACKS).toList()
    }

    private fun rowOf(o: JsonObject): Row? {
        val token = (o.str("token") ?: o.str("perma_url")?.substringAfterLast('/'))?.takeIf { TOKEN.matches(it) } ?: return null
        val title = o.str("title")?.cleanText()?.takeIf { it.isNotBlank() } ?: return null
        val more = o["more_info"] as? JsonObject ?: return null
        val enc = more.str("encrypted_media_url")?.takeIf { it.isNotBlank() } ?: return null
        val durationS = more.str("duration")?.toLongOrNull()?.coerceAtLeast(0) ?: 0
        val album = more.str("album")?.cleanText().orEmpty()
        val cover = o.str("image")?.replace("150x150", "500x500")?.take(2_048).orEmpty()
        val explicit = (o["isExplicit"] as? JsonPrimitive)?.booleanOrNull == true
        val artist = artistsFrom(more["artists"]) ?: o.str("subtitle")?.substringBefore(" - ")?.cleanText().orEmpty()
        val track = Track(
            id = SourceTrackId.make(SourceIds.SAAVN, token),
            title = title,
            artist = artist,
            album = album,
            cover = cover,
            durationMs = durationS * 1000,
            explicit = explicit,
        )
        return Row(token, track, enc)
    }

    private fun artistsFrom(e: JsonElement?): String? {
        val obj = e as? JsonObject ?: return null
        val primary = obj["primary"] as? JsonArray ?: return null
        val names = primary.take(4).mapNotNull { (it as? JsonObject)?.str("name")?.cleanText()?.takeIf { it.isNotBlank() } }
        return names.joinToString(", ").takeIf { it.isNotBlank() }
    }

    // --- Déchiffrement ---

    /** DES-ECB/PKCS5 avec la clé que le site officiel utilise ; null si la réponse est illisible. */
    private fun decrypt(encrypted: String): String? = runCatching {
        val input = Base64.getDecoder().decode(encrypted.trim())
        val cipher = Cipher.getInstance("DES/ECB/PKCS5Padding")
        cipher.init(Cipher.DECRYPT_MODE, SecretKeySpec(KEY, "DES"))
        String(cipher.doFinal(input), Charsets.UTF_8).trim()
    }.getOrNull()

    private fun targetKbps(request: StreamRequest): Int = when (request) {
        StreamRequest.Best -> BEST_KBPS
        is StreamRequest.Capped -> QUALITIES.lastOrNull { it <= request.maxKbps } ?: QUALITIES.first()
    }

    /** JioSaavn sert ses fichiers avec un suffixe de débit : « …_96.mp4 » → « …_320.mp4 ». */
    private fun adjustQuality(url: String, kbps: Int): String = url.replace(SUFFIX, "_${kbps}.mp4")

    private fun <V> trim(map: ConcurrentHashMap<String, V>, max: Int) {
        if (map.size > max) map.keys.take(map.size - max).forEach { map.remove(it) }
    }

    private fun String.cleanText() = this.filterNot(Char::isISOControl).trim().take(300)

    private fun JsonObject.str(key: String): String? =
        (this[key] as? JsonPrimitive)?.takeIf { it !is JsonNull }?.content

    companion object {
        const val API_BASE = "https://rthmx.vercel.app/api"
        private const val MAX_QUERY = 200
        private const val MAX_TRACKS = 50
        private const val MAX_SEARCHES = 64
        private const val MAX_KNOWN = 500
        private const val MAX_STREAMS = 128
        private const val SEARCH_TTL_MS = 10 * 60_000L
        private const val STREAM_TTL_MS = 5 * 60_000L
        private const val MISS_TTL_MS = 2 * 60_000L
        private const val STREAM_LIFETIME_MS = 60 * 60_000L

        /** Débits servis sans compte connecté par saavncdn.com. */
        private val QUALITIES = listOf(12, 48, 96, 160, 320)
        private const val BEST_KBPS = 320

        /** Clé DES publique du lecteur officiel JioSaavn (utilisée par toute la communauté des clients tiers). */
        private val KEY = "38346591".toByteArray(Charsets.US_ASCII)

        private val SUFFIX = Regex("_(12|48|96|160|320)\\.mp4")
        private val TOKEN = Regex("^[A-Za-z0-9_-]{1,64}$")
        private const val PROBE_QUERY = "music"
        private val Store = Json { ignoreUnknownKeys = true; isLenient = true }
    }
}
