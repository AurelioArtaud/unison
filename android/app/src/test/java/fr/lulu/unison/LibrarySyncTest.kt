package fr.lulu.unison

import fr.lulu.unison.account.Account
import fr.lulu.unison.account.LibraryMerge
import fr.lulu.unison.account.LibraryMerge.Action
import fr.lulu.unison.account.LibrarySync
import fr.lulu.unison.account.LocalPlaylist
import fr.lulu.unison.account.SyncStore
import fr.lulu.unison.model.Track
import fr.lulu.unison.wrapped.PlayEventRow
import kotlinx.coroutines.runBlocking
import okhttp3.OkHttpClient
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assume.assumeTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder

class LibrarySyncTest {
    @get:Rule val tmp = TemporaryFolder()

    @Test fun firstSyncMergesBothSides() {
        val p = LibraryMerge.favorites(setOf("a"), emptySet(), mapOf("b" to true, "c" to false))
        assertEquals(listOf("a" to false), p.push)
        assertEquals(listOf("b"), p.add)
        assertEquals(setOf("a", "b"), p.base)
    }

    @Test fun aRemovalTravelsBothWays() {
        val p = LibraryMerge.favorites(setOf("b"), setOf("a", "b"), mapOf("a" to true, "b" to false))
        assertEquals(listOf("a" to true), p.push)
        assertEquals(listOf("b"), p.remove)
        assertTrue(p.base.isEmpty())
    }

    @Test fun playlistChangesFollowWhoeverChanged() {
        val base = mapOf("u" to LibraryMerge.Linked(1, "a", 1))
        fun plan(local: Map<Long, String>, remote: LibraryMerge.Remote) = LibraryMerge.playlists(local, base, listOf(remote)) { "new" }
        assertEquals(listOf(Action.Push("u", 1)), plan(mapOf(1L to "edited"), LibraryMerge.Remote("u", "a", false, 1)))
        assertEquals(listOf(Action.Replace("u", 1)), plan(mapOf(1L to "a"), LibraryMerge.Remote("u", "b", false, 2)))
        assertEquals(listOf(Action.DeleteLocal(1)), plan(mapOf(1L to "a"), LibraryMerge.Remote("u", "a", true, 2)))
        assertEquals(listOf(Action.PushDeleted("u")), plan(emptyMap(), LibraryMerge.Remote("u", "a", false, 1)))
    }

    private class MemoryStore(private val device: String) : SyncStore {
        val favs = mutableMapOf<String, Pair<Track, Long>>()
        val lists = mutableMapOf<Long, LocalPlaylist>()
        val plays = mutableListOf<PlayEventRow>()
        private var nextPid = 1L

        fun like(t: Track) { favs[t.id] = t to System.currentTimeMillis() }
        fun play(t: Track) {
            plays += PlayEventRow(
                trackId = t.id, title = t.title, artist = t.artist, album = t.album, cover = t.cover, durationMs = t.durationMs,
                playedAt = System.currentTimeMillis(), device = device, seq = plays.count { it.device == device } + 1L,
            )
        }

        override suspend fun favorites() = favs.values.toList()
        override suspend fun putFavorite(track: Track, addedAt: Long) { favs[track.id] = track to addedAt }
        override suspend fun removeFavorite(id: String) { favs.remove(id) }
        override suspend fun playlists() = lists.values.toList()
        override suspend fun writePlaylist(pid: Long?, name: String, createdAt: Long, tracks: List<Track>): Long {
            val id = pid ?: nextPid++
            lists[id] = LocalPlaylist(id, name, createdAt, tracks)
            return id
        }
        override suspend fun deletePlaylist(pid: Long) { lists.remove(pid) }
        override suspend fun playsHave() = plays.groupBy { it.device }.mapValues { e -> e.value.maxOf { it.seq } }
        override suspend fun playsAfter(device: String, after: Long, limit: Int) =
            plays.filter { it.device == device && it.seq > after }.sortedBy { it.seq }.take(limit)
        override suspend fun mergePlays(rows: List<PlayEventRow>): Int {
            val fresh = rows.filter { r -> plays.none { it.device == r.device && it.seq == r.seq } }
            plays += fresh
            return fresh.size
        }
    }

    private fun track(id: String) = Track(id, "Titre $id", "Artiste", "", "", 200_000)

    /**
     * Deux téléphones d'un même compte face à un vrai serveur PostgREST chargé avec la migration Supabase.
     * Sauté sans `SYNC_TEST_REST` (adresse du serveur) et `SYNC_TEST_TOKEN` (jeton d'un compte vide).
     */
    @Test fun twoDevicesEndUpWithTheSameLibrary() = runBlocking {
        val rest = System.getenv("SYNC_TEST_REST")
        val token = System.getenv("SYNC_TEST_TOKEN")
        assumeTrue(rest != null && token != null)

        fun device(name: String): Pair<MemoryStore, LibrarySync> {
            val session = tmp.newFile("$name-account.json")
            session.writeText("""{"userId":"00000000-0000-0000-0000-00000000000a","email":"a@b.fr","accessToken":"$token","refreshToken":"r","expiresAt":99999999999999}""")
            val store = MemoryStore(name)
            val account = Account(session, OkHttpClient(), "http://127.0.0.1:1", "k")
            return store to LibrarySync(tmp.newFile("$name-sync.json"), account, store, OkHttpClient(), name, rest!!, "k")
        }
        val (a, syncA) = device("first")
        val (b, syncB) = device("second")
        suspend fun LibrarySync.ok() = assertTrue(ui.value.error, run())

        a.like(track("a")); a.play(track("a"))
        a.writePlaylist(null, "Route", 1, listOf(track("a"), track("b")))
        b.like(track("c"))
        syncA.ok(); syncB.ok(); syncA.ok()
        assertEquals(setOf("a", "c"), a.favs.keys)
        assertEquals(setOf("a", "c"), b.favs.keys)
        assertEquals(listOf("a", "b"), b.lists.values.single().tracks.map { it.id })
        assertEquals(1, b.plays.size)

        syncB.ok(); syncA.ok()
        assertEquals(1, b.plays.size)
        assertEquals(1, a.lists.size)

        b.removeFavorite("a")
        b.writePlaylist(b.lists.keys.single(), "Voyage", 1, listOf(track("b"), track("a")))
        syncB.ok(); syncA.ok()
        assertEquals(setOf("c"), a.favs.keys)
        assertEquals("Voyage", a.lists.values.single().name)
        assertEquals(listOf("b", "a"), a.lists.values.single().tracks.map { it.id })

        a.like(track("a"))
        a.deletePlaylist(a.lists.keys.single())
        syncA.ok(); syncB.ok()
        assertEquals(setOf("a", "c"), b.favs.keys)
        assertTrue(b.lists.isEmpty())
    }
}
