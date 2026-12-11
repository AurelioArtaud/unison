package fr.lulu.unison.account

import fr.lulu.unison.library.Library
import fr.lulu.unison.model.Track
import fr.lulu.unison.wrapped.PlayEventRow
import fr.lulu.unison.wrapped.WrappedLog

data class LocalPlaylist(val pid: Long, val name: String, val createdAt: Long, val tracks: List<Track>)

/** Ce que la synchro lit et écrit sur le téléphone (une version en mémoire sert aux tests). */
interface SyncStore {
    /** Les favoris avec leur date d'ajout. */
    suspend fun favorites(): List<Pair<Track, Long>>
    suspend fun putFavorite(track: Track, addedAt: Long)
    suspend fun removeFavorite(id: String)

    suspend fun playlists(): List<LocalPlaylist>
    /** Remplace la playlist [pid], ou la crée s'il est null ; renvoie son identifiant. */
    suspend fun writePlaylist(pid: Long?, name: String, createdAt: Long, tracks: List<Track>): Long
    suspend fun deletePlaylist(pid: Long)

    /** Pour chaque appareil, le dernier rang d'écoute qu'on possède. */
    suspend fun playsHave(): Map<String, Long>
    suspend fun playsAfter(device: String, after: Long, limit: Int): List<PlayEventRow>
    /** Range des écoutes reçues ; renvoie le nombre de nouvelles. */
    suspend fun mergePlays(rows: List<PlayEventRow>): Int
}

class DeviceSyncStore(private val library: Library, private val log: WrappedLog) : SyncStore {
    override suspend fun favorites() = library.favoriteRows().map { it.track.toTrack() to it.addedAt }
    override suspend fun putFavorite(track: Track, addedAt: Long) = library.putFavorite(track, addedAt)
    override suspend fun removeFavorite(id: String) = library.removeFavorite(id)
    override suspend fun playlists() = library.playlistsWithTracks()
    override suspend fun writePlaylist(pid: Long?, name: String, createdAt: Long, tracks: List<Track>) =
        library.writePlaylist(pid, name, createdAt, tracks)
    override suspend fun deletePlaylist(pid: Long) = library.deletePlaylist(pid)
    override suspend fun playsHave() = log.have()
    override suspend fun playsAfter(device: String, after: Long, limit: Int) = log.after(device, after, limit)

    override suspend fun mergePlays(rows: List<PlayEventRow>): Int {
        val fresh = log.apply(rows)
        fresh.forEach { library.mergePlay(Track(it.trackId, it.title, it.artist, it.album, it.cover, it.durationMs), it.playedAt) }
        return fresh.size
    }
}
