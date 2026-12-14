package fr.lulu.unison.ui

import kotlinx.coroutines.CancellationException
import fr.lulu.unison.youtube.YouTubeLogin
import fr.lulu.unison.youtube.MicroG
import android.util.Log
import android.app.Activity
import android.accounts.OperationCanceledException
import android.accounts.Account
import android.app.Application
import androidx.lifecycle.AndroidViewModel
import androidx.lifecycle.viewModelScope
import fr.lulu.unison.BuildConfig
import fr.lulu.unison.UnisonApp
import fr.lulu.unison.data.Profile
import fr.lulu.unison.importer.ImportEntry
import fr.lulu.unison.importer.ImportUi
import fr.lulu.unison.artists.ArtistFeed
import fr.lulu.unison.library.DownloadRow
import fr.lulu.unison.library.ArtistRank
import fr.lulu.unison.library.Discover
import fr.lulu.unison.library.ForYou
import fr.lulu.unison.library.LocalMusic
import fr.lulu.unison.library.LocalTrackId
import fr.lulu.unison.library.HomeRank
import fr.lulu.unison.library.PlayContext
import fr.lulu.unison.library.RewindItem
import fr.lulu.unison.youtube.YtParser
import fr.lulu.unison.library.LibraryEntry
import fr.lulu.unison.library.LibraryHit
import fr.lulu.unison.library.LibrarySource
import fr.lulu.unison.library.LibraryMix
import fr.lulu.unison.library.LibrarySearch
import fr.lulu.unison.library.SubscriptionRow
import fr.lulu.unison.library.DownloadState
import fr.lulu.unison.library.PlaylistSummary
import fr.lulu.unison.offline.DownloadStatus
import fr.lulu.unison.library.SavedRow
import fr.lulu.unison.lyrics.Lyrics
import fr.lulu.unison.model.BlindConfig
import fr.lulu.unison.model.BlindGame
import fr.lulu.unison.model.JoinInfo
import fr.lulu.unison.playback.SleepTimer
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.model.Track
import fr.lulu.unison.model.TransportKind
import fr.lulu.unison.session.Cmd
import fr.lulu.unison.source.ManifestSource
import fr.lulu.unison.source.SourceConfig
import fr.lulu.unison.source.SourceHealth
import fr.lulu.unison.source.SourceIds
import fr.lulu.unison.youtube.ArtistPage
import fr.lulu.unison.youtube.CollectionPage
import fr.lulu.unison.youtube.Quality
import fr.lulu.unison.youtube.SearchFilter
import fr.lulu.unison.youtube.SongItem
import fr.lulu.unison.youtube.Section
import fr.lulu.unison.youtube.YtItem
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.flowOn
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.distinctUntilChanged
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.drop
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.mapLatest
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.transformLatest
import kotlinx.coroutines.async
import kotlinx.coroutines.awaitAll
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import kotlinx.coroutines.sync.Semaphore
import kotlinx.coroutines.sync.withPermit
import kotlinx.coroutines.withTimeoutOrNull
import kotlinx.coroutines.withContext
import fr.lulu.unison.wrapped.Wrapped
import fr.lulu.unison.wrapped.WrappedCard
import fr.lulu.unison.wrapped.WrappedPeriod
import java.time.ZoneId
import java.util.concurrent.ConcurrentHashMap

/** Titre en cours tel que l'interface peut le montrer : jamais pendant un blind test, ce serait la réponse. */
private fun visibleItem(s: fr.lulu.unison.model.SessionSnapshot): QueueItem? = if (s.blind != null) null else s.anchor.item

/** Chargement d'une page du catalogue. */
sealed interface Load<out T> {
    data object Loading : Load<Nothing>
    data class Ready<T>(val value: T) : Load<T>
    data class Failed(val message: String) : Load<Nothing>
}

sealed interface LyricsUi {
    data object Idle : LyricsUi
    data class Loading(val trackId: String) : LyricsUi
    data class Ready(val trackId: String, val lyrics: Lyrics) : LyricsUi
    data class Missing(val trackId: String) : LyricsUi
}

/** Étapes de l'ajout d'une source importée. */
sealed interface AddSourceUi {
    data object Idle : AddSourceUi
    data class Entering(val url: String = "", val error: String? = null) : AddSourceUi
    data class Checking(val url: String) : AddSourceUi
    data class Confirm(val url: String, val inspection: ManifestSource.Companion.Inspection) : AddSourceUi
}

/** Ce qui se passe côté « écouter ensemble ». */
sealed interface Busy {
    data object Idle : Busy
    data object Opening : Busy
    data class Joining(val hostName: String) : Busy
    data class Failed(val message: String) : Busy
}

/** Un Wrapped de la liste : sa période, son nombre d'écoutes, s'il est prêt (période finie) et s'il a déjà été ouvert. */
data class WrappedEntry(val period: WrappedPeriod, val plays: Int, val ready: Boolean, val seen: Boolean)

/** Les Wrapped qui ont de quoi raconter, les plus récents d'abord, et celui à annoncer sur l'accueil. */
data class WrappedHome(val entries: List<WrappedEntry> = emptyList(), val banner: WrappedEntry? = null)

/** Ce que l'accueil montre de la session : écoute partagée, nombre de membres, nom de l'hôte. */
data class SessionSummary(val shared: Boolean, val members: Int, val hostName: String) {
    companion object {
        fun of(s: fr.lulu.unison.model.SessionSnapshot) = SessionSummary(s.shared, s.members.size, s.hostName)
    }
}

data class SearchUi(
    val query: String = "",
    val filter: SearchFilter = SearchFilter.SONGS,
    /** Vrai une fois la recherche lancée : on montre les résultats, plus les suggestions. */
    val submitted: Boolean = false,
    val suggestions: List<String> = emptyList(),
    val results: Load<List<YtItem>>? = null,
    /** Recherche dans la source importée choisie plutôt que dans YouTube Music. */
    val inSource: Boolean = false,
)

@OptIn(ExperimentalCoroutinesApi::class)
class AppViewModel(app: Application) : AndroidViewModel(app) {
    private val graph = (app as UnisonApp).graph
    private val sessions = graph.sessions
    private val catalog = graph.catalog
    private val library = graph.library
    val updates = graph.updates

    val snapshot = sessions.snapshot
    val joinInfo = sessions.joinInfo
    val linkStatus = sessions.status
    val listenHere = sessions.listenHere
    val player = graph.playback.state
    val driftMs = graph.playback.driftMs

    /** Minuteur de sommeil armé, ou null. Il ne sert qu'en écoute seul. */
    val sleepTimer = graph.playback.sleep.state
    fun sleepTimerRemainingMs(): Long? = graph.playback.sleep.remainingMs()
    fun startSleepTimer(minutes: Int) {
        graph.playback.sleep.startIn(minutes)
        val shown = minutes.coerceIn(1, SleepTimer.MAX_MIN)
        toast("La musique s'arrêtera dans " + when {
            shown < 60 -> "$shown min"
            shown % 60 == 0 -> if (shown == 60) "1 heure" else "${shown / 60} heures"
            else -> "${shown / 60} h ${"%02d".format(shown % 60)}"
        })
    }
    fun sleepAtTrackEnd() { graph.playback.sleep.startAtTrackEnd(); toast("La musique s'arrêtera à la fin du titre") }
    fun cancelSleepTimer() { graph.playback.sleep.cancel(); toast("Minuteur désactivé") }

