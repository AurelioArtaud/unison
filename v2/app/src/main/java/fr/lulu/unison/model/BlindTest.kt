package fr.lulu.unison.model

import kotlinx.serialization.Serializable

/** Réglages d'une partie de blind test, choisis par l'hôte au lancement. */
@Serializable
data class BlindConfig(
    /** Nombre de manches souhaité (borné par la taille de la playlist). */
    val rounds: Int = 10,
    /** Durée d'écoute pour répondre, en secondes. */
    val clipSeconds: Int = 20,
) {
    val clipMs: Long get() = clipSeconds.coerceIn(MIN_CLIP_S, MAX_CLIP_S) * 1_000L

    companion object {
        const val MIN_CLIP_S = 10
        const val MAX_CLIP_S = 45
    }
}

@Serializable
enum class BlindPhase {
    /** L'extrait joue, les joueurs répondent. */
    GUESS,

    /** La bonne réponse est révélée, la musique continue. */
    REVEAL,

    /** Dernière manche passée : classement final. */
    DONE,
}

/** Une manche : le titre à trouver et les propositions affichées (la bonne est à l'indice [correct]). */
@Serializable
data class BlindRound(
    val track: Track,
    val choices: List<String>,
    val correct: Int,
    /** Où l'extrait commence dans le titre. */
    val offsetMs: Long = 0,
)

/** Réponse d'un joueur à la manche en cours. [points] est calculé à la révélation. */
@Serializable
data class BlindGuess(
    val memberId: String,
    val choice: Int,
    /** Temps écoulé depuis le début de l'extrait, mesuré sur l'horloge de l'hôte. */
    val elapsedMs: Long,
    val points: Int = 0,
)

/** Score cumulé d'un joueur. Le nom est copié : il reste affiché même si la personne quitte en route. */
@Serializable
data class BlindScore(
    val memberId: String,
    val name: String,
    val color: Int,
    val points: Int = 0,
    val correct: Int = 0,
    /** Somme des temps de réponse des bonnes réponses, pour la moyenne. */
    val correctTimeMs: Long = 0,
    /** Résultat de chaque manche jouée (vrai = bonne réponse), dans l'ordre : sert aux séries, qui ne rapportent aucun point. */
    val history: List<Boolean> = emptyList(),
) {
    /** Bonnes réponses d'affilée en ce moment. */
    val streak: Int get() = history.takeLastWhile { it }.size

    /** Plus longue série de bonnes réponses de la partie. */
    val bestStreak: Int
        get() {
            var best = 0
            var run = 0
            for (ok in history) { run = if (ok) run + 1 else 0; if (run > best) best = run }
            return best
        }

    val averageMs: Long? get() = if (correct == 0) null else correctTimeMs / correct
}

/**
 * Une partie en cours. Tout le jeu vit dans l'état de la session, que l'hôte diffuse : les invités n'envoient
 * que leurs réponses, l'hôte tranche et fait avancer les phases.
 */
@Serializable
data class BlindGame(
    val config: BlindConfig,
    val rounds: List<BlindRound>,
    /** Indice de la manche en cours. */
    val round: Int = 0,
    val phase: BlindPhase = BlindPhase.GUESS,
    /** Heure de l'hôte à laquelle l'extrait de la manche démarre (dans le futur pendant le compte à rebours). */
    val roundStartMs: Long = 0,
    /** Heure de l'hôte à laquelle la phase en cours se termine. */
    val deadlineMs: Long = 0,
    val guesses: List<BlindGuess> = emptyList(),
    val scores: List<BlindScore> = emptyList(),
    /** Ce qui jouait avant la partie, en pause : la session le retrouve à la fin. */
    val resume: PlayAnchor? = null,
) {
    val current: BlindRound? get() = rounds.getOrNull(round)
    val isLast: Boolean get() = round >= rounds.lastIndex

    /** Classement : points, puis nombre de bonnes réponses, puis rapidité moyenne. */
    val ranking: List<BlindScore>
        get() = scores.sortedWith(
            compareByDescending<BlindScore> { it.points }
                .thenByDescending { it.correct }
                .thenBy { it.averageMs ?: Long.MAX_VALUE },
        )

    fun guessOf(memberId: String): BlindGuess? = guesses.firstOrNull { it.memberId == memberId }

    /**
     * Ce que les invités reçoivent : la bonne réponse de la manche en cours n'est donnée qu'à la révélation, et les
     * manches à venir (titres et propositions) ne sont pas envoyées du tout. Les manches passées restent entières.
     */
    fun forGuests(): BlindGame {
        if (phase == BlindPhase.DONE) return this
        val shown = rounds.mapIndexed { i, r ->
            when {
                i < round -> r
                i == round -> if (phase == BlindPhase.REVEAL) r else r.copy(correct = -1)
                else -> BlindRound(Track("", "", ""), emptyList(), -1)
            }
        }
        return copy(rounds = shown)
    }
}
