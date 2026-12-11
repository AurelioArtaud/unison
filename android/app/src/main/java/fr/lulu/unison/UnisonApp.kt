package fr.lulu.unison

import android.app.Application
import coil3.ImageLoader
import coil3.PlatformContext
import coil3.SingletonImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import coil3.request.crossfade
import fr.lulu.unison.data.Prefs
import fr.lulu.unison.data.Settings
import androidx.media3.database.StandaloneDatabaseProvider
import fr.lulu.unison.artists.Subscriptions
import fr.lulu.unison.importer.Importer
import fr.lulu.unison.library.Library
import fr.lulu.unison.library.LocalMusic
import fr.lulu.unison.library.readAudioTags
import fr.lulu.unison.library.NowPlayingContext
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.offline.Connectivity
import fr.lulu.unison.offline.Downloads
import fr.lulu.unison.lyrics.LyricsRepository
import fr.lulu.unison.playback.AutoQueue
import fr.lulu.unison.playback.PlaybackController
import fr.lulu.unison.session.SessionManager
import fr.lulu.unison.source.ImportedSource
import fr.lulu.unison.source.ResolverSettings
import fr.lulu.unison.source.SaavnSource
import fr.lulu.unison.source.SourceHub
import fr.lulu.unison.source.SourceIds
import fr.lulu.unison.source.SourcePolicy
import fr.lulu.unison.source.SourceRepository
import fr.lulu.unison.source.StreamGuard
import fr.lulu.unison.source.SourceResolver
import fr.lulu.unison.source.YouTubeSource
import fr.lulu.unison.ui.kawarp.KawarpBlur
import fr.lulu.unison.account.Account
import fr.lulu.unison.sync.PcSync
import fr.lulu.unison.update.UpdateManager
import fr.lulu.unison.wrapped.WrappedLog
import fr.lulu.unison.youtube.HomeCache
import fr.lulu.unison.youtube.SectionsCache
import fr.lulu.unison.youtube.TrackListCache
import fr.lulu.unison.youtube.MusicCatalog
import fr.lulu.unison.youtube.YouTubeCatalog
import fr.lulu.unison.youtube.YouTubeAccountStore
import fr.lulu.unison.youtube.YouTubeEngine
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.distinctUntilChangedBy
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.OkHttpClient
import java.io.File
import java.util.Locale
import java.util.concurrent.TimeUnit

