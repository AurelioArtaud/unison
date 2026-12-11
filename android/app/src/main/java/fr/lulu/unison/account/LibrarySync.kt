package fr.lulu.unison.account

import fr.lulu.unison.model.Track
import fr.lulu.unison.wrapped.PlayEventRow
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonArray
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.longOrNull
import kotlinx.serialization.json.put
import okhttp3.HttpUrl.Companion.toHttpUrl
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.RequestBody.Companion.toRequestBody
import java.io.File
import java.io.IOException
import java.util.UUID

data class SyncUi(
    val busy: Boolean = false,
    /** Dernière synchro réussie, en millisecondes ; 0 si pas encore. */
    val lastAt: Long = 0,
    val error: String? = null,
)

/** Synchro de la bibliothèque avec le compte Unison : historique d'écoute, favoris et playlists. */
class LibrarySync(
    private val file: File,
    private val account: Account,
    private val store: SyncStore,
    private val http: OkHttpClient,
    private val deviceId: String,
    private val restUrl: String = "${Backend.URL}/rest/v1",
    private val key: String = Backend.KEY,
    private val now: () -> Long = System::currentTimeMillis,
) {
    /** Ce qu'on retient d'une synchro à l'autre, pour un compte donné. */
    @Serializable
    private data class State(
        val userId: String = "",
        val favorites: Set<String> = emptySet(),
        val playlists: Map<String, LibraryMerge.Linked> = emptyMap(),
        /** Pour chaque appareil, le dernier rang d'écoute envoyé. */
        val pushed: Map<String, Long> = emptyMap(),
        /**
         * Dates serveur des écoutes reçues. On repart de l'avant-dernière : une écoute enregistrée pendant la synchro
         * précédente n'est pas perdue, et les doublons sont ignorés.
         */
        val cursor: String = "",
        val previousCursor: String = "",
    )

    private val json = Json { ignoreUnknownKeys = true }
    private val lock = Mutex()
    private val _ui = MutableStateFlow(SyncUi())
    val ui: StateFlow<SyncUi> = _ui.asStateFlow()

    /** Une synchro complète ; sans effet si l'on n'est pas connecté. Renvoie vrai si elle a réussi. */
    suspend fun run(): Boolean = lock.withLock {
        val user = account.session.value?.userId ?: return@withLock false
        _ui.update { it.copy(busy = true) }
        try {
            withContext(Dispatchers.IO) { sync(user) }
            _ui.value = SyncUi(lastAt = now())
            true
        } catch (e: kotlinx.coroutines.CancellationException) {
            throw e
        } catch (e: Exception) {
            _ui.update { it.copy(error = if (e is IOException) "Serveur injoignable. Vérifie ta connexion." else e.message) }
            false
        } finally {
            _ui.update { it.copy(busy = false) }
        }
    }

    // --- Reprise de lecture ---

    /** La dernière reprise faite ici : (appareil à qui on a pris l'écoute, quand). */
    @Volatile private var takeover: Pair<String, Long>? = null

    /** On vient de reprendre ici l'écoute de l'appareil [from] : il sera prié de se mettre en pause. */
    fun takeOver(from: String) { takeover = from to now() }

    /** Un autre appareil a-t-il repris notre écoute depuis [after] ? Renvoie la date de cette reprise. */
    suspend fun takenOver(after: Long): Long? = withContext(Dispatchers.IO) {
        val token = account.accessToken() ?: return@withContext null
        runCatching {
            val r = get(token, "playback_state", listOf("select" to "device,track")).firstOrNull() ?: return@runCatching null
            val track = r["track"]!!.jsonObject
            track.long("takeoverAt").takeIf { r.string("device") != deviceId && track.string("takeoverFrom") == deviceId && it > after }
        }.getOrNull()
    }

    /** Dit au compte ce que joue cet appareil. Renvoie vrai si c'est enregistré. */
    suspend fun publishPlayback(playing: Resume.Playing, deviceName: String): Boolean = withContext(Dispatchers.IO) {
        val token = account.accessToken() ?: return@withContext false
        runCatching {
            val t = playing.track
            val short = t.copy(title = t.title.take(300), artist = t.artist.take(300), album = t.album.take(300), cover = t.cover.take(600))
            upsert(token, "playback_state", "user_id", "merge-duplicates", listOf(buildJsonObject {
                val track = takeover?.let { (from, at) ->
                JsonObject(short.toPlaylistJson() + mapOf("takeoverFrom" to JsonPrimitive(from), "takeoverAt" to JsonPrimitive(at)))
            } ?: short.toPlaylistJson()
                put("device", deviceId); put("device_name", deviceName.take(64)); put("track", track)
                put("position_ms", playing.positionMs.coerceAtLeast(0)); put("playing", playing.playing); put("changed_at", now())
            }))
        }.isSuccess
    }

    /** Ce qu'un autre appareil du compte écoute, ou écoutait il y a peu ; null hors ligne ou pas connecté. */
    suspend fun remotePlayback(): Resume.Offer? = withContext(Dispatchers.IO) {
        val token = account.accessToken() ?: return@withContext null
        runCatching {
            val r = get(token, "playback_state", listOf("select" to "*")).firstOrNull() ?: return@runCatching null
            val o = r["track"]!!.jsonObject
            val track = o.toTrack(o.string("id"), o.long("durationMs"))
            val remote = Resume.Remote(r.string("device"), r.string("device_name"), track, r.long("position_ms"), r.flag("playing"), r.long("changed_at"))
            Resume.offer(remote, deviceId, now())
        }.getOrNull()
    }

    private suspend fun sync(user: String) {
        val token = account.accessToken() ?: throw IOException("pas de jeton")
        var state = runCatching { json.decodeFromString<State>(file.readText()) }.getOrNull()?.takeIf { it.userId == user }
            ?: State(userId = user)
        // Chaque partie est enregistrée dès qu'elle a réussi.
        fun save(next: State) { state = next; file.writeText(json.encodeToString(State.serializer(), next)) }
        save(pushPlays(token, state))
        save(pullPlays(token, state))
        save(syncFavorites(token, state))
        syncPlaylists(token, state, ::save)
    }

    // --- Écoutes ---

    private suspend fun pushPlays(token: String, state: State): State {
        val pushed = state.pushed.toMutableMap()
        for ((device, max) in store.playsHave()) {
            var from = pushed[device] ?: 0
            while (from < max) {
                val rows = store.playsAfter(device, from, CHUNK)
                if (rows.isEmpty()) break
                val valid = rows.filter { it.trackId.length in 1..128 && it.playedAt > 0 && it.device.matches(DEVICE) }
                upsert(token, "play_events", "user_id,device,seq", "ignore-duplicates", valid.map { it.toJson() })
                from = rows.last().seq
                pushed[device] = from
            }
        }
        return state.copy(pushed = pushed)
    }

    private suspend fun pullPlays(token: String, state: State): State {
        var newest = state.cursor
        var offset = 0
        while (true) {
            val query = mutableListOf(
                "select" to "*", "device" to "neq.$deviceId", "order" to "synced_at,device,seq",
                "limit" to "$PAGE", "offset" to "$offset",
            )
            if (state.previousCursor.isNotEmpty()) query += "synced_at" to "gte.${state.previousCursor}"
            val rows = get(token, "play_events", query)
            store.mergePlays(rows.map {
                PlayEventRow(
                    trackId = it.string("track_id"), title = it.string("title"), artist = it.string("artist"),
                    album = it.string("album"), cover = it.string("cover"), durationMs = it.long("duration_ms"),
                    playedAt = it.long("played_at"), device = it.string("device"), seq = it.long("seq"),
                )
            })
            rows.lastOrNull()?.let { newest = it.string("synced_at") }
            if (rows.size < PAGE) break
            offset += PAGE
        }
        return state.copy(cursor = newest, previousCursor = state.cursor)
    }

    private fun PlayEventRow.toJson() = buildJsonObject {
        put("device", device); put("seq", seq); put("track_id", trackId); put("title", title.take(300))
        put("artist", artist.take(300)); put("album", album.take(300)); put("cover", cover.take(600))
        put("duration_ms", durationMs.coerceIn(0, MAX_DURATION)); put("played_at", playedAt)
    }

    // --- Favoris ---

    private suspend fun syncFavorites(token: String, state: State): State {
        val remote = getAll(token, "favorites", "track_id").associateBy { it.string("track_id") }
        val local = store.favorites().associateBy { it.first.id }
        val plan = LibraryMerge.favorites(local.keys, state.favorites, remote.mapValues { !it.value.flag("deleted") })
        val t = now()
        val rows = plan.push.mapNotNull { (id, deleted) ->
            val (track, addedAt) = local[id]
                ?: remote[id]?.let { it.toTrack(it.string("track_id"), it.long("duration_ms")) to it.long("added_at") }
                ?: return@mapNotNull null
            buildJsonObject {
                put("track_id", track.id); put("title", track.title.take(300)); put("artist", track.artist.take(300))
                put("album", track.album.take(300)); put("cover", track.cover.take(600))
                put("duration_ms", track.durationMs.coerceIn(0, MAX_DURATION)); put("explicit", track.explicit)
                put("added_at", addedAt); put("deleted", deleted); put("changed_at", t)
            }
        }
        upsert(token, "favorites", "user_id,track_id", "merge-duplicates", rows)
        for (id in plan.add) remote[id]?.let { store.putFavorite(it.toTrack(id, it.long("duration_ms")), it.long("added_at")) }
        plan.remove.forEach { store.removeFavorite(it) }
        return state.copy(favorites = plan.base)
    }

    // --- Playlists ---

    private suspend fun syncPlaylists(token: String, start: State, save: (State) -> Unit) {
        val rows = getAll(token, "playlists", "id")
        val byId = rows.associateBy { it.string("id") }
        val remote = rows.map {
            LibraryMerge.Remote(it.string("id"), signature(it.string("name"), it.tracks()), it.flag("deleted"), it.long("changed_at"))
        }
        val local = store.playlists().associateBy { it.pid }
        val actions = LibraryMerge.playlists(local.mapValues { signature(it.value.name, it.value.tracks) }, start.playlists, remote) {
            UUID.randomUUID().toString()
        }
        val links = start.playlists.toMutableMap()
        val t = now()

        suspend fun write(id: String, pid: Long?) {
            val r = byId.getValue(id)
            val name = r.string("name")
            val tracks = r.tracks()
            val written = store.writePlaylist(pid, name, r.long("created_at"), tracks)
            links[id] = LibraryMerge.Linked(written, signature(name, tracks), r.long("changed_at"))
        }

        for (action in actions) {
            when (action) {
                is LibraryMerge.Action.Push -> {
                    val p = local.getValue(action.pid)
                    upsert(token, "playlists", "user_id,id", "merge-duplicates", listOf(buildJsonObject {
                        put("id", action.id); put("name", p.name.take(300))
                        put("tracks", buildJsonArray { p.tracks.forEach { add(it.toPlaylistJson()) } })
                        put("created_at", p.createdAt); put("deleted", false); put("changed_at", t)
                    }))
                    links[action.id] = LibraryMerge.Linked(p.pid, signature(p.name, p.tracks), t)
                }
                is LibraryMerge.Action.PushDeleted -> {
                    val r = byId.getValue(action.id)
                    upsert(token, "playlists", "user_id,id", "merge-duplicates", listOf(buildJsonObject {
                        put("id", action.id); put("name", r.string("name")); put("tracks", JsonArray(emptyList()))
                        put("created_at", r.long("created_at")); put("deleted", true); put("changed_at", t)
                    }))
                    links.remove(action.id)
                }
                is LibraryMerge.Action.Replace -> write(action.id, action.pid)
                is LibraryMerge.Action.Create -> write(action.id, null)
                is LibraryMerge.Action.DeleteLocal -> {
                    store.deletePlaylist(action.pid)
                    links.values.removeAll { it.pid == action.pid }
                }
                is LibraryMerge.Action.Link -> {
                    val r = byId.getValue(action.id)
                    links[action.id] = LibraryMerge.Linked(action.pid, signature(r.string("name"), r.tracks()), r.long("changed_at"))
                }
            }
            save(start.copy(playlists = links.toMap()))
        }
        // Les liens vers des playlists supprimées des deux côtés ne servent plus.
        links.entries.removeAll { (id, l) -> l.pid !in local && byId[id]?.flag("deleted") == true }
        save(start.copy(playlists = links.toMap()))
    }

    /** Ce qui fait qu'une playlist a changé : son nom, ses titres et leur ordre. */
    private fun signature(name: String, tracks: List<Track>) = (listOf(name.take(300)) + tracks.map { it.id }).joinToString("\n")

    private fun Track.toPlaylistJson() = buildJsonObject {
        put("id", id); put("title", title); put("artist", artist); put("album", album); put("cover", cover)
        put("durationMs", durationMs); put("explicit", explicit)
    }

    /** Les titres d'une playlist du serveur ; une entrée illisible est ignorée. */
    private fun JsonObject.tracks(): List<Track> = runCatching { this["tracks"]!!.jsonArray }.getOrNull().orEmpty().mapNotNull {
        val o = it as? JsonObject ?: return@mapNotNull null
        val id = o.string("id").ifEmpty { return@mapNotNull null }
        o.toTrack(id, o.long("durationMs"))
    }

    private fun JsonObject.toTrack(id: String, durationMs: Long) =
        Track(id, string("title"), string("artist"), string("album"), string("cover"), durationMs, flag("explicit"))

    private fun JsonObject.string(name: String) = (this[name] as? JsonElement)?.let { runCatching { it.jsonPrimitive.contentOrNull }.getOrNull() }.orEmpty()
    private fun JsonObject.long(name: String) = runCatching { this[name]?.jsonPrimitive?.longOrNull }.getOrNull() ?: 0L
    private fun JsonObject.flag(name: String) = runCatching { this[name]?.jsonPrimitive?.booleanOrNull }.getOrNull() ?: false

    // --- Requêtes ---

    private fun request(token: String, table: String, query: List<Pair<String, String>>): Request.Builder {
        val url = "$restUrl/$table".toHttpUrl().newBuilder().apply { query.forEach { (k, v) -> addQueryParameter(k, v) } }.build()
        return Request.Builder().url(url).header("apikey", key).header("Authorization", "Bearer $token")
    }

    private fun execute(request: Request, table: String): String = http.newCall(request).execute().use { response ->
        if (!response.isSuccessful) throw IllegalStateException("Le serveur a refusé la synchro ($table, erreur ${response.code})")
        response.body?.string().orEmpty()
    }

    private fun get(token: String, table: String, query: List<Pair<String, String>>): List<JsonObject> =
        json.parseToJsonElement(execute(request(token, table, query).build(), table)).jsonArray.map { it.jsonObject }

    private fun getAll(token: String, table: String, order: String): List<JsonObject> {
        val all = mutableListOf<JsonObject>()
        while (true) {
            val page = get(token, table, listOf("select" to "*", "order" to order, "limit" to "$PAGE", "offset" to "${all.size}"))
            all += page
            if (page.size < PAGE) return all
        }
    }

    private fun upsert(token: String, table: String, conflict: String, resolution: String, rows: List<JsonObject>) {
        for (chunk in rows.chunked(CHUNK)) {
            val body = JsonArray(chunk).toString().toRequestBody("application/json".toMediaType())
            execute(
                request(token, table, listOf("on_conflict" to conflict)).header("Prefer", "resolution=$resolution,return=minimal").post(body).build(),
                table,
            )
        }
    }

    private companion object {
        const val PAGE = 1000
        const val CHUNK = 500
        const val MAX_DURATION = 86_400_000L
        val DEVICE = Regex("[A-Za-z0-9_-]{1,64}")
    }
}
