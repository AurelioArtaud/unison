package fr.lulu.unison.data

import android.content.Context
import android.os.Build
import androidx.datastore.preferences.core.booleanPreferencesKey
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.intPreferencesKey
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.core.stringSetPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import fr.lulu.unison.source.SourceIds
import fr.lulu.unison.youtube.Quality
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.flowOn
import java.util.UUID

data class Profile(val deviceId: String, val name: String, val color: Int)

data class Settings(
    val quality: Quality = Quality.HIGH,
    val cacheMb: Int = 512,
    val normalizeVolume: Boolean = true,
    val animatedBackground: Boolean = true,
    /** Les téléchargements attendent le Wi-Fi (ou un réseau non facturé). */
    val downloadWifiOnly: Boolean = true,
    /** La radio automatique glisse des titres des artistes suivis. */
    val preferMyArtists: Boolean = true,
    /** Renfort des graves, propre à ce téléphone (jamais partagé en session). */
    val bassBoostOn: Boolean = false,
    /** Niveau du renfort, 1 à 5, gardé quand on le coupe. */
    val bassLevel: Int = 3,
    /** Source des flux : [SourceIds.YOUTUBE] (par défaut) ou l'identifiant d'une source importée. */
    val activeSource: String = SourceIds.YOUTUBE,
    /** Un titre absent de la source choisie (ou une source en panne) se lit sur YouTube Music. */
    val fallbackToYouTube: Boolean = true,
    /** Réduire les animations du lecteur : pochette, barre, paroles et reflets passent sans transition. */
    val reduceMotion: Boolean = false,
    /** Dossiers du téléphone dont la musique apparaît dans « Mes fichiers » (« Music/ », « Download/Rap/ »…). */
    val localFolders: Set<String> = emptySet(),
    /** Compléter la pochette, l'artiste ou l'album qui manquent à un fichier d'après YouTube Music. */
    val enrichLocal: Boolean = true,
) {
    /** Niveau appliqué : 0 quand le renfort est coupé. */
    val bassBoost: Int get() = if (bassBoostOn) bassLevel.coerceIn(1, 5) else 0
}

private val Context.store by preferencesDataStore("profile")

/** Profil (nom et couleur vus par les autres) et réglages de l'app. */
class Prefs(private val context: Context) {
    /** Ancien emplacement de l'identifiant : effacé à la première occasion (il partait avec les sauvegardes). */
    private val kId = stringPreferencesKey("device_id")

    /**
     * Identifiant de ce téléphone dans les sessions. Gardé hors de la sauvegarde Android : deux téléphones
     * restaurés depuis la même sauvegarde ne doivent pas se présenter sous la même identité.
     */
    val deviceId: String by lazy {
        val file = File(context.noBackupFilesDir, "device_id")
        runCatching { file.readText().trim() }.getOrNull()?.takeIf { it.isNotEmpty() }
            ?: UUID.randomUUID().toString().take(12).also { id -> runCatching { file.writeText(id) } }
    }
    private val kName = stringPreferencesKey("name")
    private val kColor = intPreferencesKey("color")
    private val kQuality = stringPreferencesKey("quality")
    private val kCacheMb = intPreferencesKey("cache_mb")
    private val kNormalize = booleanPreferencesKey("normalize")
    private val kAnimated = booleanPreferencesKey("animated_bg")
    private val kWifiOnly = booleanPreferencesKey("download_wifi_only")
    private val kMyArtists = booleanPreferencesKey("prefer_my_artists")
    private val kBassOn = booleanPreferencesKey("bass_boost_on")
    private val kBassLevel = intPreferencesKey("bass_boost_level")
    private val kSource = stringPreferencesKey("active_source")
    private val kFallback = booleanPreferencesKey("fallback_youtube")
    private val kReduceMotion = booleanPreferencesKey("reduce_motion")
    private val kLocalFolders = stringSetPreferencesKey("local_folders")
    private val kEnrichLocal = booleanPreferencesKey("enrich_local")
    private val kWrappedSeen = stringSetPreferencesKey("wrapped_seen")
    private val kDevMode = booleanPreferencesKey("dev_mode")
    private val kDevNoMin = booleanPreferencesKey("dev_wrapped_no_min")

    val profile: Flow<Profile> = context.store.data.map { p ->
        Profile(deviceId, p[kName]?.ifBlank { null } ?: defaultName(), p[kColor] ?: AvatarColors[5])
    }.flowOn(Dispatchers.IO)