    // Morceaux du snapshot de session, pour que chaque écran ne se recompose qu'à ce qui le concerne
    // (le snapshot entier change à chaque mouvement de file, d'ancre ou de membre).
    /** Titre en cours, ou null quand rien ne joue. */
    val currentItem: StateFlow<QueueItem?> = snapshot.map { visibleItem(it) }.distinctUntilChanged()
        .stateIn(viewModelScope, SharingStarted.Eagerly, visibleItem(snapshot.value))
    val playing: StateFlow<Boolean> = snapshot.map { it.anchor.playing }.distinctUntilChanged()
        .stateIn(viewModelScope, SharingStarted.Eagerly, snapshot.value.anchor.playing)
    val sessionSummary: StateFlow<SessionSummary> = snapshot.map { SessionSummary(it.shared, it.members.size, it.hostName) }
        .distinctUntilChanged().stateIn(viewModelScope, SharingStarted.Eagerly, SessionSummary.of(snapshot.value))
    val settings = graph.settings

    /** Partie de blind test en cours (ou terminée, classement à l'écran), sinon null. */
    val blind: StateFlow<BlindGame?> = snapshot.map { it.blind }.distinctUntilChanged()
        .stateIn(viewModelScope, SharingStarted.Eagerly, snapshot.value.blind)

    /** L'heure de l'hôte, pour caler les comptes à rebours du jeu sur les mêmes instants chez tout le monde. */
    fun hostNow(): Long = sessions.hostNow()

    fun startBlindTest(tracks: List<Track>, config: BlindConfig) = send(Cmd.BlindStart(tracks, config))
    fun answerBlind(round: Int, choice: Int) = send(Cmd.BlindAnswer(round, choice))
    fun endBlindTest() = send(Cmd.BlindEnd)

    val updateState = updates.state
    val isHost: Boolean get() = sessions.isHost
    val myId: String get() = sessions.active.value.me.id

    val profile: StateFlow<Profile?> = graph.prefs.profile.stateIn(viewModelScope, SharingStarted.Eagerly, null)
    val favorites: StateFlow<List<Track>> = library.favorites.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
    val favoriteIds: StateFlow<Set<String>> = library.favoriteIds.stateIn(viewModelScope, SharingStarted.Eagerly, emptySet())
    val history: StateFlow<List<Track>> = library.history.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
    val mostPlayed: StateFlow<List<Track>> = library.mostPlayed.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    private val _forYou = MutableStateFlow<List<Track>>(emptyList())
    /** « Pour toi » : titres proches de ce que l'utilisateur écoute, qu'il ne connaît pas encore. */
    val forYou: StateFlow<List<Track>> = _forYou.asStateFlow()

    private fun loadForYou() = viewModelScope.launch {
        val now = System.currentTimeMillis()
        val rows = runCatching { library.historyRows.first() }.getOrDefault(emptyList())
        val contexts = runCatching { library.contexts.first() }.getOrDefault(emptyList())
        // Les titres qu'on écoute en ce moment : quand ils changent, la sélection est refaite avant son délai.
        val hot = HomeRank.seeds(rows, emptyList(), emptyList(), now, hot = 3, limit = 3).map { it.id }
        val cached = graph.forYouCache.read()
        if (cached != null) {
            _forYou.value = cached.tracks
            val same = cached.tag.split(',').count { it in hot } >= minOf(2, hot.size)
            if (now - cached.savedAt < FOR_YOU_TTL_MS && same) return@launch
        }
        val favs = runCatching { library.favorites.first() }.getOrDefault(emptyList()).shuffled()
        val seeds = HomeRank.seeds(rows, contexts, favs.take(1), now).let { s ->
            if (s.size >= 3) s else (s + favs).distinctBy { it.id }.take(5)
        }
        if (seeds.isEmpty()) return@launch
        val radios = coroutineScope {
            seeds.map { seed -> async { withTimeoutOrNull(8_000) { runCatching { catalog.radio(seed.id) }.getOrNull() }.orEmpty() } }.awaitAll()
        }
        val known = runCatching { library.favoriteIds.first() }.getOrDefault(emptySet()) +
            runCatching { library.history.first() }.getOrDefault(emptyList()).map { it.id } + seeds.map { it.id }
        val picks = withContext(Dispatchers.Default) { ForYou.pick(radios, known) }
        if (picks.size >= 6) {
            _forYou.value = picks
            graph.forYouCache.write(picks, tag = hot.joinToString(","))
        }
    }
    val playlists: StateFlow<List<PlaylistSummary>> = library.playlists.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
    val saved: StateFlow<List<SavedRow>> = library.saved.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    // --- Accueil : ce qu'on écoute ---

    /**
     * Endroits de la bibliothèque tels qu'ils sont maintenant (nom, nombre de titres), par clé, et l'ordre de
     * repli pour une bibliothèque qui n'a pas encore d'écoutes : favoris, plus écoutés, playlists, albums
     * enregistrés, téléchargements.
     */
    private val places: Flow<Pair<Map<String, PlayContext>, List<PlayContext>>> = combine(
        library.playlists, library.saved, library.favorites, library.mostPlayed, library.downloads,
    ) { lists, saved, favs, most, dls ->
        val done = dls.count { it.state == DownloadState.DONE }
        val cold = buildList {
            if (favs.isNotEmpty()) add(PlayContext.Favorites.copy(subtitle = titles(favs.size)))
            if (most.size >= 5) add(PlayContext.MostPlayed.copy(subtitle = titles(most.size)))
            lists.forEach { add(PlayContext.playlist(it.pid, it.name, it.cover, titles(it.count))) }
            saved.forEach { add(PlayContext.collection(it.browseId, it.title, it.subtitle.ifBlank { if (it.isAlbum) "Album" else "Playlist" }, it.thumbnail, it.isAlbum)) }
            if (done > 0) add(PlayContext.Downloads.copy(subtitle = titles(done)))
        }
        cold.associateBy { it.key } to cold
    }

    /** Raccourcis du haut de l'accueil, hors Mix : ce qu'on écoute en ce moment et souvent. Null au chargement. */
    val shortcuts: StateFlow<List<PlayContext>?> = combine(library.contexts, places) { rows, (live, cold) ->
        // Avec le Mix, un nombre pair de cases.
        HomeRank.shortcuts(rows, live, cold, System.currentTimeMillis()).let { if (it.size % 2 == 0) it.dropLast(1) else it }
    }.flowOn(Dispatchers.Default).stateIn(viewModelScope, SharingStarted.Eagerly, null)

