package fr.lulu.unison.library

import fr.lulu.unison.model.Track
import fr.lulu.unison.source.TrackMatcher
import kotlinx.coroutines.CancellationException
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.builtins.serializer
import kotlinx.serialization.json.Json
import java.io.File
import java.io.InputStream
import java.security.MessageDigest

/** Identifiant d'un titre des fichiers du téléphone : `local:<empreinte du contenu>`. */
object LocalTrackId {
    private const val PREFIX = "local:"
    fun of(hash: String) = "$PREFIX$hash"
    fun isLocal(id: String) = id.startsWith(PREFIX)
}

/** Un fichier audio tel qu'Android le connaît (bibliothèque musicale du téléphone). */
data class AudioFile(
    /** Identifiant dans la bibliothèque d'Android : il change si le fichier est réindexé. */
    val mediaId: Long,
    /** Adresse `content://` du fichier. */
    val uri: String,
    /** Dossier, depuis la racine du stockage, terminé par « / » (« Music/Rap/ »). */
    val folder: String,
    val name: String,
    val size: Long,
    val modified: Long,
    val title: String?,
    val artist: String?,
    val album: String?,
    val durationMs: Long,
)

/** Accès aux fichiers audio du téléphone. */
interface AudioStore {
    /** Le droit de lire la musique du téléphone est accordé. */
    fun allowed(): Boolean
    fun list(): List<AudioFile>
    fun open(uri: String): InputStream?
    /** Pochette intégrée au fichier (JPEG ou PNG), ou null. */
    fun picture(uri: String): ByteArray?
}

/** Un dossier qui contient de la musique, sous-dossiers compris. */
data class AudioFolder(val path: String, val count: Int) {
    val name: String get() = path.trimEnd('/').substringAfterLast('/')
}

/**
 * La musique de l'utilisateur : les fichiers audio des dossiers qu'il a choisis, lus sur place (rien n'est copié).
 * L'identifiant d'un titre vient du contenu du fichier : il reste le même si le fichier est déplacé, réindexé, ou
 * retrouvé sur un autre téléphone, et les favoris et playlists le retrouvent. Ce qui manque aux étiquettes
 * (pochette, artiste, album) peut être complété d'après YouTube Music, sans jamais remplacer ce que dit le fichier.
 */