    val settings: Flow<Settings> = context.store.data.map { p ->
        Settings(
            quality = runCatching { Quality.valueOf(p[kQuality] ?: "") }.getOrDefault(Quality.HIGH),
            cacheMb = p[kCacheMb] ?: 512,
            normalizeVolume = p[kNormalize] ?: true,
            animatedBackground = p[kAnimated] ?: true,
            downloadWifiOnly = p[kWifiOnly] ?: true,
            preferMyArtists = p[kMyArtists] ?: true,
            bassBoostOn = p[kBassOn] ?: false,
            bassLevel = (p[kBassLevel] ?: 3).coerceIn(1, 5),
            activeSource = p[kSource]?.ifBlank { null } ?: SourceIds.YOUTUBE,
            fallbackToYouTube = p[kFallback] ?: true,
            reduceMotion = p[kReduceMotion] ?: false,
            localFolders = p[kLocalFolders] ?: emptySet(),
            enrichLocal = p[kEnrichLocal] ?: true,
        )
    }

    /** Wrapped déjà ouverts (clés de période) : ceux qui n'y sont pas sont annoncés sur l'accueil. */
    val wrappedSeen: Flow<Set<String>> = context.store.data.map { it[kWrappedSeen] ?: emptySet() }

    suspend fun resetWrappedSeen() { context.store.edit { it.remove(kWrappedSeen) } }

    /** Menu développeur, débloqué en appuyant plusieurs fois sur le numéro de version. */
    val devMode: Flow<Boolean> = context.store.data.map { it[kDevMode] ?: false }
    suspend fun setDevMode(on: Boolean) { context.store.edit { it[kDevMode] = on; if (!on) it.remove(kDevNoMin) } }

    /** Développeur : un Wrapped s'ouvre même sans le minimum d'écoutes. */
    val devWrappedNoMin: Flow<Boolean> = context.store.data.map { it[kDevNoMin] ?: false }
    suspend fun setDevWrappedNoMin(on: Boolean) { context.store.edit { it[kDevNoMin] = on } }

    suspend fun markWrappedSeen(key: String) { context.store.edit { it[kWrappedSeen] = (it[kWrappedSeen] ?: emptySet()) + key } }

    /** Profil avec l'identifiant de ce téléphone. */
    suspend fun current(): Profile {
        context.store.edit { if (it.contains(kId)) it.remove(kId) }
        return profile.first()
    }

    suspend fun saveProfile(name: String, color: Int) {
        context.store.edit {
            it[kName] = name.trim().take(24)
            it[kColor] = color
        }
    }

    suspend fun setQuality(q: Quality) { context.store.edit { it[kQuality] = q.name } }
    suspend fun setCacheMb(mb: Int) { context.store.edit { it[kCacheMb] = mb } }
    suspend fun setNormalize(on: Boolean) { context.store.edit { it[kNormalize] = on } }
    suspend fun setAnimatedBackground(on: Boolean) { context.store.edit { it[kAnimated] = on } }
    suspend fun setDownloadWifiOnly(on: Boolean) { context.store.edit { it[kWifiOnly] = on } }
    suspend fun setPreferMyArtists(on: Boolean) { context.store.edit { it[kMyArtists] = on } }
    suspend fun setBassBoost(on: Boolean) { context.store.edit { it[kBassOn] = on } }
    suspend fun setBassLevel(level: Int) { context.store.edit { it[kBassLevel] = level.coerceIn(1, 5); it[kBassOn] = true } }
    suspend fun setActiveSource(id: String) { context.store.edit { it[kSource] = id } }
    suspend fun setFallbackToYouTube(on: Boolean) { context.store.edit { it[kFallback] = on } }
    suspend fun setReduceMotion(on: Boolean) { context.store.edit { it[kReduceMotion] = on } }
    suspend fun setLocalFolders(folders: Set<String>) { context.store.edit { it[kLocalFolders] = folders } }
    suspend fun setEnrichLocal(on: Boolean) { context.store.edit { it[kEnrichLocal] = on } }

    private fun defaultName(): String = Build.MODEL?.take(24)?.ifBlank { null } ?: "Mon téléphone"
}

/** Palette des avatars (ARGB). */
val AvatarColors = listOf(
    0xFFFF5E8A.toInt(), // rose
    0xFFFF9F43.toInt(), // orange
    0xFFFFD93D.toInt(), // jaune
    0xFF4CD9A0.toInt(), // menthe
    0xFF3EC5FF.toInt(), // ciel
    0xFF7C6CFF.toInt(), // indigo
    0xFFC86BFF.toInt(), // lilas
    0xFFFFFFFF.toInt(), // blanc
)