    /** « Réécouter » : albums, playlists et artistes écoutés, et titres lancés seuls. */
    val rewind: StateFlow<List<RewindItem>> = combine(library.contexts, places, library.historyRows, shortcuts) { rows, (live, _), history, top ->
        HomeRank.rewind(rows, live, history, exclude = top.orEmpty().mapTo(HashSet()) { it.key })
    }.flowOn(Dispatchers.Default).stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    // --- Hors ligne ---

    private val downloads = graph.downloads
    /** État de chaque titre téléchargé ou en cours (repère sur les lignes de titre). */
    val downloadStatus: StateFlow<Map<String, DownloadStatus>> = downloads.status
    val downloadRows: StateFlow<List<DownloadRow>> = downloads.rows.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
    val downloadsPaused: StateFlow<Boolean> = downloads.paused
    val waitingForWifi: StateFlow<Boolean> = downloads.waitingForWifi
    val online: StateFlow<Boolean> = graph.connectivity.online

    /** Paroles du titre en cours, cherchées dès qu'il change. */
    val lyrics: StateFlow<LyricsUi> = snapshot.map { if (it.blind != null) null else it.anchor.item?.track }
        .distinctUntilChangedBy { it?.id }
        .transformLatest { track ->
            if (track == null) { emit(LyricsUi.Idle); return@transformLatest }
            emit(LyricsUi.Loading(track.id))
            // Sans artiste (titre d'une page d'album enregistré avant correction) : on le redemande à YouTube Music.
            val target = if (fr.lulu.unison.lyrics.LyricsQuery.artist(track).isNotBlank() || !online.value || LocalTrackId.isLocal(track.id)) track
            else withTimeoutOrNull(5_000) { runCatching { catalog.track(track.id) }.getOrNull() }
                ?.artist?.takeIf { it.isNotBlank() }?.let { track.copy(artist = it) } ?: track
            val found = runCatching { graph.lyrics.lyricsFor(target) }.getOrNull()
            emit(if (found != null) LyricsUi.Ready(track.id, found) else LyricsUi.Missing(track.id))
        }
        .stateIn(viewModelScope, SharingStarted.Eagerly, LyricsUi.Idle)

    private val _message = MutableStateFlow<String?>(null)
    /** Message bref affiché en bas de l'écran. */
    val message: StateFlow<String?> = _message.asStateFlow()
    private var messageJob: Job? = null

    fun toast(text: String) {
        messageJob?.cancel()
        _message.value = text
        messageJob = viewModelScope.launch { delay(2_600); _message.value = null }
    }

    /** Le message est balayé avant la fin de son délai. */
    fun dismissMessage() {
        messageJob?.cancel()
        _message.value = null
    }

    fun onResume() {
        updates.resumeAfterPermission()
        wrappedTick.value++
        // Retour dans l'app : on récupère ce qui s'est passé sur les autres appareils.
        if (System.currentTimeMillis() - graph.librarySync.ui.value.lastAt > 30_000) viewModelScope.launch { graph.librarySync.run() }
    }

    // --- Lecture ---

    fun positionMs(): Long = graph.playback.positionMs()
    fun durationMs(): Long = graph.playback.durationMs()
    fun send(cmd: Cmd) = sessions.send(cmd)
    fun togglePlay() = send(if (snapshot.value.anchor.playing) Cmd.Pause else Cmd.Resume)

    /**
     * Toucher un titre : seul, on le lance tout de suite (avec ses voisins de liste) ;
     * à plusieurs, on l'ajoute à la file commune plutôt que de couper ce que tout le monde écoute.
     */
    fun play(tracks: List<Track>, index: Int = 0, from: PlayContext? = null) {
        val track = tracks.getOrNull(index) ?: return
        if (snapshot.value.shared && snapshot.value.anchor.item != null) {
            send(Cmd.AddTrack(track)); toast("Ajouté à la file")
        } else {
            launchedFrom(from, tracks)
            send(Cmd.PlayTracks(tracks, index))
        }
    }

    /** Retient d'où vient la file qu'on lance ([from] : playlist, album… ou null), pour l'historique et l'accueil. */
    private fun launchedFrom(from: PlayContext?, tracks: List<Track>) = viewModelScope.launch {
        graph.nowPlaying.set(from, tracks.map { it.id })
    }

    /**
     * « Tout lire » : remplace la file, même à plusieurs (c'est une action explicite).
     * [shuffle] : bouton « Aléatoire » ; l'aléatoire s'active, l'ordre de la liste reste mémorisé.
     */
    fun playAll(tracks: List<Track>, shuffle: Boolean = false, from: PlayContext? = null) {
        if (tracks.isEmpty()) return
        launchedFrom(from, tracks)
        send(Cmd.PlayTracks(tracks, 0, shuffle = shuffle))
    }

    fun toggleShuffle() {
        val on = !snapshot.value.shuffle
        send(Cmd.SetShuffle(on))
        toast(if (on) "Aléatoire activé" else "Aléatoire désactivé")
    }

    fun playNext(track: Track) { send(Cmd.AddTrack(track, playNext = true)); toast("Sera lu ensuite") }
    fun addToQueue(track: Track) { send(Cmd.AddTrack(track)); toast("Ajouté à la file") }
    fun addAllToQueue(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        send(Cmd.AddTracks(tracks)); toast("${tracks.size} titres ajoutés à la file")
    }

    fun playAllNext(tracks: List<Track>) {
        if (tracks.isEmpty()) return
        send(Cmd.AddTracks(tracks, playNext = true))
        toast(if (tracks.size == 1) "Sera lu ensuite" else "${tracks.size} titres seront lus ensuite")
    }

    /** Sélection : tout en favoris, ou tout retiré quand tout y est déjà. */
    fun toggleFavorites(tracks: List<Track>) = viewModelScope.launch {
        if (tracks.isEmpty()) return@launch
        val on = tracks.any { it.id !in favoriteIds.value }
        tracks.distinctBy { it.id }.forEach { library.setFavorite(it, on) }
        toast(if (on) "Ajoutés aux favoris" else "Retirés des favoris")
    }

    fun removeFromPlaylist(rowIds: List<Long>) = viewModelScope.launch {
        rowIds.forEach { library.removeFromPlaylist(it) }
        toast(if (rowIds.size == 1) "Retiré de la playlist" else "${rowIds.size} titres retirés")
    }

    /** Lance le titre seul et laisse la radio automatique prolonger la file. */
    fun startRadio(track: Track) {
        launchedFrom(null, listOf(track))
        send(Cmd.SetAutoplay(true))
        send(Cmd.PlayTracks(listOf(track), 0))
    }

    // --- Bibliothèque ---

    fun toggleFavorite(track: Track) = viewModelScope.launch {
        val on = track.id !in favoriteIds.value
        library.setFavorite(track, on)
        toast(if (on) "Ajouté aux favoris" else "Retiré des favoris")
    }

    fun createPlaylist(name: String, with: List<Track> = emptyList()) = viewModelScope.launch {
        if (name.isBlank()) return@launch
        val pid = library.createPlaylist(name)
        if (with.isNotEmpty()) library.addToPlaylist(pid, with)
        toast("Playlist « ${name.trim()} » créée")
    }