class LocalMusic(
    private val dir: File,
    private val store: AudioStore,
    private val now: () -> Long = System::currentTimeMillis,
) {
    @Serializable
    private data class Entry(
        val track: Track,
        val uri: String,
        val folder: String,
        val mediaId: Long,
        val size: Long,
        val modified: Long,
        /** Ce que disent le fichier et son nom, avant tout complément. */
        val tagged: Track,
        /** Dernière recherche en ligne de ce qui manque (0 : jamais). */
        val enrichedAt: Long = 0,
    )

    private val index = File(dir, "index.json")
    private val covers = File(dir, "covers")
    private val json = Json { ignoreUnknownKeys = true }
    private val writing = Mutex()

    @Volatile
    private var entries: Map<String, Entry> = load()

    private val hiddenFile = File(dir, "hidden.json")

    /** Titres que l'utilisateur a retirés de la liste. Le fichier, lui, reste sur le téléphone. */
    @Volatile
    private var hidden: Set<String> = loadHidden()

    private val _tracks = MutableStateFlow(visible())
    /** Les titres des dossiers choisis, les plus récents d'abord, sans ceux qui ont été retirés. */
    val tracks: StateFlow<List<Track>> = _tracks.asStateFlow()

    private val _hiddenCount = MutableStateFlow(entries.keys.count { it in hidden })
    /** Combien de titres des dossiers choisis sont retirés de la liste. */
    val hiddenCount: StateFlow<Int> = _hiddenCount.asStateFlow()

    private val _scanning = MutableStateFlow(false)
    val scanning: StateFlow<Boolean> = _scanning.asStateFlow()

    /** Adresse du fichier du titre [id], ou null s'il n'est pas sur ce téléphone. */
    fun uri(id: String): String? = entries[id]?.uri

    fun allowed() = store.allowed()

    /**
     * Retire des titres de la liste, sans toucher aux fichiers. Le choix est retenu d'une lecture des dossiers à
     * l'autre (l'identifiant vient du contenu : un fichier déplacé reste retiré). Les playlists et favoris qui
     * contiennent déjà ces titres continuent de les lire.
     */
    @Synchronized
    fun hide(ids: Collection<String>) = saveHidden(hidden + ids.filter(LocalTrackId::isLocal))

    /** Remet dans la liste tous les titres retirés. */
    @Synchronized
    fun restoreHidden() = saveHidden(emptySet())

    /** Les dossiers du téléphone qui contiennent de la musique, chacun avec ce que contiennent ses sous-dossiers. */
    suspend fun folders(): List<AudioFolder> = withContext(Dispatchers.IO) {
        if (!store.allowed()) return@withContext emptyList()
        val counts = HashMap<String, Int>()
        store.list().forEach { f -> ancestors(f.folder).forEach { counts[it] = (counts[it] ?: 0) + 1 } }
        counts.map { (path, n) -> AudioFolder(path, n) }.sortedBy { it.path.lowercase() }
    }

    /**
     * Relit les dossiers choisis par les règles [chosen] (voir [isChosen]) : ajoute les nouveaux fichiers, oublie ceux qui ont disparu. Un fichier déjà vu
     * (même identifiant Android, taille et date) n'est pas relu.
     */
    suspend fun scan(chosen: Set<String>) = withContext(Dispatchers.IO) {
        if (!store.allowed()) return@withContext
        writing.withLock {
            _scanning.value = true
            try {
                val known = entries.values.associateBy { it.mediaId }
                val byHash = entries
                val next = LinkedHashMap<String, Entry>()
                val files = store.list().filter { f -> isChosen(chosen, f.folder) }.sortedByDescending { it.modified }
                for (f in files) {
                    val same = known[f.mediaId]?.takeIf { it.size == f.size && it.modified == f.modified && it.uri == f.uri }
                    val entry = same ?: read(f, byHash) ?: continue
                    if (entry.track.id !in next) next[entry.track.id] = entry
                }
                // Pochettes des titres disparus.
                (entries.keys - next.keys).forEach { File(covers, "${hashOf(it)}.cover").delete() }
                if (next != entries) save(next)
            } finally {
                _scanning.value = false
            }
        }
    }

    /** Un fichier pas encore vu : son empreinte, sa pochette et ses étiquettes. Null s'il ne se lit pas. */
    private fun read(f: AudioFile, previous: Map<String, Entry>): Entry? = try {
        val hash = fingerprint(f) ?: return null
        val id = LocalTrackId.of(hash)
        val tagged = tagged(f, id, hash)
        // Même contenu déjà connu (fichier déplacé, réindexé) : on garde ce qui avait été complété.
        val before = previous[id]
        if (before != null && before.tagged == tagged) before.copy(uri = f.uri, folder = f.folder, mediaId = f.mediaId, size = f.size, modified = f.modified)
        else Entry(tagged, f.uri, f.folder, f.mediaId, f.size, f.modified, tagged)
    } catch (e: CancellationException) {
        throw e
    } catch (e: Exception) {
        null
    }

    /** Empreinte du début du fichier et de sa taille : assez pour reconnaître un fichier sans tout lire. */
    private fun fingerprint(f: AudioFile): String? {
        val digest = MessageDigest.getInstance("SHA-256")
        digest.update(f.size.toString().toByteArray())
        val input = store.open(f.uri) ?: return null
        input.use { source ->
            val buffer = ByteArray(64 * 1024)
            var left = FINGERPRINT_BYTES
            while (left > 0) {
                val n = source.read(buffer, 0, minOf(buffer.size, left))
                if (n < 0) break
                digest.update(buffer, 0, n)
                left -= n
            }
        }
        return digest.digest().take(16).joinToString("") { "%02x".format(it) }
    }

    private fun tagged(f: AudioFile, id: String, hash: String): Track {
        val (guessedArtist, guessedTitle) = fromFileName(f.name)
        // Sans étiquette, Android donne le nom du fichier comme titre.
        val title = f.title?.trim()?.takeIf { it.isNotEmpty() && it != f.name.substringBeforeLast('.').trim() }
        val cover = runCatching { store.picture(f.uri) }.getOrNull()?.let { bytes ->
            covers.mkdirs()
            File(covers, "$hash.cover").also { it.writeBytes(bytes) }
        }
        return Track(
            id = id,
            title = title ?: guessedTitle,
            // Sans étiquette de titre, le nom « Artiste - Titre » renseigne aussi l'artiste.
            artist = f.artist?.trim()?.takeIf { it.isNotEmpty() } ?: if (title == null) guessedArtist else "",
            album = f.album?.trim().orEmpty(),
            cover = cover?.toURI()?.toString().orEmpty(),
            durationMs = f.durationMs.coerceAtLeast(0),
        )
    }

    /**
     * Complète ce qui manque aux titres (pochette, artiste, album) d'après le même enregistrement trouvé par [search].
     * Seuls les champs vides sont remplis, et seulement quand titre, artiste et durée correspondent. Un titre sans
     * correspondance n'est recherché à nouveau qu'au bout d'un mois. Rend les titres complétés.
     */
    suspend fun enrich(search: suspend (String) -> List<Track>): List<Track> {
        val todo = entries.values.filter { e ->
            e.track.missing() && (e.enrichedAt == 0L || now() - e.enrichedAt > RETRY_MS)
        }
        val done = mutableListOf<Track>()
        for (e in todo) {
            val t = e.track
            val found = try {
                val results = search("${t.title} ${t.artist}".trim())
                TrackMatcher.best(TrackMatcher.Candidate(t.title, t.artist, t.durationMs), results) {
                    TrackMatcher.Candidate(it.title, it.artist, it.durationMs)
                }
            } catch (err: CancellationException) {
                throw err
            } catch (err: Exception) {
                // Réseau en panne : on réessaiera à la prochaine occasion.
                continue
            }
            val filled = if (found == null) t else t.copy(
                artist = t.artist.ifBlank { found.artist },
                album = t.album.ifBlank { found.album },
                cover = t.cover.ifBlank { found.cover },
            )
            writing.withLock {
                val current = entries[t.id] ?: return@withLock
                if (current.tagged != e.tagged) return@withLock
                save(entries + (t.id to current.copy(track = filled, enrichedAt = now())))
            }
            if (filled != t) done += filled
        }
        return done
    }

    private fun Track.missing() = cover.isBlank() || artist.isBlank() || album.isBlank()

    private fun load(): Map<String, Entry> = runCatching {
        json.decodeFromString(ListSerializer(Entry.serializer()), index.readText()).associateBy { it.track.id }
    }.getOrDefault(emptyMap())

    private fun save(next: Map<String, Entry>) {
        dir.mkdirs()
        val tmp = File(dir, "index.json.tmp")
        tmp.writeText(json.encodeToString(ListSerializer(Entry.serializer()), next.values.toList()))
        check(tmp.renameTo(index)) { "index non enregistré" }
        entries = next
        publish()
    }

    private fun loadHidden(): Set<String> = runCatching {
        json.decodeFromString(ListSerializer(String.serializer()), hiddenFile.readText()).toSet()
    }.getOrDefault(emptySet())

    private fun saveHidden(next: Set<String>) {
        dir.mkdirs()
        val tmp = File(dir, "hidden.json.tmp")
        tmp.writeText(json.encodeToString(ListSerializer(String.serializer()), next.toList()))
        check(tmp.renameTo(hiddenFile)) { "liste des titres retirés non enregistrée" }
        hidden = next
        publish()
    }

    private fun visible(): List<Track> = entries.values.map { it.track }.filterNot { it.id in hidden }

    @Synchronized
    private fun publish() {
        _tracks.value = visible()
        _hiddenCount.value = entries.keys.count { it in hidden }
    }

    companion object {
        /** Octets lus au début de chaque nouveau fichier pour l'identifier. */
        const val FINGERPRINT_BYTES = 256 * 1024
        private const val RETRY_MS = 30L * 24 * 3600 * 1000

        private fun hashOf(id: String) = id.substringAfter(':')

        /** « Music/Rap/Jul/ » → « Music/ », « Music/Rap/ », « Music/Rap/Jul/ ». */
        fun ancestors(folder: String): List<String> {
            val parts = folder.split('/').filter { it.isNotEmpty() }
            return parts.indices.map { i -> parts.take(i + 1).joinToString("/") + "/" }
        }

        /** Dossier parent (« Music/Rap/ » → « Music/ », « Music/ » → « »). */
        fun parentOf(folder: String): String = folder.trimEnd('/').substringBeforeLast('/', "").let { if (it.isEmpty()) "" else "$it/" }

        /*
         * Choix des dossiers : des règles « Music/ » (le dossier et ses sous-dossiers) et « -Music/Rap/ » (sauf
         * celui-ci). Pour un dossier, c'est la règle la plus profonde qui s'applique.
         */
        private const val EXCLUDE = "-"

        /** Le dossier [path] fait partie de la sélection [rules]. */
        fun isChosen(rules: Set<String>, path: String): Boolean =
            rules.filter { path.startsWith(it.removePrefix(EXCLUDE)) }.maxByOrNull { it.removePrefix(EXCLUDE).length }
                ?.let { !it.startsWith(EXCLUDE) } ?: false

        /** Des sous-dossiers de [path] ont un autre choix que lui. */
        fun isPartial(rules: Set<String>, path: String): Boolean =
            rules.any { val p = it.removePrefix(EXCLUDE); p != path && p.startsWith(path) }

        /** Coche ou décoche [path] et tous ses sous-dossiers. */
        fun toggle(rules: Set<String>, path: String): Set<String> {
            val on = isChosen(rules, path)
            // Les règles de ses sous-dossiers et la sienne disparaissent : le dossier entier prend le nouvel état.
            val rest = rules.filterNot { it.removePrefix(EXCLUDE).startsWith(path) }.toSet()
            return simplify(if (isChosen(rest, path) == !on) rest else rest + (if (on) EXCLUDE + path else path))
        }

        /** Les dossiers inclus (pour un résumé). */
        fun included(rules: Set<String>): List<String> = rules.filterNot { it.startsWith(EXCLUDE) }.sorted()

        /** Retire les règles qui ne changent rien (un dossier déjà compris dans un parent coché, etc.). */
        fun simplify(rules: Set<String>): Set<String> {
            val out = rules.toMutableSet()
            for (r in rules.sortedByDescending { it.removePrefix(EXCLUDE).length }) {
                val path = r.removePrefix(EXCLUDE)
                if (isChosen(out - r, path) == !r.startsWith(EXCLUDE)) out -= r
            }
            return out
        }

        /** « 03 - Artiste - Titre.mp3 » → (« Artiste », « Titre ») ; sans séparateur, tout est le titre. */
        fun fromFileName(name: String): Pair<String, String> {
            val base = name.substringBeforeLast('.').replace('_', ' ').trim()
                .replace(Regex("^\\d{1,3}\\s*[-.]\\s+"), "")
            val artist = base.substringBefore(" - ", "").trim()
            val title = if (artist.isEmpty()) base else base.substringAfter(" - ").trim()
            return artist to title.ifEmpty { "Sans titre" }
        }
    }
}
