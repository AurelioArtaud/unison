package fr.lulu.unison

import fr.lulu.unison.library.AudioFile
import fr.lulu.unison.library.AudioStore
import fr.lulu.unison.library.LocalMusic
import fr.lulu.unison.library.LocalTrackId
import fr.lulu.unison.model.Track
import fr.lulu.unison.source.MusicSource
import fr.lulu.unison.source.SourceHealth
import fr.lulu.unison.source.SourceIds
import fr.lulu.unison.source.SourceResolver
import fr.lulu.unison.source.StreamInfo
import fr.lulu.unison.source.StreamRequest
import fr.lulu.unison.source.StreamUnavailableException
import fr.lulu.unison.source.TrackRef
import kotlinx.coroutines.runBlocking
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File
import java.io.IOException

class LocalMusicTest {
    @get:Rule val folder = TemporaryFolder()

    private class FakeStore : AudioStore {
        var allowed = true
        val files = mutableListOf<AudioFile>()
        val content = mutableMapOf<String, String>()
        val pictures = mutableMapOf<String, ByteArray>()
        var opens = 0
        override fun allowed() = allowed
        override fun list() = files.toList()
        override fun open(uri: String) = content[uri]?.byteInputStream()?.also { opens++ } ?: throw IOException("absent")
        override fun picture(uri: String) = pictures[uri]
    }

    private val store = FakeStore()
    private val dir by lazy { File(folder.root, "local") }
    private var clock = 1_000L
    private fun music() = LocalMusic(dir, store) { clock }

    private var nextId = 1L
    private fun put(
        path: String, content: String, title: String? = "Titre $content", artist: String? = "Artiste",
        album: String? = null, durationMs: Long = 200_000, modified: Long = nextId,
    ): AudioFile {
        val id = nextId++
        val f = AudioFile(
            id, "content://media/$id", path.substringBeforeLast('/') + "/", path.substringAfterLast('/'),
            content.length.toLong(), modified, title, artist, album, durationMs,
        )
        store.files += f
        store.content[f.uri] = content
        return f
    }

