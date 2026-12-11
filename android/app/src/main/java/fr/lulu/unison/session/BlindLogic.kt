package fr.lulu.unison.session

import fr.lulu.unison.model.BlindConfig
import fr.lulu.unison.model.BlindGame
import fr.lulu.unison.model.BlindGuess
import fr.lulu.unison.model.BlindPhase
import fr.lulu.unison.model.BlindRound
import fr.lulu.unison.model.BlindScore
import fr.lulu.unison.model.Member
import fr.lulu.unison.model.PlayAnchor
import fr.lulu.unison.model.QueueItem
import fr.lulu.unison.model.SessionSnapshot
import fr.lulu.unison.model.Track
import kotlin.math.roundToInt

/**
 * Règles du blind test, sans effet de bord (comme [SessionLogic], qui lui délègue) : l'hôte applique les commandes
 * à l'état de la session, fait avancer les phases avec [tick] et diffuse le résultat.
 *
 * Une manche : compte à rebours, extrait (les joueurs choisissent parmi quelques propositions), révélation
 * pendant que la musique continue, puis la manche suivante. Plus on répond vite, plus on marque.
 */
class BlindLogic(
    private val now: () -> Long,
    private val newUid: () -> String,
    /** Entier au hasard dans [0, n). */
    private val random: (Int) -> Int,
) {
    /** Lance une partie avec des titres tirés de [tracks]. Sans effet s'il y en a trop peu pour jouer. */
    fun start(s: SessionSnapshot, tracks: List<Track>, config: BlindConfig): SessionSnapshot {
        val pool = tracks.filter { it.title.isNotBlank() }.distinctBy(::key).take(MAX_POOL)
        if (pool.size < MIN_TRACKS) return s
        val picked = shuffle(pool).take(config.rounds.coerceIn(1, pool.size))
        val rounds = picked.map { round(it, pool, config) }
        val startAt = now() + FIRST_DELAY_MS
        val game = BlindGame(
            config = config,
            rounds = rounds,
            roundStartMs = startAt,
            deadlineMs = startAt + config.clipMs,
            scores = withMembers(emptyList(), s.members),
            resume = s.anchor.item?.let { s.anchor.copy(positionMs = s.anchor.positionAt(now()), hostTimeMs = now(), playing = false) },
        )
        return s.copy(blind = game, anchor = anchorFor(rounds.first(), startAt), version = s.version + 1)
    }

    /** Réponse de [by] à la manche [round]. La première réponse compte ; elle est ignorée hors de la phase de jeu. */
    fun answer(s: SessionSnapshot, by: String, round: Int, choice: Int): SessionSnapshot {
        val g = s.blind ?: return s
        val r = g.current ?: return s
        val t = now()
        if (g.phase != BlindPhase.GUESS || round != g.round) return s
        if (t < g.roundStartMs || t >= g.deadlineMs) return s
        if (choice !in r.choices.indices || g.guessOf(by) != null || s.member(by) == null) return s
        val withGuess = s.copy(blind = g.copy(guesses = g.guesses + BlindGuess(by, choice, t - g.roundStartMs)), version = s.version + 1)
        return if (allAnswered(withGuess)) reveal(withGuess) else withGuess
    }

    /** À appeler souvent : fait passer la partie à la phase suivante quand l'heure est venue. */
    fun tick(s: SessionSnapshot): SessionSnapshot {
        val g = s.blind ?: return s
        val t = now()
        return when (g.phase) {
            BlindPhase.GUESS -> when {
                t >= g.deadlineMs || (t >= g.roundStartMs && allAnswered(s)) -> reveal(s)
                // L'extrait ne démarre qu'au début de la manche : pendant le compte à rebours le titre se charge, en pause.
                t >= g.roundStartMs && !s.anchor.playing -> s.copy(anchor = s.anchor.copy(hostTimeMs = g.roundStartMs, playing = true), version = s.version + 1)
                else -> s
            }
            BlindPhase.REVEAL -> if (t >= g.deadlineMs) next(s) else s
            BlindPhase.DONE -> s
        }
    }

    /** Le titre [uid] est illisible : la manche est sautée, sans point pour personne. */
    fun failed(s: SessionSnapshot, uid: String): SessionSnapshot {
        val g = s.blind ?: return s
        return if (g.phase == BlindPhase.GUESS && s.anchor.item?.uid == uid) next(s) else s
    }

    /** Termine la partie (classement vu, ou abandon) : la session reprend sa file. */
    fun end(s: SessionSnapshot): SessionSnapshot =
        if (s.blind == null) s else s.copy(blind = null, anchor = s.blind.resume ?: PlayAnchor(), version = s.version + 1)

    private fun allAnswered(s: SessionSnapshot): Boolean {
        val g = s.blind ?: return false
        return s.members.isNotEmpty() && s.members.all { g.guessOf(it.id) != null }
    }

    private fun reveal(s: SessionSnapshot): SessionSnapshot {
        val g = s.blind ?: return s
        val r = g.current ?: return s
        val scored = g.guesses.map { if (it.choice == r.correct) it.copy(points = points(it.elapsedMs, g.config.clipMs)) else it }
        val scores = withMembers(g.scores, s.members).map { sc ->
            val won = scored.firstOrNull { it.memberId == sc.memberId && it.choice == r.correct }
            if (won == null) sc.copy(history = sc.history + false)
            else sc.copy(points = sc.points + won.points, correct = sc.correct + 1, correctTimeMs = sc.correctTimeMs + won.elapsedMs, history = sc.history + true)
        }
        val game = g.copy(phase = BlindPhase.REVEAL, deadlineMs = now() + REVEAL_MS, guesses = scored, scores = scores)
        return s.copy(blind = game, version = s.version + 1)
    }

    private fun next(s: SessionSnapshot): SessionSnapshot {
        val g = s.blind ?: return s
        val scores = withMembers(g.scores, s.members)
        if (g.isLast) {
            return s.copy(
                blind = g.copy(phase = BlindPhase.DONE, deadlineMs = 0, scores = scores),
                anchor = PlayAnchor(),
                version = s.version + 1,
            )
        }
        val i = g.round + 1
        val startAt = now() + BETWEEN_DELAY_MS
        val game = g.copy(
            round = i,
            phase = BlindPhase.GUESS,
            roundStartMs = startAt,
            deadlineMs = startAt + g.config.clipMs,
            guesses = emptyList(),
            scores = scores,
        )
        return s.copy(blind = game, anchor = anchorFor(g.rounds[i], startAt), version = s.version + 1)
    }

    private fun anchorFor(r: BlindRound, startAt: Long) =
        PlayAnchor(QueueItem(newUid(), r.track, BLIND_ADDER), r.offsetMs, startAt, playing = false)

    /** Ajoute au tableau les membres qui n'y figurent pas encore (arrivés en cours de partie). */
    private fun withMembers(scores: List<BlindScore>, members: List<Member>): List<BlindScore> =
        scores + members.filter { m -> scores.none { it.memberId == m.id } }.map { BlindScore(it.id, it.name, it.color) }

    private fun round(track: Track, pool: List<Track>, config: BlindConfig): BlindRound {
        // Des propositions d'autres artistes d'abord : elles se confondent moins avec la bonne.
        val (sameArtist, others) = shuffle(pool.filter { key(it) != key(track) }).partition { it.artist.equals(track.artist, ignoreCase = true) }
        val choices = (others + sameArtist).take(CHOICES - 1).map(::label).toMutableList()
        val correct = random(choices.size + 1)
        choices.add(correct, label(track))
        return BlindRound(track, choices, correct, offsetFor(track, config))
    }

    /** Début de l'extrait : quelque part dans le titre (pas l'intro) tout en laissant le temps de jouer la manche. */
    private fun offsetFor(track: Track, config: BlindConfig): Long {
        val room = track.durationMs - (config.clipMs + REVEAL_MS + 2_000)
        if (track.durationMs <= 0 || room <= MIN_OFFSET_MS) return 0
        return MIN_OFFSET_MS + random((room - MIN_OFFSET_MS).toInt().coerceAtLeast(1))
    }

    private fun <T> shuffle(list: List<T>): List<T> {
        val a = list.toMutableList()
        for (i in a.lastIndex downTo 1) {
            val j = random(i + 1)
            val t = a[i]; a[i] = a[j]; a[j] = t
        }
        return a
    }

    companion object {
        const val MIN_TRACKS = 4
        const val MAX_POOL = 1_000
        const val CHOICES = 4
        const val REVEAL_MS = 7_000L
        /** Compte à rebours avant la première manche, puis entre deux manches (le temps que chaque téléphone charge le titre). */
        const val FIRST_DELAY_MS = 4_000L
        const val BETWEEN_DELAY_MS = 3_000L
        const val MIN_OFFSET_MS = 10_000L
        const val BLIND_ADDER = "blind"
        const val MAX_POINTS = 1_000
        const val MIN_POINTS = 100

        /** Titre + artiste, sans casse ni espaces autour : deux titres identiques ne forment qu'une proposition. */
        fun key(t: Track) = t.title.trim().lowercase() + "\u0000" + t.artist.trim().lowercase()

        fun label(t: Track) = if (t.artist.isBlank()) t.title else "${t.title} — ${t.artist}"

        /** 1 000 points pour une réponse immédiate, 100 à la dernière seconde ; une mauvaise réponse ne rapporte rien. */
        fun points(elapsedMs: Long, clipMs: Long): Int {
            val remaining = 1.0 - (elapsedMs.coerceIn(0, clipMs).toDouble() / clipMs.coerceAtLeast(1))
            return MIN_POINTS + ((MAX_POINTS - MIN_POINTS) * remaining).roundToInt()
        }
    }
}
