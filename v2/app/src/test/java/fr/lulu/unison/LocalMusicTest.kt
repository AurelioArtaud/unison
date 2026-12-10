package fr.lulu.unison

import fr.lulu.unison.library.AudioTags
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
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Rule
import org.junit.Test
import org.junit.rules.TemporaryFolder
import java.io.File

class LocalMusicTest {
    @get:Rule val folder = TemporaryFolder()

    private var tags: AudioTags? = AudioTags(title = "Ma chanson", artist = "Moi", durationMs = 1_000, picture = byteArrayOf(1, 2))
    private val dir by lazy { File(folder.root, "local") }
    private fun music() = LocalMusic(dir) { tags }

    private suspend fun LocalMusic.addBytes(name: String, content: String) = add(name) { content.byteInputStream() }

    @Test fun anAddedFileIsCopiedAndRemembered() = runBlocking<Unit> {
        val added = music().addBytes("a.mp3", "audio") as LocalMusic.Added.Ok
        assertTrue(LocalTrackId.isLocal(added.track.id))
        assertEquals("Ma chanson", added.track.title)
        assertEquals("Moi", added.track.artist)
        // Relu depuis le disque, comme au prochain lancement.
        val reopened = music()
        assertEquals(listOf(added.track), reopened.tracks.value)
        assertEquals("audio", reopened.file(added.track.id)!!.readText())
        assertTrue(added.track.cover.startsWith("file:"))
    }

    @Test fun theSameContentIsOnlyAddedOnce() = runBlocking<Unit> {
        val m = music()
        m.addBytes("a.mp3", "audio")
        assertEquals(LocalMusic.Added.Already, m.addBytes("copie.mp3", "audio"))
        assertEquals(1, m.tracks.value.size)
    }

    @Test fun theMostRecentComesFirst() = runBlocking<Unit> {
        val m = music()
        tags = AudioTags(title = "Un")
        m.addBytes("1.mp3", "un")
        tags = AudioTags(title = "Deux")
        m.addBytes("2.mp3", "deux")
        assertEquals(listOf("Deux", "Un"), music().tracks.value.map { it.title })
    }

    @Test fun aFileThatIsNotAudioLeavesNothingBehind() = runBlocking<Unit> {
        tags = null
        val m = music()
        assertEquals(LocalMusic.Added.Failed, m.addBytes("notes.txt", "texte"))
        assertTrue(m.tracks.value.isEmpty())
        assertTrue(dir.listFiles().orEmpty().isEmpty())
    }

    @Test fun anUnreadableFileFails() = runBlocking<Unit> {
        assertEquals(LocalMusic.Added.Failed, music().add("a.mp3") { throw java.io.IOException("plus là") })
        assertEquals(LocalMusic.Added.Failed, music().add("a.mp3") { null })
    }

    @Test fun removingDeletesTheCopyAndItsCover() = runBlocking<Unit> {
        val m = music()
        val id = (m.addBytes("a.mp3", "audio") as LocalMusic.Added.Ok).track.id
        m.remove(id)
        assertNull(m.file(id))
        assertTrue(music().tracks.value.isEmpty())
        assertEquals(listOf("index.json"), dir.list()!!.toList())
    }

    @Test fun withoutTagsTheFileNameNamesTheTrack() = runBlocking<Unit> {
        tags = AudioTags()
        val t = (music().addBytes("03 - Daft Punk - One More Time.flac", "x") as LocalMusic.Added.Ok).track
        assertEquals("Daft Punk", t.artist)
        assertEquals("One More Time", t.title)
        assertEquals("" to "ma demo", LocalMusic.fromFileName("ma_demo.m4a"))
        assertEquals("" to "Sans titre", LocalMusic.fromFileName(""))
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

    private fun resolver(file: File?, shared: Boolean = false, youtube: MusicSource = onYouTube) =
        SourceResolver(youtube, { null }, shared = { shared }, localFile = { file })

    @Test fun alonePlaysTheFileItself() = runBlocking<Unit> {
        val file = folder.newFile("a.mp3")
        val info = resolver(file).resolve(TrackRef.of(mine))
        assertEquals(SourceIds.LOCAL, info.sourceId)
        assertEquals(file.toURI().toString(), info.url)
        assertNull(resolver(file).upgrade(TrackRef.of(mine), StreamRequest.Best))
    }

    @Test fun togetherEveryonePlaysTheYouTubeRecordingWhenThereIsOne() = runBlocking<Unit> {
        val file = folder.newFile("a.mp3")
        assertEquals(SourceIds.YOUTUBE, resolver(file, shared = true).resolve(TrackRef.of(mine)).sourceId)
        assertEquals(SourceIds.LOCAL, resolver(file, shared = true, youtube = FakeYouTube(emptyList())).resolve(TrackRef.of(mine)).sourceId)
    }

    @Test fun aPhoneWithoutTheFileLooksOnYouTube() = runBlocking<Unit> {
        assertEquals(SourceIds.YOUTUBE, resolver(null).resolve(TrackRef.of(mine)).sourceId)
        val missing = runCatching { resolver(null, youtube = FakeYouTube(emptyList())).resolve(TrackRef.of(mine)) }
        assertNotNull(missing.exceptionOrNull() as? StreamUnavailableException)
    }
}
