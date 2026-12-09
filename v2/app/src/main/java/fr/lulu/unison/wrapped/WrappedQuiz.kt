package fr.lulu.unison.wrapped

import java.time.DayOfWeek
import kotlin.random.Random

/** Une question : [options] mélangées, [answer] est l'indice de la bonne. */
data class QuizQuestion(val text: String, val options: List<String>, val answer: Int, val detail: String)

/** Quiz bâti sur la carte d'un Wrapped : celui d'un ami, ou le sien pour s'entraîner et l'envoyer. */
object WrappedQuiz {
    const val MAX_QUESTIONS = 10

    /** Artistes connus : de quoi remplir les mauvaises réponses sans qu'elles viennent toutes du top de l'ami. */
    private val ArtistPool = listOf(
        "Daft Punk", "Beyoncé", "Drake", "Taylor Swift", "The Weeknd", "Angèle", "Stromae", "Aya Nakamura", "Jul", "Nekfeu",
        "Orelsan", "PNL", "Ninho", "Indochine", "Édith Piaf", "Queen", "Coldplay", "Radiohead", "Billie Eilish", "Dua Lipa",
        "Kendrick Lamar", "Travis Scott", "Rihanna", "Adele", "Ed Sheeran", "Imagine Dragons", "Måneskin", "Bad Bunny",
        "Gims", "Damso", "Christine and the Queens", "Phoenix", "Justice", "Gorillaz", "Arctic Monkeys", "Nirvana",
        "Metallica", "Mylène Farmer", "Vianney", "Zaz", "Booba", "SCH", "Lomepal", "Petit Biscuit", "Kavinsky", "Sia",
    )

    private val TrackPool = listOf(
        "Bohemian Rhapsody", "Blinding Lights", "Alors on danse", "Shape of You", "Someone Like You", "Smells Like Teen Spirit",
        "Billie Jean", "Hotel California", "Levitating", "Bad Guy", "Papaoutai", "Djadja", "Mr. Brightside", "Africa",
        "Take On Me", "Don't Stop Believin'", "Rolling in the Deep", "Uptown Funk", "Get Lucky", "Seven Nation Army",
        "Sweet Child o' Mine", "Dernière danse", "La Vie en rose", "Despacito", "Titanium", "Lose Yourself", "Believer",
        "Halo", "Stay", "As It Was", "Flowers", "Tout oublier", "Ça plane pour moi", "Pour que tu m'aimes encore",
    )

    private val Months = WrappedPeriod.MONTHS.map { it.replaceFirstChar { c -> c.uppercase() } }

