package fr.lulu.unison.account

import fr.lulu.unison.model.Track
import kotlin.math.abs

/**
 * Reprise de lecture : chaque appareil dit au compte ce qu'il joue, et les autres proposent de le reprendre.
 * Mêmes règles que `resume.rs` dans l'app PC.
 */
object Resume {
    /** Pendant la lecture, la position est redonnée à ce rythme. */
    private const val EVERY_MS = 15_000L
    /** Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite. */
    const val JUMP_MS = 5_000L
    /** Au-delà, un appareil qui se disait en lecture ne donne plus de nouvelles : sa position n'avance plus. */
    private const val LIVE_MS = 40_000L
    /** Une écoute plus ancienne n'est plus proposée. */
    private const val OFFER_FOR_MS = 12 * 3_600_000L

    /** Ce que joue cet appareil à un instant donné. */
    data class Playing(val track: Track, val positionMs: Long, val playing: Boolean)

    /**
     * Décide quand envoyer son état. Un appareil qui n'a rien joué depuis son lancement n'envoie rien : il
     * écraserait ce qu'un autre est en train d'écouter.
     */
    class Publisher {
        private var last: Pair<Playing, Long>? = null

        fun due(now: Playing, at: Long): Boolean {
            val (sent, sentAt) = last ?: return now.playing
            val expected = sent.positionMs + if (sent.playing) at - sentAt else 0
            val changed = sent.track.id != now.track.id || sent.playing != now.playing || abs(now.positionMs - expected) > JUMP_MS
            return changed || (now.playing && at - sentAt >= EVERY_MS)
        }

        fun sent(now: Playing, at: Long) { last = now to at }
    }

    /** L'état enregistré sur le compte. */
    data class Remote(val device: String, val deviceName: String, val track: Track, val positionMs: Long, val playing: Boolean, val changedAt: Long)

    /** Une écoute à reprendre ; [live] si l'autre appareil est en train de jouer. */
    data class Offer(val device: String, val track: Track, val positionMs: Long, val deviceName: String, val live: Boolean)

    /** Ce qu'on peut proposer à l'appareil [me], ou null. */
    fun offer(r: Remote, me: String, at: Long): Offer? {
        val age = (at - r.changedAt).coerceAtLeast(0)
        // A file on the other device's storage ("local:…") cannot be played here.
        if (r.device == me || r.track.id.isEmpty() || fr.lulu.unison.library.LocalTrackId.isLocal(r.track.id) || age > OFFER_FOR_MS) return null
        val live = r.playing && age <= LIVE_MS
        val position = r.positionMs + if (live) age else 0
        // Presque fini : rien à reprendre.
        if (r.track.durationMs > 0 && position >= r.track.durationMs - JUMP_MS) return null
        return Offer(r.device, r.track, position.coerceAtLeast(0), r.deviceName, live)
    }
}