    fun addToPlaylist(playlist: PlaylistSummary, tracks: List<Track>) = viewModelScope.launch {
        val added = library.addToPlaylist(playlist.pid, tracks)
        toast(if (added == 0) "Déjà dans « ${playlist.name} »" else "Ajouté à « ${playlist.name} »")
    }

    fun playlistTracks(pid: Long) = library.playlistTracks(pid)
    fun playlistRow(pid: Long) = library.playlist(pid)
    fun removeFromPlaylist(rowId: Long) = viewModelScope.launch { library.removeFromPlaylist(rowId) }
    fun renamePlaylist(pid: Long, name: String) = viewModelScope.launch { if (name.isNotBlank()) library.renamePlaylist(pid, name) }
    fun deletePlaylist(pid: Long) = viewModelScope.launch { library.deletePlaylist(pid) }
    fun clearHistory() = viewModelScope.launch { library.clearHistory() }

    // --- Wrapped ---

    private val wrappedTick = MutableStateFlow(0)

    val account: fr.lulu.unison.account.Account get() = graph.account
    val librarySync: fr.lulu.unison.account.LibrarySync get() = graph.librarySync

    private val dismissedResume = MutableStateFlow("")

    /**
     * Ce qu'on peut reprendre d'un autre appareil. Le compte n'est relu qu'à des moments précis : l'app arrive à
     * l'écran, la musique s'arrête ici, ou la liste des appareils ouverts change (celui qui s'en va a peut-être
     * laissé une écoute). Rien n'est proposé pendant qu'on écoute quelque chose ici.
     */
    @OptIn(kotlinx.coroutines.ExperimentalCoroutinesApi::class)
    val resumeOffer: StateFlow<fr.lulu.unison.account.Resume.Offer?> by lazy {
        val remote = kotlinx.coroutines.flow.combine(
            graph.foreground,
            sessions.snapshot.map { it.anchor.playing }.distinctUntilChanged(),
            graph.remote.devices.map { list -> list.map { it.id }.toSet() }.distinctUntilChanged(),
        ) { shown, playing, _ -> shown && !playing }
            .mapLatest { wanted -> if (wanted) graph.librarySync.remotePlayback() else null }
        kotlinx.coroutines.flow.combine(remote, sessions.snapshot, dismissedResume, graph.remote.devices) { offer, s, dismissed, open ->
            val here = s.anchor
            offer?.takeIf {
                // Un appareil ouvert en ce moment se choisit dans le lecteur : la proposition ne sert que pour un appareil fermé.
                !here.playing && !s.shared && it.track.id != dismissed && open.none { d -> d.pickable && d.id == it.device } &&
                    // Déjà au même endroit du même titre : rien à proposer.
                    !(here.item?.track?.id == it.track.id && kotlin.math.abs(here.positionMs - it.positionMs) < fr.lulu.unison.account.Resume.JUMP_MS)
            }
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(), null)
    }

    /** Les autres appareils du compte ouverts en ce moment. */
    val remoteDevices: StateFlow<List<fr.lulu.unison.account.Remote.Device>> get() = graph.remote.devices
    /** Celui qu'on pilote, ou null si la musique se joue ici. */
    val remoteTarget: StateFlow<String?> get() = graph.remote.target