    fun build(card: WrappedCard, random: Random = Random): List<QuizQuestion> {
        val period = WrappedPeriod.parse(card.period)?.let { "en ${it.label}" }.orEmpty()
        val who = card.name
        val out = ArrayList<QuizQuestion>()
        val artists = card.artists
        val tracks = card.tracks

        if (artists.isNotEmpty()) {
            out += question(
                "Quel est l'artiste le plus écouté de $who $period ?", artists[0],
                decoys(artists[0], artists.drop(1), ArtistPool, artists, random), random, "C'était ${artists[0]}.",
            )
        }
        if (artists.size >= 2) {
            // Le premier est écarté des mauvaises réponses : celui-là, la question précédente l'a peut-être donné.
            out += question(
                "Et qui occupe la deuxième place ?", artists[1],
                decoys(artists[1], artists.drop(2), ArtistPool.filter { it != artists[0] }, artists, random), random, "La deuxième place revient à ${artists[1]}.",
            )
        }
        if (tracks.isNotEmpty()) {
            out += question(
                "Quel est le titre numéro un de $who $period ?", tracks[0],
                decoys(tracks[0], tracks.drop(1), TrackPool, tracks, random), random,
                "C'était ${tracks[0]}${card.trackArtists.getOrNull(0)?.takeIf { it.isNotBlank() }?.let { " de $it" }.orEmpty()}.",
            )
        }
        card.trackPlays.firstOrNull()?.takeIf { it >= 3 }?.let { n ->
            out += number("Combien de fois le titre numéro un de $who a-t-il été écouté ?", n.toLong(), "$n écoutes", random) { "$it fois" }
        }
        card.artistPlays.firstOrNull()?.takeIf { it >= 5 }?.let { n ->
            out += number("Combien d'écoutes pour son artiste numéro un ?", n.toLong(), "$n écoutes", random) { "$it écoutes" }
        }
        if (card.plays >= 10) {
            out += number("Environ combien d'écoutes au total pour $who $period ?", approx(card.plays.toLong()), "Exactement ${spaced(card.plays.toLong())} écoutes.", random, rough = true) { "${spaced(it)} écoutes" }
        }
        if (card.minutes >= 10) {
            out += number(
                "Environ combien de minutes de musique $who a écoutées $period ?", approx(card.minutes), "Exactement ${spaced(card.minutes)} minutes.", random,
                rough = true,
            ) { "${spaced(it)} minutes" }
        }
        out += question(
            "À quel moment de la journée $who écoute le plus de musique ?",
            WrappedStats.dayPart(card.peakHour).label, DayPart.entries.map { it.label }, random,
            "Le pic d'écoute se situe vers ${card.peakHour} h.",
        )
        out += question(
            "Et vers quelle heure précisément ?", "${card.peakHour} h",
            listOf(-5, -3, -2, 2, 3, 5).shuffled(random).take(3).map { "${Math.floorMod(card.peakHour + it, 24)} h" }, random,
            "Le pic se situe à ${card.peakHour} h.",
        )
        val day = DayOfWeek.of(card.peakDay.coerceIn(1, 7))
        out += question(
            "Quel jour de la semaine $who écoute le plus de musique ?",
            dayLabel(day), DayOfWeek.entries.filter { it != day }.map(::dayLabel), random, "C'est le ${WrappedStats.dayName(day)}.",
        )
        if (card.artistCount >= 3) {
            out += number("Combien d'artistes différents $who a écoutés $period ?", card.artistCount.toLong(), "Il y en a eu ${card.artistCount}.", random) { "$it" }
        }
        if (card.newArtists >= 2) {
            out += number("Combien de nouveaux artistes $who a découverts $period ?", card.newArtists.toLong(), "${card.newArtists} nouveaux artistes.", random) { "$it" }
        }
        if (card.activeDays >= 3) {
            out += number("Sur combien de jours différents $who a écouté de la musique $period ?", card.activeDays.toLong(), "${card.activeDays} jours.", random) { "$it jours" }
        }
        if (card.streak >= 3) {
            out += number(
                "Quelle est la plus longue série de jours d'affilée avec de la musique chez $who ?", card.streak.toLong(), "Une série de ${card.streak} jours.", random,
            ) { "$it jours" }
        }
        if (card.bestMonth in 1..12) {
            val best = Months[card.bestMonth - 1]
            out += question(
                "Quel a été le mois le plus musical de $who ?", best, Months.filter { it != best }, random, "C'était $best.",
            )
        }
        val persona = Persona.entries.firstOrNull { it.name == card.persona } ?: Persona.Balanced
        out += question(
            "Quel type d'auditeur est $who ?", persona.title, Persona.entries.filter { it != persona }.map { it.title }, random, persona.tagline,
        )
        // Toujours quelques questions, jamais les mêmes dans le même ordre : on en garde dix au hasard.
        return out.shuffled(random).take(MAX_QUESTIONS)
    }

    /**
     * Mauvaises réponses : une ou deux prises dans [own] (ce que l'ami écoute vraiment, donc plausible), le reste
     * dans [pool] sans rien de ce que [known] contient déjà. Aucune n'égale [right].
     */
    private fun decoys(right: String, own: List<String>, pool: List<String>, known: List<String>, random: Random): List<String> {
        val taken = known.map { it.lowercase() }.toSet()
        val fromOwn = own.filter { it != right }.shuffled(random).take(1)
        val fromPool = pool.filter { it.lowercase() !in taken && it != right }.shuffled(random)
        return (fromOwn + fromPool).take(3)
    }

    /** Question à quatre choix au plus : la bonne réponse et des leurres distincts d'elle, dans un ordre mélangé. */
    internal fun question(text: String, right: String, wrong: List<String>, random: Random, detail: String): QuizQuestion {
        val decoys = wrong.filter { it != right }.distinct().let { if (it.size > 3) it.shuffled(random).take(3) else it }
        val options = (decoys + right).shuffled(random)
        return QuizQuestion(text, options, options.indexOf(right), detail)
    }

    /** Question numérique : des valeurs plausibles autour de la bonne, qui se lisent bien. */
    private fun number(text: String, value: Long, detail: String, random: Random, rough: Boolean = false, label: (Long) -> String): QuizQuestion {
        val factors = if (value <= 12) listOf(-3L, -2L, -1L, 1L, 2L, 3L, 5L).map { value + it } else listOf(0.5, 0.7, 0.85, 1.2, 1.5, 2.0).map { (value * it).toLong() }
        val decoys = factors.map { if (rough) approx(it) else it }.filter { it >= 1 && it != value }.distinct().shuffled(random).take(3)
        return question(text, label(value), decoys.map(label), random, detail)
    }

    private fun dayLabel(d: DayOfWeek) = WrappedStats.dayName(d).replaceFirstChar { it.uppercase() }

    /** Arrondit à un nombre qui se lit bien : la dizaine, puis la cinquantaine, puis le demi-millier. */
    internal fun approx(n: Long): Long = when {
        n < 100 -> (n + 5) / 10 * 10
        n < 1_000 -> (n + 25) / 50 * 50
        else -> (n + 250) / 500 * 500
    }.coerceAtLeast(10)

    private fun spaced(n: Long): String = "%,d".format(java.util.Locale.FRANCE, n).replace(' ', ' ').replace(' ', ' ')

    fun minutesLabel(minutes: Long): String = "${spaced(minutes)} minutes"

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
