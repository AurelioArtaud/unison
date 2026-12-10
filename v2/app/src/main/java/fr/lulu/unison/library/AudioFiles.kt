package fr.lulu.unison.library

import android.Manifest
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import java.io.InputStream

/** La musique du téléphone, telle qu'Android l'a indexée (MediaStore). */
class MediaStoreAudio(private val context: Context) : AudioStore {
    override fun allowed() =
        ContextCompat.checkSelfPermission(context, Manifest.permission.READ_MEDIA_AUDIO) == PackageManager.PERMISSION_GRANTED

    override fun list(): List<AudioFile> {
        val collection = MediaStore.Audio.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)
        val columns = arrayOf(
            MediaStore.Audio.Media._ID, MediaStore.Audio.Media.RELATIVE_PATH, MediaStore.Audio.Media.DISPLAY_NAME,
            MediaStore.Audio.Media.SIZE, MediaStore.Audio.Media.DATE_MODIFIED, MediaStore.Audio.Media.TITLE,
            MediaStore.Audio.Media.ARTIST, MediaStore.Audio.Media.ALBUM, MediaStore.Audio.Media.DURATION,
        )
        val out = mutableListOf<AudioFile>()
        context.contentResolver.query(collection, columns, "${MediaStore.Audio.Media.IS_MUSIC} != 0", null, null)?.use { c ->
            while (c.moveToNext()) {
                val id = c.getLong(0)
                val folder = c.getString(1).orEmpty().let { if (it.isEmpty() || it.endsWith("/")) it else "$it/" }
                out += AudioFile(
                    mediaId = id,
                    uri = ContentUris.withAppendedId(collection, id).toString(),
                    folder = folder,
                    name = c.getString(2).orEmpty(),
                    size = c.getLong(3),
                    modified = c.getLong(4),
                    title = c.getString(5),
                    artist = c.getString(6)?.takeIf { it != MediaStore.UNKNOWN_STRING },
                    // Sans étiquette, Android donne le nom du dossier comme album.
                    album = c.getString(7)?.takeIf { it != MediaStore.UNKNOWN_STRING && it != folder.trimEnd('/').substringAfterLast('/') },
                    durationMs = c.getLong(8),
                )
            }
        }
        return out
    }

    override fun open(uri: String): InputStream? = context.contentResolver.openInputStream(Uri.parse(uri))

    override fun picture(uri: String): ByteArray? = MediaMetadataRetriever().use { r ->
        r.setDataSource(context, Uri.parse(uri))
        r.embeddedPicture
    }
}