    /** Faux pendant qu'on est invité d'une session, à plusieurs, ou qu'une invitation est en cours : choisir un
     * appareil ne ferait alors rien (voir [fr.lulu.unison.session.SessionManager.control]). */
    val canPickDevice: StateFlow<Boolean> =
        combine(sessions.guest, sessions.joinInfo, sessions.local.snapshot.map { it.shared }.distinctUntilChanged()) { guest, joinInfo, shared ->
            !fr.lulu.unison.session.SessionManager.blocksControl(guest != null, shared, joinInfo != null)
        }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), true)

    /** Choisit où la musique se joue : null pour ce téléphone. */
    fun playOn(device: String?) = graph.remote.choose(device, graph.remotePlayer)

    fun dismissResume(trackId: String) { dismissedResume.value = trackId }

    fun resumeHere() = viewModelScope.launch {
        // La position a pu avancer depuis l'affichage.
        val offer = graph.librarySync.remotePlayback()
        if (offer == null) toast("Plus rien à reprendre") else {
            // S'il est joignable en direct, il se met en pause immédiatement.
            graph.remote.send(offer.device, fr.lulu.unison.account.Remote.Action.Pause)
            graph.sessions.local.playAt(offer.track, offer.positionMs)
            // La ligne du compte est maintenant la nôtre : l'offre ne revient pas sur les autres appareils.
            graph.librarySync.publishPlayback(fr.lulu.unison.account.Resume.Playing(offer.track, offer.positionMs, true), fr.lulu.unison.account.Resume.deviceName)
        }
    }

    /** Finishes signing in from the confirmation email link, then says how it went. */
    fun completeEmailLink(link: String) = viewModelScope.launch {
        when (val result = account.completeEmailLink(link)) {
            fr.lulu.unison.account.AccountResult.SignedIn -> toast("Adresse confirmée, tu es connecté")
            is fr.lulu.unison.account.AccountResult.Failed -> toast(result.message)
            fr.lulu.unison.account.AccountResult.ConfirmEmail -> Unit
        }
    }

    /** Une synchro qui vient de finir a pu apporter des écoutes : les Wrapped se recalculent. */
    init {
        viewModelScope.launch { graph.librarySync.ui.map { it.lastAt }.distinctUntilChanged().collect { wrappedTick.value++ } }
    }

    /** Menu développeur débloqué, et Wrapped ouvrable sans le minimum d'écoutes. */
    val devMode: StateFlow<Boolean> = graph.prefs.devMode.stateIn(viewModelScope, SharingStarted.Eagerly, false)
    val devWrappedNoMin: StateFlow<Boolean> = graph.prefs.devWrappedNoMin.stateIn(viewModelScope, SharingStarted.Eagerly, false)
    fun setDevMode(on: Boolean) = viewModelScope.launch { graph.prefs.setDevMode(on) }
    fun setDevWrappedNoMin(on: Boolean) = viewModelScope.launch { graph.prefs.setDevWrappedNoMin(on) }
    /** Les Wrapped terminés sont de nouveau annoncés sur l'accueil. */
    fun resetWrappedSeen() = viewModelScope.launch { graph.prefs.resetWrappedSeen() }

    /**
     * Un Wrapped par mois écoulé et un par année écoulée, prêts dès le 1er du mois suivant (le 1er janvier pour
     * l'année) ; le mois et l'année en cours ne sont qu'un aperçu. Seules les périodes qui ont assez d'écoutes
     * y figurent. [WrappedHome.banner] : le plus récent Wrapped prêt qu'on n'a pas encore ouvert.
     */
    val wrappedHome: StateFlow<WrappedHome> = combine(graph.wrapped.firstPlay.distinctUntilChanged(), graph.prefs.wrappedSeen, wrappedTick, devWrappedNoMin) { first, seen, _, noMin ->
        val minPlays = if (noMin) 1 else fr.lulu.unison.wrapped.WrappedStats.MIN_PLAYS
        val now = System.currentTimeMillis()
        val zone = ZoneId.systemDefault()
        val entries = WrappedPeriod.all(first, now, zone).mapNotNull { period ->
            val plays = graph.wrapped.count(period)
            if (plays < minPlays) null
            else WrappedEntry(period, plays, ready = period.isOver(now, zone), seen = period.key in seen)
        }
        WrappedHome(entries, entries.firstOrNull { it.ready && !it.seen })
    }.flowOn(Dispatchers.IO).stateIn(viewModelScope, SharingStarted.Eagerly, WrappedHome())

    /** Le Wrapped d'une période, calculé sur le téléphone ; null s'il n'y a pas assez d'écoutes. */
    suspend fun wrapped(key: String): Wrapped? {
        val period = WrappedPeriod.parse(key) ?: return null
        return withContext(Dispatchers.IO) { graph.wrapped.build(period, if (devWrappedNoMin.value) 1 else fr.lulu.unison.wrapped.WrappedStats.MIN_PLAYS) }
    }

    /** Un Wrapped terminé qu'on vient d'ouvrir n'est plus annoncé sur l'accueil. */
    fun markWrappedSeen(key: String) = viewModelScope.launch {
        val period = WrappedPeriod.parse(key) ?: return@launch
        if (period.isOver(System.currentTimeMillis(), ZoneId.systemDefault())) graph.prefs.markWrappedSeen(key)
    }

    /** Ce qu'on envoie à un ami pour son quiz : le résumé de ce Wrapped, sous le nom du profil. */
    fun wrappedCard(w: Wrapped): WrappedCard = WrappedCard.of(w, profile.value?.name.orEmpty())

    /** Efface le journal d'écoutes : les Wrapped déjà passés disparaissent avec lui. */
    /** Efface le journal des écoutes ici, puis sur le compte s'il y en a un. */
    fun clearWrappedData() = viewModelScope.launch {
        withContext(Dispatchers.IO) { graph.wrapped.clear() }
        graph.librarySync.forgetPlays()
    }

    /** Garde ces titres sur le téléphone pour les écouter sans réseau. */
    fun download(requested: List<Track>) {
        val tracks = requested.filterNot { LocalTrackId.isLocal(it.id) }
        if (tracks.isEmpty()) { toast("Déjà sur ton téléphone"); return }
        val missing = tracks.filter { downloadStatus.value[it.id] == null || downloadStatus.value[it.id]?.state == DownloadState.FAILED }
        if (missing.isEmpty()) { toast(if (tracks.size == 1) "Déjà téléchargé" else "Tout est déjà téléchargé"); return }
        downloads.download(missing)
        toast(if (missing.size == 1) "Téléchargement lancé" else "${missing.size} titres à télécharger")
    }

    // --- Mes fichiers ---

    /** Fichiers audio du téléphone ajoutés par l'utilisateur. */
    val localTracks: StateFlow<List<Track>> = graph.localMusic.tracks

    /** Nombre de titres retirés de « Mes fichiers ». */
    val hiddenLocalCount: StateFlow<Int> = graph.localMusic.hiddenCount

    /** Retire des titres de « Mes fichiers » ; les fichiers restent sur le téléphone. */
    fun hideLocal(ids: List<String>) = viewModelScope.launch {
        if (ids.isEmpty()) return@launch
        withContext(Dispatchers.IO) { runCatching { graph.localMusic.hide(ids) } }
            .onSuccess { toast(if (ids.size == 1) "Retiré de Mes fichiers (le fichier est conservé)" else "${ids.size} titres retirés (les fichiers sont conservés)") }
            .onFailure { toast("Impossible de retirer") }
    }

    fun restoreHiddenLocal() = viewModelScope.launch {
        withContext(Dispatchers.IO) { runCatching { graph.localMusic.restoreHidden() } }
            .onSuccess { toast("Titres réaffichés") }
            .onFailure { toast("Impossible de réafficher") }
    }

    /** Vrai pendant la lecture des dossiers. */
    val scanningFiles: StateFlow<Boolean> = graph.localMusic.scanning

    /** Le droit de lire la musique du téléphone est accordé. */
    fun localAllowed() = graph.localMusic.allowed()

    /** Les dossiers du téléphone qui contiennent de la musique. */
    suspend fun audioFolders(): List<fr.lulu.unison.library.AudioFolder> = graph.localMusic.folders()

    fun setLocalFolders(folders: Set<String>) = viewModelScope.launch { graph.prefs.setLocalFolders(LocalMusic.simplify(folders)) }
    fun setEnrichLocal(on: Boolean) = viewModelScope.launch { graph.prefs.setEnrichLocal(on) }
    /** Relit les dossiers choisis (après avoir accordé l'autorisation, par exemple). */
    fun rescanLocal() = graph.rescanLocal()

    fun removeDownload(id: String) { downloads.remove(id); toast("Téléchargement supprimé") }
    fun removeDownloads(ids: List<String>) { ids.forEach(downloads::remove); toast("Téléchargements supprimés") }
    fun pauseDownload(id: String) = downloads.pause(id)
    fun resumeDownload(id: String) = downloads.resume(id)
    fun pauseDownloads() = downloads.pauseAll()
    fun resumeDownloads() = downloads.resumeAll()
    fun downloadSpace(): Pair<Long, Long> = downloads.spaceBytes() to downloads.freeBytes()
    fun setDownloadWifiOnly(on: Boolean) = viewModelScope.launch { graph.prefs.setDownloadWifiOnly(on) }

    // --- Artistes suivis ---

    private val subscriptions = graph.subscriptions
    val subscribedIds: StateFlow<Set<String>> = subscriptions.ids
    val subscribed: StateFlow<List<SubscriptionRow>> = subscriptions.list.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())

    private val _artistFeed = MutableStateFlow<ArtistFeed?>(null)
    /** Section « Tes artistes » de l'accueil ; null tant qu'elle n'est pas chargée (ou sans abonnement). */
    val artistFeed: StateFlow<ArtistFeed?> = _artistFeed.asStateFlow()

    fun toggleSubscription(browseId: String, name: String, thumbnail: String) = viewModelScope.launch {
        if (browseId in subscribedIds.value) {
            subscriptions.unsubscribe(browseId); toast("Tu ne suis plus $name")
        } else {
            subscriptions.subscribe(browseId, name, thumbnail); toast("Tu suis $name")
        }
    }

    private fun loadArtistFeed() = viewModelScope.launch {
        _artistFeed.value = runCatching {
            val scores = ArtistRank.scores(
                library.allSubscriptions(), library.historyRows.first(), library.contexts.first(), System.currentTimeMillis(),
            )
            subscriptions.feed(scores = scores)
        }.getOrNull()?.takeIf { it.artists.isNotEmpty() }
    }

    fun setPreferMyArtists(on: Boolean) = viewModelScope.launch { graph.prefs.setPreferMyArtists(on) }

    // --- Import ---

    private val importer = graph.importer
    val importState: StateFlow<ImportUi> = importer.state
    fun openImport(uri: android.net.Uri) = importer.open(uri)
    fun startImport() = importer.start()
    fun cancelImport() = importer.cancel()
    fun dismissImport() = importer.dismiss()
    suspend fun importCandidates(entry: ImportEntry.Song, query: String? = null): List<Track>? = importer.candidates(entry, query)
    fun resolveImport(entry: ImportEntry.Song, track: Track) { importer.resolveManually(entry, track); toast("Ajouté") }

    fun toggleSaved(browseId: String, page: CollectionPage) = viewModelScope.launch {
        val on = saved.value.none { it.browseId == browseId }
        library.setSaved(SavedRow(browseId, page.title, page.artist.ifBlank { page.subtitle }, page.thumbnail, page.isAlbum, 0), on)
        toast(if (on) "Ajouté à la bibliothèque" else "Retiré de la bibliothèque")
    }

    // --- Catalogue ---

    private val _home = MutableStateFlow<Load<List<Section>>>(Load.Loading)
    val home: StateFlow<Load<List<Section>>> = _home.asStateFlow()

    private val _discover = MutableStateFlow<List<Section>>(emptyList())
    /** « À découvrir » tiré de ce qu'on écoute ; vide sans écoutes (l'accueil de YouTube Music prend alors le relais). */
    val discover: StateFlow<List<Section>> = _discover.asStateFlow()

    private fun loadDiscover() = viewModelScope.launch {
        val now = System.currentTimeMillis()
        val rows = runCatching { library.historyRows.first() }.getOrDefault(emptyList())
        // Les titres chauds d'artistes différents : trois points de départ variés.
        val seeds = HomeRank.seeds(rows, emptyList(), emptyList(), now, hot = 8, limit = 8).distinctBy { it.artist.lowercase() }.take(3)
        if (seeds.isEmpty()) return@launch
        val tag = seeds.joinToString(",") { it.id }
        val cached = graph.discoverCache.read()
        if (cached != null) {
            _discover.value = cached.sections
            val same = cached.tag.split(',').count { id -> seeds.any { it.id == id } } >= minOf(2, seeds.size)
            if (now - cached.savedAt < FOR_YOU_TTL_MS && same) return@launch
        }
        val pages = coroutineScope {
            seeds.map { seed -> async { withTimeoutOrNull(10_000) { runCatching { catalog.related(seed.id) }.getOrNull() }.orEmpty() } }.awaitAll()
        }
        if (pages.all { it.isEmpty() }) return@launch
        val known = rows.mapTo(HashSet()) { it.track.trackId } + favoriteIds.value + _forYou.value.map { it.id }
        val followed = runCatching { library.allSubscriptions() }.getOrDefault(emptyList()).mapTo(HashSet()) { it.browseId }
        val sections = withContext(Dispatchers.Default) {
            Discover.build(seeds.zip(pages) { t, p -> Discover.Seed(t, p) }, known, followed)
        }
        if (sections.isNotEmpty()) {
            _discover.value = sections
            graph.discoverCache.write(sections, tag)
        }
    }

    fun loadHome() {
        // « Réessayer » recharge aussi « Tes artistes », resté vide si l'app a démarré sans réseau.
        loadArtistFeed()
        loadForYou()
        loadDiscover()
        viewModelScope.launch {
            // Le dernier accueil reçu s'affiche tout de suite ; le nouveau le remplace dès qu'il arrive.
            if (_home.value !is Load.Ready) _home.value = graph.homeCache.read()?.let { Load.Ready(it) } ?: Load.Loading
            runCatching { catalog.home() }.fold(
                { sections -> _home.value = Load.Ready(sections); graph.homeCache.write(sections) },
                // Sans réseau, on garde l'accueil déjà affiché plutôt qu'un message d'erreur.
                { if (_home.value !is Load.Ready) _home.value = Load.Failed(OFFLINE) },
            )
        }
    }

    private val collections = ConcurrentHashMap<String, CollectionPage>()
    private val artists = ConcurrentHashMap<String, ArtistPage>()
    private val browses = ConcurrentHashMap<String, List<Section>>()

    suspend fun collection(browseId: String): Load<CollectionPage> = cached(collections, browseId) { catalog.collection(browseId) }
    suspend fun artist(browseId: String): Load<ArtistPage> = cached(artists, browseId) { catalog.artist(browseId) }
    suspend fun browse(browseId: String, params: String?): Load<List<Section>> =
        cached(browses, "$browseId|$params") { catalog.browse(browseId, params) }

    private suspend fun <T : Any> cached(map: ConcurrentHashMap<String, T>, key: String, fetch: suspend () -> T): Load<T> {
        map[key]?.let { return Load.Ready(it) }
        return runCatching { fetch() }.fold({ map[key] = it; Load.Ready(it) }, { Load.Failed(OFFLINE) })
    }

    // --- Recherche ---

    // --- Bibliothèque : recherche dans ses titres et « Mix » ---

    private val _libraryQuery = MutableStateFlow("")
    val libraryQuery: StateFlow<String> = _libraryQuery.asStateFlow()

    /** Titres de la bibliothèque qui correspondent à [libraryQuery] ; null tant que rien n'est cherché. */
    val libraryHits: StateFlow<List<LibraryHit>?> = _libraryQuery
        .transformLatest { q ->
            if (q.isBlank()) { emit(null); return@transformLatest }
            delay(120)
            // Les albums enregistrés déjà ouverts (ou passés dans un mix) sont cherchés aussi, sans réseau.
            val entries = runCatching { library.entries() }.getOrDefault(emptyList()) + localEntries() + savedEntries(fetch = false)
            emit(withContext(Dispatchers.Default) { LibrarySearch.search(q, entries) })
        }
        .stateIn(viewModelScope, SharingStarted.WhileSubscribed(5_000), null)

    fun setLibraryQuery(q: String) { _libraryQuery.value = q }

    private val _mixing = MutableStateFlow(false)
    /** Vrai pendant que le mix se prépare (lecture de toute la bibliothèque). */
    val mixing: StateFlow<Boolean> = _mixing.asStateFlow()

    /**
     * Lance un mix de toute la bibliothèque, mélangé, en remplaçant la file. Hors ligne, seulement avec les
     * titres téléchargés.
     */
    fun playMix() {
        if (_mixing.value) return
        _mixing.value = true
        viewModelScope.launch {
            try {
                val offline = !online.value
                val entries = runCatching { library.entries() }.getOrDefault(emptyList()) + localEntries() + savedEntries(fetch = !offline)
                val ready = if (offline) downloadStatus.value.filterValues { it.done }.keys + localTracks.value.map { it.id } else null
                val mix = withContext(Dispatchers.Default) { LibraryMix.build(entries, onlyIds = ready) }
                when {
                    mix.isEmpty() && offline -> toast("Hors ligne : télécharge des titres pour lancer un mix")
                    mix.isEmpty() -> toast("Ajoute des favoris ou une playlist pour lancer un mix")
                    else -> { playAll(mix); toast("Mix de ${mix.size} titres") }
                }
            } finally {
                _mixing.value = false
            }
        }
    }

    private fun localEntries() = localTracks.value.map { LibraryEntry(it, LibrarySource.LocalFile) }

    /**
     * Titres des albums et playlists YouTube Music enregistrés : demandés au catalogue (quatre à la fois),
     * gardés pour la session. Hors ligne, seuls ceux déjà connus.
     */
    private suspend fun savedEntries(fetch: Boolean): List<LibraryEntry> {
        val saved = runCatching { library.saved.first() }.getOrDefault(emptyList())
        if (saved.isEmpty()) return emptyList()
        val gate = Semaphore(4)
        return coroutineScope {
            saved.map { row ->
                async {
                    val page = collections[row.browseId] ?: if (!fetch) null else gate.withPermit {
                        withTimeoutOrNull(8_000) { runCatching { catalog.collection(row.browseId) }.getOrNull() }
                    }?.also { collections[row.browseId] = it }
                    page?.tracks.orEmpty().map { LibraryEntry(it, LibrarySource.Saved(row.title)) }
                }
            }.awaitAll().flatten()
        }
    }

    private val _search = MutableStateFlow(SearchUi())
    val search: StateFlow<SearchUi> = _search.asStateFlow()
    private var suggestJob: Job? = null
    private var searchJob: Job? = null

    fun setQuery(q: String) {
        _search.value = _search.value.copy(query = q, submitted = false)
        suggestJob?.cancel()
        if (q.isBlank()) { _search.value = SearchUi(filter = _search.value.filter); searchJob?.cancel(); return }
        suggestJob = viewModelScope.launch {
            delay(180)
            val s = runCatching { catalog.suggestions(q) }.getOrDefault(emptyList())
            if (_search.value.query == q) _search.value = _search.value.copy(suggestions = s)
        }
    }

    fun submitSearch(query: String = _search.value.query) {
        val q = query.trim()
        if (q.isEmpty()) return
        suggestJob?.cancel()
        _search.value = _search.value.copy(query = q, submitted = true, results = Load.Loading)
        runSearch()
    }

    fun setFilter(f: SearchFilter) {
        if (_search.value.filter == f && !_search.value.inSource) return
        _search.value = _search.value.copy(filter = f, inSource = false)
        if (_search.value.submitted) { _search.value = _search.value.copy(results = Load.Loading); runSearch() }
    }

    /** Cherche dans la source importée choisie (titres seulement). */
    fun searchInSource() {
        if (_search.value.inSource) return
        _search.value = _search.value.copy(inSource = true)
        if (_search.value.submitted) { _search.value = _search.value.copy(results = Load.Loading); runSearch() }
    }

    /** Source importée choisie dans les réglages, s'il y en a une. */
    val activeSource: StateFlow<SourceConfig?> = kotlinx.coroutines.flow.combine(settings, graph.sources.sources) { s, list ->
        list.firstOrNull { it.id == s.activeSource }
    }.stateIn(viewModelScope, SharingStarted.Eagerly, null)

    private fun runSearch() {
        searchJob?.cancel()
        val (q, f) = _search.value.let { it.query to it.filter }
        val source = activeSource.value?.takeIf { _search.value.inSource }
        if (source == null && _search.value.inSource) _search.value = _search.value.copy(inSource = false)
        searchJob = viewModelScope.launch {
            val r: Load<List<YtItem>> = if (source != null) {
                runCatching { graph.resolver.searchIn(source.id, q).map { SongItem(it) } }
                    .fold({ Load.Ready(it) }, { Load.Failed("La source « ${source.name} » ne répond pas. Réessaie plus tard.") })
            } else runCatching { catalog.search(q, f) }.fold({ Load.Ready(it) }, { Load.Failed(OFFLINE) })
            val now = _search.value
            if (now.query == q && now.filter == f && now.inSource == (source != null)) _search.value = now.copy(results = r)
        }
    }

    fun setFallbackToYouTube(on: Boolean) = viewModelScope.launch { graph.prefs.setFallbackToYouTube(on) }

    // --- Écouter ensemble ---

    private val _busy = MutableStateFlow<Busy>(Busy.Idle)
    val busy: StateFlow<Busy> = _busy.asStateFlow()

    fun share(kind: TransportKind) {
        if (_busy.value is Busy.Opening) return
        _busy.value = Busy.Opening
        viewModelScope.launch {
            _busy.value = runCatching { sessions.share(kind) }
                .fold({ Busy.Idle }, { Busy.Failed(it.message ?: "Impossible d'ouvrir la session") })
        }
    }

    fun join(info: JoinInfo) {
        if (_busy.value is Busy.Joining) return
        if (joinInfo.value?.sessionId == info.sessionId) return
        _busy.value = Busy.Joining(info.hostName)
        viewModelScope.launch {
            _busy.value = runCatching { sessions.join(info) }
                .fold({ toast("Tu écoutes avec ${info.hostName}"); Busy.Idle }, { Busy.Failed(it.message ?: "Impossible de rejoindre la session") })
        }
    }

    fun leave() = viewModelScope.launch { sessions.leave() }
    fun dismissBusy() { _busy.value = Busy.Idle }
    fun setListenHere(on: Boolean) = sessions.setListenHere(on)

    /** Lien reçu par un QR code, un lien `unison://` ou le partage d'une autre app. */
    fun handleIncoming(text: String): Boolean {
        when (val parsed = JoinInfo.inspect(text)) {
            is JoinInfo.Companion.Parsed.Ok -> return false // l'activité demande d'abord les autorisations
            JoinInfo.Companion.Parsed.Outdated -> { _busy.value = Busy.Failed("Cette session vient d'une ancienne version d'Unison. Mettez les deux téléphones à jour."); return true }
            JoinInfo.Companion.Parsed.Invalid -> Unit
        }
        val id = fr.lulu.unison.youtube.YtLinks.videoId(text) ?: return false
        viewModelScope.launch {
            val track = runCatching { catalog.track(id) }.getOrNull()
            if (track == null) toast("Lien non reconnu")
            else if (snapshot.value.anchor.item == null) send(Cmd.PlayTracks(listOf(track), 0))
            else addToQueue(track)
        }
        return true
    }

    // --- Réglages ---

    fun saveProfile(name: String, color: Int) = viewModelScope.launch { graph.prefs.saveProfile(name, color) }
    fun setQuality(q: Quality) = viewModelScope.launch { graph.prefs.setQuality(q) }

    // --- Compte YouTube (par microG), pour les titres réservés aux adultes ---

    val youtubeLogin: StateFlow<YouTubeLogin?> = graph.youtubeAccount.login

    private val _youtubeSignIn = MutableStateFlow<YouTubeSignIn>(YouTubeSignIn.Idle)
    val youtubeSignIn: StateFlow<YouTubeSignIn> = _youtubeSignIn.asStateFlow()

    fun microGInstalled() = MicroG.installed(getApplication())

    /** Compte choisi : microG donne l'adresse de connexion, que l'écran ouvre ensuite sans l'afficher. */
    fun startYouTubeSignIn(activity: Activity, account: Account) = viewModelScope.launch {
        _youtubeSignIn.value = YouTubeSignIn.Working
        _youtubeSignIn.value = try {
            YouTubeSignIn.OpenSession(account.name, MicroG.signInUrl(activity, account))
        } catch (e: CancellationException) {
            throw e
        } catch (e: OperationCanceledException) {
            YouTubeSignIn.Idle
        } catch (e: Exception) {
            Log.w("UnisonYouTube", "connexion par microG : ${e.javaClass.simpleName}")
            toast("Connexion impossible : ${e.message ?: "microG n'a pas répondu"}")
            YouTubeSignIn.Idle
        }
    }

    fun finishYouTubeSignIn(account: String, cookie: String?) = viewModelScope.launch {
        _youtubeSignIn.value = YouTubeSignIn.Idle
        if (!MicroG.isSignedIn(cookie)) {
            toast("YouTube n'a pas ouvert la session, réessaie")
            return@launch
        }
        graph.youtubeAccount.save(YouTubeLogin(account, cookie!!, System.currentTimeMillis()))
        toast("Compte YouTube connecté")
    }

    fun signOutYouTube() = viewModelScope.launch {
        graph.youtubeAccount.clear()
        withContext(Dispatchers.Main) { runCatching { android.webkit.CookieManager.getInstance().removeAllCookies(null) } }
        toast("Compte YouTube déconnecté")
    }
    fun setCacheMb(mb: Int) = viewModelScope.launch { graph.prefs.setCacheMb(mb) }
    fun setNormalize(on: Boolean) = viewModelScope.launch { graph.prefs.setNormalize(on) }
    fun setAnimatedBackground(on: Boolean) = viewModelScope.launch { graph.prefs.setAnimatedBackground(on) }
    fun setBassBoost(on: Boolean) = viewModelScope.launch { graph.prefs.setBassBoost(on) }
    fun setBassLevel(level: Int) = viewModelScope.launch { graph.prefs.setBassLevel(level) }
    fun setReduceMotion(on: Boolean) = viewModelScope.launch { graph.prefs.setReduceMotion(on) }

    // --- Sources audio ---

    /** Sources importées (aucune par défaut). */
    val sources: StateFlow<List<SourceConfig>> = graph.sources.sources

    /** Choisit d'où vient le son : [SourceIds.YOUTUBE], [SourceIds.SAAVN] ou une source importée. */
    fun setActiveSource(id: String) = viewModelScope.launch {
        if (id != SourceIds.YOUTUBE && id != SourceIds.SAAVN && graph.sources.get(id) == null) return@launch
        graph.prefs.setActiveSource(id)
    }

    /** Retire la source ; si c'était celle choisie, YouTube Music reprend la main. */
    fun removeSource(id: String) = viewModelScope.launch {
        val name = graph.sources.get(id)?.name ?: return@launch
        if (settings.value.activeSource == id) graph.prefs.setActiveSource(SourceIds.YOUTUBE)
        graph.sourceHub.remove(id)
        _sourceHealth.value -= id
        toast("Source « $name » retirée")
    }

    fun setSourceQuality(id: String, value: String) = graph.sourceHub.setQuality(id, value)

    private val _sourceHealth = MutableStateFlow<Map<String, SourceHealth>>(emptyMap())
    /** Dernier test de santé de chaque source importée. */
    val sourceHealth: StateFlow<Map<String, SourceHealth>> = _sourceHealth.asStateFlow()

    /** Teste JioSaavn et toutes les sources importées (à l'ouverture des réglages). */
    fun refreshSourceHealth() {
        viewModelScope.launch { _sourceHealth.value += SourceIds.SAAVN to graph.saavn.health() }
        sources.value.forEach { s ->
            viewModelScope.launch { _sourceHealth.value += s.id to graph.sourceHub.health(s.id) }
        }
    }

    private val _addSource = MutableStateFlow<AddSourceUi>(AddSourceUi.Idle)
    /** Ajout d'une source : saisie de l'adresse, vérification, puis confirmation. */
    val addSource: StateFlow<AddSourceUi> = _addSource.asStateFlow()
    private var inspectJob: Job? = null

    fun startAddSource() { _addSource.value = AddSourceUi.Entering() }

    /** Lit le manifest à [url] et fait le test de santé ; rien n'est enregistré avant confirmation. */
    fun inspectSource(url: String) {
        inspectJob?.cancel()
        _addSource.value = AddSourceUi.Checking(url)
        inspectJob = viewModelScope.launch {
            _addSource.value = when (val r = graph.sourceHub.inspect(url)) {
                is ManifestSource.Companion.InspectResult.Ready -> AddSourceUi.Confirm(url, r.inspection)
                is ManifestSource.Companion.InspectResult.Refused -> AddSourceUi.Entering(url, r.reason)
            }
        }
    }

    /** Enregistre la source vérifiée et la choisit comme source des flux. */
    fun confirmSource() {
        val c = (_addSource.value as? AddSourceUi.Confirm)?.inspection ?: return
        if (c.health != SourceHealth.Ok) return
        graph.sourceHub.add(c.config)
        _sourceHealth.value += c.config.id to c.health
        viewModelScope.launch { graph.prefs.setActiveSource(c.config.id) }
        _addSource.value = AddSourceUi.Idle
        toast("Source « ${c.config.name} » ajoutée")
    }

    fun dismissAddSource() { inspectJob?.cancel(); _addSource.value = AddSourceUi.Idle }

    // En dernier : tous les champs ci-dessus doivent exister avant le premier chargement.
    init {
        if (!BuildConfig.DEBUG) { updates.clean(); updates.check() }
        loadHome()
        // Titres enregistrés avec « 1,8 M lectures » pour artiste : réparés une fois en ligne.
        viewModelScope.launch {
            online.first { it }
            delay(3_000)
            runCatching {
                library.repairArtists(YtParser::isCount) { id ->
                    withTimeoutOrNull(6_000) { runCatching { catalog.track(id) }.getOrNull() }
                }
            }
        }
        // Le fil des artistes suivis se recharge quand la liste change (abonnement, import).
        viewModelScope.launch {
            subscriptions.ids.drop(1).collectLatest { delay(800); loadArtistFeed() }
        }
    }

    private companion object {
        const val OFFLINE = "Vérifie ta connexion, puis réessaie."
        /** « Pour toi » est recalculé au plus deux fois par jour : les radios bougent peu d'une heure à l'autre. */
        const val FOR_YOU_TTL_MS = 12 * 3_600_000L
    }
}

/** Connexion du compte YouTube en cours. */
sealed interface YouTubeSignIn {
    data object Idle : YouTubeSignIn
    /** microG prépare la connexion (et demande peut-être l'accord de l'utilisateur). */
    data object Working : YouTubeSignIn
    /** L'adresse à usage unique est prête : on l'ouvre pour récupérer la session YouTube. */
    data class OpenSession(val account: String, val url: String) : YouTubeSignIn
}

private fun titles(n: Int) = if (n == 1) "1 titre" else "$n titres"