class AppGraph(app: Application) {
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)
    val http: OkHttpClient = OkHttpClient.Builder()
        .connectTimeout(10, TimeUnit.SECONDS)
        .readTimeout(20, TimeUnit.SECONDS)
        .build()
    val prefs = Prefs(app)
    /** Compte Unison, pour retrouver sa bibliothèque d'un appareil à l'autre. */
    val account = Account(File(app.noBackupFilesDir, "account.json"), http)
    val settings: StateFlow<Settings> = prefs.settings.stateIn(scope, SharingStarted.Eagerly, Settings())
    /** Compte YouTube connecté par microG, pour les titres réservés aux adultes. Hors des sauvegardes. */
    val youtubeAccount = YouTubeAccountStore(File(app.noBackupFilesDir, "youtube-account.json"))
    val youtube = YouTubeEngine(
        okHttp = http,
        region = Locale.getDefault().country.ifBlank { "FR" },
        language = Locale.getDefault().language.ifBlank { "fr" },
        quality = { settings.value.quality },
        cacheDir = File(app.cacheDir, "innertube"),
        signedInCookie = { youtubeAccount.login.value?.cookie },
    )
    val catalog: MusicCatalog = YouTubeCatalog(youtube)
    val homeCache = HomeCache(File(app.cacheDir, "home.json"))
    val forYouCache = TrackListCache(File(app.cacheDir, "for-you.json"))
    val discoverCache = SectionsCache(File(app.cacheDir, "discover.json"))
    /** Sources importées par l'utilisateur (aucune par défaut). */
    val sources = SourceRepository(File(app.filesDir, "sources.json"))
    /** Garde des flux des sources importées, posée sur le client HTTP du lecteur et des téléchargements. */
    private val streamGuard = StreamGuard()
    private val sourcePolicy = SourcePolicy(debugLocal = BuildConfig.DEBUG)
    private val userAgent = "Unison/${BuildConfig.VERSION_NAME}"
    val sourceHub = SourceHub(sources, sourcePolicy, http, streamGuard, userAgent)
    /** JioSaavn intégrée à l'app, en complément de YouTube Music. */
    val saavn = SaavnSource(http, sourcePolicy, userAgent)
    private val mediaHttp: OkHttpClient = http.newBuilder().addNetworkInterceptor(streamGuard.interceptor).build()
    /** Fichiers audio du téléphone ajoutés par l'utilisateur. */
    val localMusic = LocalMusic(File(app.filesDir, "local"), ::readAudioTags)
    /** Résolution des flux : YouTube Music, ou la source choisie dans les réglages. */
    val resolver = SourceResolver(
        youtube = YouTubeSource(youtube, catalog),
        imported = { id ->
            when (id) {
                SourceIds.SAAVN -> ImportedSource(saavn, allowDownloads = true)
                else -> sourceHub.source(id)?.let { ImportedSource(it, it.config.allowDownloads) }
            }
        },
        settings = { settings.value.let { ResolverSettings(it.activeSource, it.fallbackToYouTube) } },
        shared = { sessions.snapshot.value.shared },
        localFile = localMusic::file,
    )
    val library = Library(app)
    /** Chaque écoute, datée : la matière des Wrapped (mensuels et annuel). */
    val wrapped = WrappedLog(app, prefs.deviceId)
    /** Synchro des écoutes avec l'application Unison d'un ordinateur, sur le réseau local. */
    val pcSync = PcSync(scope, File(app.noBackupFilesDir, "pc-sync.json"), library, wrapped, prefs.deviceId) { prefs.current().name }
    /** D'où vient la file en cours (playlist, album…), pour l'historique et l'accueil. */
    val nowPlaying = NowPlayingContext(File(app.noBackupFilesDir, "now-playing.json"))
    val lyrics = LyricsRepository(http, File(app.filesDir, "offline/lyrics"))
    val sessions = SessionManager(app, prefs)
    /** Base partagée par le cache de lecture et celui des téléchargements. */
    private val mediaDb = StandaloneDatabaseProvider(app)
    val connectivity = Connectivity(app)
    val downloads = Downloads(app, mediaHttp, resolver, library, lyrics, prefs, mediaDb, scope)
    val playback = PlaybackController(app, sessions, resolver, prefs, mediaHttp, mediaDb, downloads, connectivity, localMusic)
    val updates = UpdateManager(app, http)
    val subscriptions = Subscriptions(library, catalog, scope)
    val importer = Importer(app, library, catalog, scope, followArtists = subscriptions::importArtists)
    private val autoQueue = AutoQueue(sessions, catalog, scope, subscriptions) { settings.value.preferMyArtists }

    fun start() {
        // Fond par défaut de l'écran, calculé ici plutôt que pendant la première image.
        scope.launch(Dispatchers.Default) { KawarpBlur.placeholderBitmap }
        // Lecteur YouTube préparé en tâche de fond, après la première image : le premier titre part plus vite.
        scope.launch {
            delay(WARM_UP_DELAY_MS)
            connectivity.online.first { it }
            youtube.warmUp()
        }
        downloads.start()
        playback.start()
        autoQueue.start()
        // Historique : chaque titre réellement lancé sur ce téléphone. Un titre sauté aussitôt (illisible), ou
        // jamais chargé (hors ligne et pas téléchargé), n'y entre pas.
        scope.launch {
            sessions.snapshot.map { it.anchor.item }.distinctUntilChangedBy { it?.uid }.collectLatest { item ->
                // Un titre de blind test n'est pas une écoute : il n'entre ni dans l'historique ni dans le Wrapped.
                if (item == null || item.addedBy == fr.lulu.unison.session.BlindLogic.BLIND_ADDER) return@collectLatest
                val startedAt = System.currentTimeMillis()
                delay(HISTORY_DELAY_MS)
                val loaded = playback.state.value.loadedUid == item.uid
                if (loaded && sessions.listenHere.value) scope.launch(Dispatchers.IO) {
                    // Rattaché à la playlist ou à l'album d'où la file a été lancée ; la radio n'est rattachée à rien.
                    val radio = item.addedBy == QueueItem.AUTO
                    library.recordPlay(item.track, if (radio) null else nowPlaying.contextOf(item.track.id), radio)
                }
                // Wrapped : un titre sauté après quelques secondes n'est pas une écoute, il ne gonfle ni les comptes ni les tops.
                val needed = WRAPPED_MIN_LISTEN_MS.coerceAtMost((item.track.durationMs / 2).coerceAtLeast(HISTORY_DELAY_MS))
                delay((needed - HISTORY_DELAY_MS).coerceAtLeast(0))
                if (playback.state.value.loadedUid == item.uid && sessions.listenHere.value) {
                    withContext(Dispatchers.IO) { runCatching { wrapped.record(item.track, startedAt) } }
                }
            }
        }
    }

    private companion object {
        /** Temps passé sur un titre avant qu'il compte comme écouté. */
        const val HISTORY_DELAY_MS = 2_000L
        const val WARM_UP_DELAY_MS = 1_500L
        /** Temps passé sur un titre avant qu'il compte pour le Wrapped (la moitié d'un titre court). */
        const val WRAPPED_MIN_LISTEN_MS = 30_000L
    }
}

class UnisonApp : Application(), SingletonImageLoader.Factory {
    lateinit var graph: AppGraph
        private set

    override fun onCreate() {
        super.onCreate()
        graph = AppGraph(this)
        graph.start()
    }

    /**
     * Chargeur d'images de toute l'app : les pochettes apparaissent en fondu (pas pour une image déjà en
     * mémoire), et passent par le même client HTTP que le reste.
     */
    override fun newImageLoader(context: PlatformContext): ImageLoader = ImageLoader.Builder(context)
        .crossfade(COVER_FADE_MS)
        .components { add(OkHttpNetworkFetcherFactory(callFactory = { graph.http })) }
        .build()

    private companion object {
        const val COVER_FADE_MS = 180
    }
}
