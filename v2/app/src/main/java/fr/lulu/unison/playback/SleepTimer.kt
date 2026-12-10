package fr.lulu.unison.playback

import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow

/** Minuteur armé : [endsAtMs] est l'heure d'arrêt (horloge du téléphone), ou null pour « à la fin du titre en cours ». */
data class SleepState(val endsAtMs: Long?)

/**
 * Minuteur de sommeil, sans effet de bord : le lecteur l'interroge à chaque tick pour savoir quel volume appliquer
 * (le son baisse doucement sur les dernières secondes) et s'il faut arrêter la musique.
 *
 * Il ne sert qu'en écoute seul : à plusieurs, une pause concerne tout le monde (voir [PlaybackController]).
 */
class SleepTimer(private val now: () -> Long = System::currentTimeMillis) {
    private val _state = MutableStateFlow<SleepState?>(null)
    val state: StateFlow<SleepState?> = _state.asStateFlow()

    /** Arrête la musique dans [minutes] minutes (remplace un minuteur déjà armé). */
    fun startIn(minutes: Int) {
        _state.value = SleepState(now() + minutes.coerceIn(1, MAX_MIN) * 60_000L)
    }

    /** Arrête la musique quand le titre en cours se termine. */
    fun startAtTrackEnd() {
        _state.value = SleepState(null)
    }

    fun cancel() {
        _state.value = null
    }

    /**
     * Multiplicateur de volume, de 1 (plein) à 0 : il descend en ligne droite sur les [FADE_MS] qui précèdent l'arrêt.
     * Toujours 1 pour « à la fin du titre » (le titre se termine naturellement) ou sans minuteur.
     */
    fun gain(): Float {
        val end = _state.value?.endsAtMs ?: return 1f
        val left = end - now()
        return if (left >= FADE_MS) 1f else (left.coerceAtLeast(0) / FADE_MS.toFloat())
    }

    /** L'heure d'arrêt est passée. */
    fun due(): Boolean = _state.value?.endsAtMs?.let { now() >= it } ?: false

    /**
     * Un titre vient de se terminer : vrai (et le minuteur se désarme) s'il était réglé sur « à la fin du titre ».
     * Un minuteur à durée n'est pas concerné.
     */
    fun trackEnded(): Boolean {
        val s = _state.value ?: return false
        if (s.endsAtMs != null) return false
        _state.value = null
        return true
    }

    /** Temps restant avant l'arrêt, ou null (pas de minuteur, ou « à la fin du titre »). */
    fun remainingMs(): Long? = _state.value?.endsAtMs?.let { (it - now()).coerceAtLeast(0) }

    companion object {
        const val FADE_MS = 15_000L
        /** Durée maximale d'un minuteur : 12 heures. */
        const val MAX_MIN = 720
        val PRESETS_MIN = listOf(5, 15, 30, 45, 60)
    }
}
