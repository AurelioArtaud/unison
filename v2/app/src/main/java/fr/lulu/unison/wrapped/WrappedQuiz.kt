package fr.lulu.unison.wrapped

import java.time.DayOfWeek
import kotlin.random.Random

/** Une question : [options] mélangées, [answer] est l'indice de la bonne. */
data class QuizQuestion(val text: String, val options: List<String>, val answer: Int, val detail: String)

/** Quiz bâti sur la carte d'un Wrapped : celui d'un ami, ou le sien pour s'entraîner et l'envoyer. */
object WrappedQuiz {
    const val MAX_QUESTIONS = 8

    fun build(card: WrappedCard, random: Random = Random): List<QuizQuestion> {
        val period = WrappedPeriod.parse(card.period)?.let { "en ${it.label}" }.orEmpty()
        val who = card.name
        val ofWho = if (who == "Un ami") "d'un ami" else if (who.firstOrNull()?.lowercaseChar()?.let { it in "aeiouyéèêàâîôûh" } == true) "d'$who" else "de $who"
        val out = ArrayList<QuizQuestion>()

        if (card.artists.size >= 3) {
            out += question(
                "Quel est l'artiste le plus écouté $ofWho $period ?", card.artists.first(), card.artists.drop(1), random,
                "C'était ${card.artists.first()}.",
            )
        }
        val tracks = card.tracks.mapIndexed { i, t -> trackLabel(t, card.trackArtists.getOrNull(i).orEmpty()) }
        if (tracks.size >= 3) {
            out += question(
                "Quel est le titre numéro un $ofWho $period ?", tracks.first(), tracks.drop(1), random,
                "Le titre numéro un : ${tracks.first()}.",
            )
        }
        if (card.minutes >= 10) {
            val right = approx(card.minutes)
            out += question(
                "Environ combien de minutes de musique $who a écoutées $period ?",
                minutesLabel(right), listOf(0.5, 0.7, 1.6, 2.4).map { minutesLabel(approx((card.minutes * it).toLong())) }, random,
                "Exactement ${minutesLabel(card.minutes)}.",
            )
        }
        out += question(
            "À quel moment de la journée $who écoute le plus de musique ?",
            WrappedStats.dayPart(card.peakHour).label, DayPart.entries.map { it.label }.filter { it != WrappedStats.dayPart(card.peakHour).label }, random,
            "Le pic d'écoute se situe vers ${card.peakHour} h.",
        )
        val day = DayOfWeek.of(card.peakDay.coerceIn(1, 7))
        out += question(
            "Quel jour de la semaine $who écoute le plus de musique ?",
            WrappedStats.dayName(day).replaceFirstChar { it.uppercase() },
            DayOfWeek.entries.filter { it != day }.map { WrappedStats.dayName(it).replaceFirstChar { c -> c.uppercase() } }.shuffled(random).take(3), random,
            "C'est le ${WrappedStats.dayName(day)}.",
        )
        if (card.artistCount >= 3) {
            val right = card.artistCount
            out += question(
                "Combien d'artistes différents $who a écoutés $period ?",
                right.toString(), listOf(0.4, 0.6, 1.5, 2.2).map { maxOf(1, (right * it).toInt()).toString() }, random,
                "Il y en a eu $right.",
            )
        }
        if (card.streak >= 3) {
            val right = card.streak
            out += question(
                "Quelle est la plus longue série de jours d'affilée avec de la musique chez $who ?",
                "$right jours", listOf(right / 2, right + 3, right * 2, right - 2).map { "${maxOf(1, it)} jours" }, random,
                "Une série de $right jours.",
            )
        }
        val persona = Persona.entries.firstOrNull { it.name == card.persona } ?: Persona.Balanced
        out += question(
            "Quel type d'auditeur est $who ?", persona.title, Persona.entries.filter { it != persona }.map { it.title }.shuffled(random).take(3), random,
            persona.tagline,
        )
        return out.take(MAX_QUESTIONS)
    }

    /** Question à quatre choix au plus : la bonne réponse et des leurres distincts d'elle, dans un ordre mélangé. */
    internal fun question(text: String, right: String, wrong: List<String>, random: Random, detail: String): QuizQuestion {
        val decoys = wrong.filter { it != right }.distinct().let { if (it.size > 3) it.shuffled(random).take(3) else it }
        val options = (decoys + right).shuffled(random)
        return QuizQuestion(text, options, options.indexOf(right), detail)
    }

    private fun trackLabel(title: String, artist: String) = if (artist.isBlank()) title else "$title · $artist"

    /** Arrondit à un nombre qui se lit bien : la dizaine, puis la centaine, puis la cinquantaine de centaines. */
    internal fun approx(n: Long): Long = when {
        n < 100 -> (n + 5) / 10 * 10
        n < 1_000 -> (n + 25) / 50 * 50
        else -> (n + 250) / 500 * 500
    }.coerceAtLeast(10)

    fun minutesLabel(minutes: Long): String = "%,d minutes".format(java.util.Locale.FRANCE, minutes).replace(' ', ' ').replace(' ', ' ')

    /** Le mot qui accompagne un score. */
    fun verdict(score: Int, total: Int): String {
        if (total <= 0) return ""
        val ratio = score.toFloat() / total
        return when {
            ratio >= 1f -> "Parfait. Tu connais ses goûts par cœur."
            ratio >= 0.75f -> "Bravo, tu es un vrai pote."
            ratio >= 0.5f -> "Pas mal du tout. Il te reste des choses à découvrir."
            ratio >= 0.25f -> "Hmm. Vous devriez écouter de la musique ensemble."
            else -> "Aucune idée de ses goûts. Il est temps de lancer une session Unison !"
        }
    }
}
