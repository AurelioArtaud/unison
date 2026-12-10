package fr.lulu.unison.library

import fr.lulu.unison.model.Track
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
import kotlinx.serialization.json.Json
import java.io.File
import java.io.InputStream
import java.security.MessageDigest

/** Identifiant d'un titre ajouté depuis les fichiers du téléphone : `local:<empreinte du contenu>`. */
object LocalTrackId {
    private const val PREFIX = "local:"
    fun of(hash: String) = "$PREFIX$hash"
    fun isLocal(id: String) = id.startsWith(PREFIX)
}

/** Ce qu'un fichier audio dit de lui-même. */
class AudioTags(
    val title: String? = null,
    val artist: String? = null,
    val album: String? = null,
    val durationMs: Long = 0,
    /** Pochette intégrée au fichier, telle quelle (JPEG ou PNG). */
    val picture: ByteArray? = null,
)

/**
 * La musique de l'utilisateur : des fichiers audio choisis sur le téléphone, copiés dans l'application pour
 * rester lisibles même si l'original est déplacé ou supprimé. Rien n'est envoyé nulle part, et rien de ce
 * dossier ne part dans les sauvegardes. L'identifiant vient du contenu : réajouter le même fichier ne crée pas
 * de doublon, et le remet à sa place dans les favoris et les playlists.
 */
class LocalMusic(
    private val dir: File,
    /** Lit les étiquettes d'un fichier ; null si ce n'est pas un fichier audio lisible. */
    private val readTags: (File) -> AudioTags?,
) {
    @Serializable
    private data class Entry(val track: Track, val file: String)

    sealed interface Added {
        data class Ok(val track: Track) : Added
        data object Already : Added
        /** Fichier illisible, qui n'est pas de l'audio, ou plus de place. */
        data object Failed : Added
    }

    private val index = File(dir, "index.json")
    private val json = Json { ignoreUnknownKeys = true }
    private val writing = Mutex()

    @Volatile
    private var entries: Map<String, Entry> = load()

    private val _tracks = MutableStateFlow(entries.values.map { it.track })
    /** Les titres ajoutés, les plus récents d'abord. */
    val tracks: StateFlow<List<Track>> = _tracks.asStateFlow()

    /** Le fichier audio du titre [id], ou null s'il n'est pas sur ce téléphone. */
    fun file(id: String): File? = entries[id]?.let { File(dir, it.file) }?.takeIf { it.isFile }

    /** Copie dans l'application le fichier que donne [open] ; [name] est son nom d'origine. */
    suspend fun add(name: String, open: () -> InputStream?): Added = withContext(Dispatchers.IO) {
        writing.withLock {
            dir.mkdirs()
            val tmp = File(dir, "import.tmp")
            try {
                val digest = MessageDigest.getInstance("SHA-256")
                val input = open() ?: return@withLock Added.Failed
                input.use { source ->
                    tmp.outputStream().use { out ->
                        val buffer = ByteArray(64 * 1024)
                        while (true) {
                            val n = source.read(buffer)
                            if (n < 0) break
                            digest.update(buffer, 0, n)
                            out.write(buffer, 0, n)
                        }
                    }
                }
                val hash = digest.digest().take(16).joinToString("") { "%02x".format(it) }
                val id = LocalTrackId.of(hash)
                if (file(id) != null) return@withLock Added.Already
                val tags = readTags(tmp) ?: return@withLock Added.Failed

                val extension = name.substringAfterLast('.', "").lowercase().takeIf { it.matches(Regex("[a-z0-9]{1,5}")) }
                val audio = File(dir, if (extension == null) hash else "$hash.$extension")
                if (!tmp.renameTo(audio)) return@withLock Added.Failed
                val cover = tags.picture?.let { bytes -> File(dir, "$hash.cover").also { it.writeBytes(bytes) } }

                val (guessedArtist, guessedTitle) = fromFileName(name)
                val title = tags.title?.trim()?.takeIf { it.isNotEmpty() }
                val track = Track(
                    id = id,
                    title = title ?: guessedTitle,
                    // Sans étiquette de titre, le nom « Artiste - Titre » renseigne aussi l'artiste.
                    artist = tags.artist?.trim()?.takeIf { it.isNotEmpty() } ?: if (title == null) guessedArtist else "",
                    album = tags.album?.trim().orEmpty(),
                    cover = cover?.toURI()?.toString().orEmpty(),
                    durationMs = tags.durationMs.coerceAtLeast(0),
                )
                save(linkedMapOf(id to Entry(track, audio.name)) + (entries - id))
                Added.Ok(track)
            } catch (e: CancellationException) {
                throw e
            } catch (e: Exception) {
                Added.Failed
            } finally {
                tmp.delete()
            }
        }
    }

    /** Retire le titre de l'application et efface sa copie ; le fichier d'origine n'est pas touché. */
    suspend fun remove(id: String) = withContext(Dispatchers.IO) {
        writing.withLock {
            val entry = entries[id] ?: return@withLock
            save(entries - id)
            File(dir, entry.file).delete()
            File(dir, "${entry.file.substringBefore('.')}.cover").delete()
        }
    }

    private fun load(): Map<String, Entry> = runCatching {
        json.decodeFromString(ListSerializer(Entry.serializer()), index.readText()).associateBy { it.track.id }
    }.getOrDefault(emptyMap())

    private fun save(next: Map<String, Entry>) {
        val tmp = File(dir, "index.json.tmp")
        tmp.writeText(json.encodeToString(ListSerializer(Entry.serializer()), next.values.toList()))
        check(tmp.renameTo(index)) { "index non enregistré" }
        entries = next
        _tracks.value = next.values.map { it.track }
    }

    companion object {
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
