package fr.lulu.unison.library

import android.content.Context
import android.media.MediaMetadataRetriever
import android.net.Uri
import android.provider.OpenableColumns
import java.io.File

/** Étiquettes d'un fichier audio lues par Android ; null si ce n'est pas de l'audio (ou une vidéo). */
fun readAudioTags(file: File): AudioTags? = runCatching {
    MediaMetadataRetriever().use { r ->
        r.setDataSource(file.absolutePath)
        fun text(key: Int) = r.extractMetadata(key)
        if (text(MediaMetadataRetriever.METADATA_KEY_HAS_AUDIO) == null) return@use null
        if (text(MediaMetadataRetriever.METADATA_KEY_HAS_VIDEO) != null) return@use null
        AudioTags(
            title = text(MediaMetadataRetriever.METADATA_KEY_TITLE),
            artist = text(MediaMetadataRetriever.METADATA_KEY_ARTIST) ?: text(MediaMetadataRetriever.METADATA_KEY_ALBUMARTIST),
            album = text(MediaMetadataRetriever.METADATA_KEY_ALBUM),
            durationMs = text(MediaMetadataRetriever.METADATA_KEY_DURATION)?.toLongOrNull() ?: 0,
            picture = r.embeddedPicture,
        )
    }
}.getOrNull()

/** Nom du fichier choisi dans le sélecteur d'Android. */
fun displayName(context: Context, uri: Uri): String = runCatching {
    context.contentResolver.query(uri, arrayOf(OpenableColumns.DISPLAY_NAME), null, null, null)?.use {
        if (it.moveToFirst()) it.getString(0) else null
    }
}.getOrNull() ?: uri.lastPathSegment.orEmpty()