    @Test fun onlyTheChosenFoldersAndTheirSubfoldersAreListed() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        put("Music/Rap/b.mp3", "b")
        put("Download/c.mp3", "c")
        val m = music()
        m.scan(setOf("Music/"))
        assertEquals(setOf("Titre a", "Titre b"), m.tracks.value.map { it.title }.toSet())
        assertTrue(m.tracks.value.all { LocalTrackId.isLocal(it.id) })
        m.scan(setOf("Download/"))
        assertEquals(listOf("Titre c"), m.tracks.value.map { it.title })
        m.scan(emptySet())
        assertTrue(m.tracks.value.isEmpty())
    }

    @Test fun aRemovedTrackLeavesTheListButTheFileStillPlays() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        put("Music/b.mp3", "b")
        val m = music()
        m.scan(setOf("Music/"))
        val a = m.tracks.value.first { it.title == "Titre a" }
        m.hide(listOf(a.id))
        assertEquals(listOf("Titre b"), m.tracks.value.map { it.title })
        assertEquals(1, m.hiddenCount.value)
        // Une playlist qui le contient peut toujours le lire.
        assertTrue(m.uri(a.id) != null)
    }

    @Test fun aRemovedTrackStaysRemovedAfterARescanAndARestart_untilRestored() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        val first = music()
        first.scan(setOf("Music/"))
        first.hide(listOf(first.tracks.value.single().id))
        first.scan(setOf("Music/"))
        assertTrue(first.tracks.value.isEmpty())
        val reopened = music()
        assertTrue(reopened.tracks.value.isEmpty())
        assertEquals(1, reopened.hiddenCount.value)
        reopened.restoreHidden()
        assertEquals(listOf("Titre a"), reopened.tracks.value.map { it.title })
        assertEquals(0, reopened.hiddenCount.value)
    }

    @Test fun theNewestComeFirst() = runBlocking<Unit> {
        put("Music/old.mp3", "old", modified = 10)
        put("Music/new.mp3", "new", modified = 20)
        val m = music()
        m.scan(setOf("Music/"))
        assertEquals(listOf("Titre new", "Titre old"), m.tracks.value.map { it.title })
    }

    @Test fun aKnownFileIsNotReadAgain_andTheIndexSurvivesARestart() = runBlocking<Unit> {
        val f = put("Music/a.mp3", "a")
        music().scan(setOf("Music/"))
        assertEquals(1, store.opens)
        val reopened = music()
        assertEquals(1, reopened.tracks.value.size)
        reopened.scan(setOf("Music/"))
        assertEquals(1, store.opens)
        assertEquals(f.uri, reopened.uri(reopened.tracks.value.single().id))
    }

    @Test fun theIdComesFromTheContent_soAMovedFileKeepsIt() = runBlocking<Unit> {
        put("Music/a.mp3", "même")
        val m = music()
        m.scan(setOf("Music/"))
        val id = m.tracks.value.single().id
        store.files.clear()
        val moved = put("Music/Rangé/a.mp3", "même")
        m.scan(setOf("Music/"))
        assertEquals(id, m.tracks.value.single().id)
        assertEquals(moved.uri, m.uri(id))
    }

    @Test fun theSameFileTwiceIsListedOnce() = runBlocking<Unit> {
        put("Music/a.mp3", "même")
        put("Download/a (1).mp3", "même")
        val m = music()
        m.scan(setOf("Music/", "Download/"))
        assertEquals(1, m.tracks.value.size)
    }

    @Test fun aVanishedFileIsForgotten_withItsCover() = runBlocking<Unit> {
        val f = put("Music/a.mp3", "a")
        store.pictures[f.uri] = byteArrayOf(1, 2, 3)
        val m = music()
        m.scan(setOf("Music/"))
        val cover = m.tracks.value.single().cover
        assertTrue(cover.startsWith("file:"))
        assertTrue(File(java.net.URI(cover)).isFile)
        store.files.clear()
        m.scan(setOf("Music/"))
        assertTrue(m.tracks.value.isEmpty())
        assertFalse(File(java.net.URI(cover)).exists())
    }

    @Test fun anUnreadableFileIsSkipped() = runBlocking<Unit> {
        val f = put("Music/a.mp3", "a")
        store.content.remove(f.uri)
        put("Music/b.mp3", "b")
        val m = music()
        m.scan(setOf("Music/"))
        assertEquals(listOf("Titre b"), m.tracks.value.map { it.title })
    }

    @Test fun withoutPermissionNothingChanges() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        val m = music()
        m.scan(setOf("Music/"))
        store.allowed = false
        m.scan(setOf("Music/"))
        assertEquals(1, m.tracks.value.size)
        assertTrue(m.folders().isEmpty())
    }

    @Test fun withoutTagsTheFileNameNamesTheTrack() = runBlocking<Unit> {
        // Sans étiquette, Android donne le nom du fichier comme titre et pas d'artiste.
        put("Music/03 - Daft Punk - One More Time.flac", "x", title = "03 - Daft Punk - One More Time", artist = null)
        val m = music()
        m.scan(setOf("Music/"))
        val t = m.tracks.value.single()
        assertEquals("Daft Punk", t.artist)
        assertEquals("One More Time", t.title)
        assertEquals("" to "ma demo", LocalMusic.fromFileName("ma_demo.m4a"))
        assertEquals("" to "Sans titre", LocalMusic.fromFileName(""))
    }

    // --- Dossiers ---

    @Test fun foldersCountTheirSubfolders() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        put("Music/Rap/b.mp3", "b")
        put("Music/Rap/Jul/c.mp3", "c")
        val f = music().folders().associate { it.path to it.count }
        assertEquals(mapOf("Music/" to 3, "Music/Rap/" to 2, "Music/Rap/Jul/" to 1), f)
    }

    @Test fun togglingFolders() {
        // Cocher un parent absorbe ses sous-dossiers déjà cochés.
        assertEquals(setOf("Music/"), LocalMusic.toggle(setOf("Music/Rock/"), "Music/"))
        // Décocher un sous-dossier d'un parent coché garde le reste du parent, fichiers posés à sa racine compris.
        val noRap = LocalMusic.toggle(setOf("Music/"), "Music/Rap/")
        assertTrue(LocalMusic.isChosen(noRap, "Music/"))
        assertTrue(LocalMusic.isChosen(noRap, "Music/Rock/"))
        assertFalse(LocalMusic.isChosen(noRap, "Music/Rap/"))
        assertFalse(LocalMusic.isChosen(noRap, "Music/Rap/Jul/"))
        assertTrue(LocalMusic.isPartial(noRap, "Music/"))
        assertEquals(listOf("Music/"), LocalMusic.included(noRap))
        // Recocher un sous-dossier d'un dossier exclu.
        val jul = LocalMusic.toggle(noRap, "Music/Rap/Jul/")
        assertTrue(LocalMusic.isChosen(jul, "Music/Rap/Jul/"))
        assertFalse(LocalMusic.isChosen(jul, "Music/Rap/PNL/"))
        // Recocher le dossier exclu, puis décocher le parent : il ne reste rien.
        assertEquals(setOf("Music/"), LocalMusic.toggle(jul, "Music/Rap/"))
        assertEquals(emptySet<String>(), LocalMusic.toggle(jul, "Music/"))
        assertEquals(setOf("Download/"), LocalMusic.toggle(setOf("Download/", "Music/"), "Music/"))
        assertFalse(LocalMusic.isChosen(setOf("Music/Rap/"), "Music/"))
        assertEquals("Music/", LocalMusic.parentOf("Music/Rap/"))
        assertEquals("", LocalMusic.parentOf("Music/"))
    }

    @Test fun anExcludedSubfolderIsNotScanned() = runBlocking<Unit> {
        put("Music/a.mp3", "a")
        put("Music/Rap/b.mp3", "b")
        val m = music()
        m.scan(LocalMusic.toggle(setOf("Music/"), "Music/Rap/"))
        assertEquals(listOf("Titre a"), m.tracks.value.map { it.title })
    }

    // --- Infos complétées en ligne ---

    @Test fun missingInfoIsFilledFromTheSameRecording_withoutReplacingTags() = runBlocking<Unit> {
        put("Music/a.mp3", "a", title = "One More Time", artist = "Daft Punk", album = null, durationMs = 320_000)
        val m = music()
        m.scan(setOf("Music/"))
        val online = listOf(
            Track("yt1", "One More Time (Live)", "Daft Punk", "Alive", "https://img/live", 330_000),
            Track("yt2", "One More Time", "Studio Orchestra", "Hommage", "https://img/autre", 320_000),
            Track("yt3", "One More Time", "Daft Punk", "Discovery", "https://img/discovery", 321_000),
        )
        val updated = m.enrich { online }
        val t = m.tracks.value.single()
        assertEquals(listOf(t), updated)
        assertEquals("Discovery", t.album)
        assertEquals("https://img/discovery", t.cover)
        assertEquals("Daft Punk", t.artist)
        assertEquals("One More Time", t.title)
    }

    @Test fun noMatchNoChange_andNotAskedAgainBeforeAMonth() = runBlocking<Unit> {
        put("Music/a.mp3", "a", title = "Ma démo", artist = "Moi", durationMs = 90_000)
        val m = music()
        m.scan(setOf("Music/"))
        var asked = 0
        val search: suspend (String) -> List<Track> = { asked++; listOf(Track("yt", "Ma démo", "Moi", "Album", "https://img", 200_000)) }
        assertTrue(m.enrich(search).isEmpty())
        assertEquals("", m.tracks.value.single().cover)
        m.enrich(search)
        assertEquals(1, asked)
        clock += 31L * 24 * 3600 * 1000
        m.enrich(search)
        assertEquals(2, asked)
    }

    @Test fun aNetworkErrorIsRetriedNextTime() = runBlocking<Unit> {
        put("Music/a.mp3", "a", title = "One More Time", artist = "Daft Punk", durationMs = 320_000)
        val m = music()
        m.scan(setOf("Music/"))
        m.enrich { throw IOException("hors ligne") }
        m.enrich { listOf(Track("yt", "One More Time", "Daft Punk", "Discovery", "https://img", 320_000)) }
        assertEquals("https://img", m.tracks.value.single().cover)
    }

    @Test fun completedInfoSurvivesARescan() = runBlocking<Unit> {
        put("Music/a.mp3", "a", title = "One More Time", artist = "Daft Punk", durationMs = 320_000)
        val m = music()
        m.scan(setOf("Music/"))
        m.enrich { listOf(Track("yt", "One More Time", "Daft Punk", "Discovery", "https://img", 320_000)) }
        // Fichier réindexé par Android : nouvel identifiant, même contenu.
        store.files.clear()
        put("Music/a.mp3", "a", title = "One More Time", artist = "Daft Punk", durationMs = 320_000)
        m.scan(setOf("Music/"))
        assertEquals("https://img", music().tracks.value.single().cover)
    }

    // --- Lecture ---

    private class FakeYouTube(val tracks: List<Track>) : MusicSource {
        override val id = SourceIds.YOUTUBE
        override val displayName = id
        override suspend fun health() = SourceHealth.Ok
        override suspend fun search(query: String, limit: Int) = tracks
        override suspend fun stream(trackId: String, request: StreamRequest) =
            StreamInfo(url = "https://cdn.example.test/$trackId", expiresAtMs = Long.MAX_VALUE, sourceId = id, cacheKey = "yt:$trackId")
        override fun invalidate(trackId: String) = Unit
    }

    private val mine = Track("local:abc", "One More Time", "Daft Punk", durationMs = 320_000)
    private val onYouTube = FakeYouTube(listOf(mine.copy(id = "yt123")))
    private val uri = "content://media/external/audio/media/7"

    private fun resolver(uri: String?, shared: Boolean = false, youtube: MusicSource = onYouTube) =
        SourceResolver(youtube, { null }, shared = { shared }, localUri = { uri })

    @Test fun alonePlaysTheFileItself() = runBlocking<Unit> {
        val info = resolver(uri).resolve(TrackRef.of(mine))
        assertEquals(SourceIds.LOCAL, info.sourceId)
        assertEquals(uri, info.url)
        assertEquals(null, resolver(uri).upgrade(TrackRef.of(mine), StreamRequest.Best))
    }

    @Test fun togetherEveryonePlaysTheYouTubeRecordingWhenThereIsOne() = runBlocking<Unit> {
        assertEquals(SourceIds.YOUTUBE, resolver(uri, shared = true).resolve(TrackRef.of(mine)).sourceId)
        assertEquals(SourceIds.LOCAL, resolver(uri, shared = true, youtube = FakeYouTube(emptyList())).resolve(TrackRef.of(mine)).sourceId)
    }

    @Test fun aPhoneWithoutTheFileLooksOnYouTube() = runBlocking<Unit> {
        assertEquals(SourceIds.YOUTUBE, resolver(null).resolve(TrackRef.of(mine)).sourceId)
        val missing = runCatching { resolver(null, youtube = FakeYouTube(emptyList())).resolve(TrackRef.of(mine)) }
        assertNotNull(missing.exceptionOrNull() as? StreamUnavailableException)
    }
}
