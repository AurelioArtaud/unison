package fr.lulu.unison.wrapped

import fr.lulu.unison.model.Track
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

/**
 * Période d'un Wrapped : un mois ([month] de 1 à 12) ou une année entière ([month] nul).
 * Le Wrapped d'un mois est prêt le premier du mois suivant, celui de l'année le 1er janvier.
 */
data class WrappedPeriod(val year: Int, val month: Int? = null) {
    val isYear: Boolean get() = month == null

    /** Clé stable, utilisée dans les routes, les préférences et les liens : « 2026-11 » ou « 2026 ». */
    val key: String get() = if (month == null) "$year" else "%d-%02d".format(year, month)

    private fun first(): LocalDate = LocalDate.of(year, month ?: 1, 1)

    /** Premier instant de la période (inclus), en millisecondes. */
    fun start(zone: ZoneId): Long = first().atStartOfDay(zone).toInstant().toEpochMilli()

    /** Premier instant qui suit la période (exclu). */
    fun end(zone: ZoneId): Long =
        (if (month == null) first().plusYears(1) else first().plusMonths(1)).atStartOfDay(zone).toInstant().toEpochMilli()

    fun isOver(now: Long, zone: ZoneId): Boolean = now >= end(zone)

    /** Nombre de jours de la période. */
    fun days(): Int = if (month == null) first().lengthOfYear() else first().lengthOfMonth()

    val label: String get() = if (month == null) "$year" else "${MONTHS[month - 1]} $year"

    /** « novembre » ou « 2026 » : le nom court, pour les titres. */
    val short: String get() = if (month == null) "$year" else MONTHS[month - 1]

    companion object {
        val MONTHS = listOf(
            "janvier", "février", "mars", "avril", "mai", "juin",
            "juillet", "août", "septembre", "octobre", "novembre", "décembre",
        )

        fun parse(key: String): WrappedPeriod? {
            val parts = key.split('-')
            val year = parts.getOrNull(0)?.toIntOrNull()?.takeIf { it in 2000..2200 } ?: return null
            return when (parts.size) {
                1 -> WrappedPeriod(year)
                2 -> parts[1].toIntOrNull()?.takeIf { it in 1..12 }?.let { WrappedPeriod(year, it) }
                else -> null
            }
        }

        fun of(time: Long, zone: ZoneId): WrappedPeriod {
            val d = Instant.ofEpochMilli(time).atZone(zone).toLocalDate()
            return WrappedPeriod(d.year, d.monthValue)
        }

        /**
         * Toutes les périodes depuis la première écoute jusqu'à aujourd'hui, les plus récentes d'abord ; l'année
         * passe avant son dernier mois. Vide tant qu'on n'a rien écouté.
         */
        fun all(firstPlay: Long?, now: Long, zone: ZoneId): List<WrappedPeriod> {
            if (firstPlay == null || firstPlay > now) return emptyList()
            val from = of(firstPlay, zone)
            val to = of(now, zone)
            val out = ArrayList<WrappedPeriod>()
            var y = to.year
            var m = to.month!!
            while (y > from.year || (y == from.year && m >= from.month!!)) {
                if (m == 12 || (y == to.year && m == to.month)) {
                    // L'année est listée au premier de ses mois rencontré en remontant (décembre, ou le mois en cours).
                    if (out.none { it.year == y && it.isYear }) out += WrappedPeriod(y)
                }
                out += WrappedPeriod(y, m)
                if (--m == 0) { m = 12; y-- }
            }
            return out
        }
    }
}

/** Un artiste du classement, avec le temps passé dessus. */
data class RankedArtist(val name: String, val plays: Int, val minutes: Long, val cover: String)

/** Un titre du classement. */
data class RankedTrack(val track: Track, val plays: Int)

/** Le « type d'auditeur » : une étiquette amusante déduite des habitudes de la période. */
enum class Persona(val title: String, val tagline: String) {
    Repeater("Le Disque rayé", "Quand un titre te plaît, tu ne le lâches plus."),
    Loyal("Le Fidèle", "Un artiste, une religion. Le reste n'est que décor."),
    NightOwl("L'Oiseau de nuit", "La musique, c'est mieux quand la ville dort."),
    EarlyBird("Le Lève-tôt", "Le matin appartient à ceux qui ont déjà leur playlist."),
    Explorer("L'Explorateur", "Tu ne t'arrêtes jamais : toujours un nouvel artiste à découvrir."),
    Marathon("Le Marathonien", "Pas un jour sans musique. Les écouteurs sont ta seconde peau."),
    Balanced("L'Équilibriste", "Un peu de tout, au bon moment. Un goût sûr."),
}

data class Wrapped(
    val period: WrappedPeriod,
    val plays: Int,
    /** Temps d'écoute estimé, en minutes. */
    val minutes: Long,
    val distinctTracks: Int,
    val distinctArtists: Int,
    /** Artistes écoutés pendant la période et jamais avant. */
    val newArtists: Int,
    val topArtists: List<RankedArtist>,
    val topTracks: List<RankedTrack>,
    /** Écoutes par heure de la journée (24 valeurs). */
    val hours: List<Int>,
    val peakHour: Int,
    /** Écoutes par jour de la semaine, du lundi (0) au dimanche (6). */
    val weekdays: List<Int>,
    val peakWeekday: DayOfWeek,
    val activeDays: Int,
    val longestStreak: Int,
    val busiestDay: LocalDate?,
    val busiestDayMinutes: Long,
    /** Minutes écoutées par mois, de janvier à décembre (une année seulement, sinon vide). */
    val monthlyMinutes: List<Long>,
    val persona: Persona,
)

object WrappedStats {
    /** Il faut un minimum d'écoutes pour qu'un Wrapped ait de quoi raconter. */
    const val MIN_PLAYS = 5

    /** Durée supposée d'un titre dont la durée est inconnue. */
    private const val DEFAULT_TRACK_MS = 3 * 60_000L

    /**
     * Statistiques d'une période à partir de ses écoutes. [knownBefore] : les artistes déjà écoutés avant elle (en
     * minuscules), pour compter les découvertes. Null quand il n'y a pas assez d'écoutes.
     *
     * Le temps d'écoute d'un titre est sa durée, ramenée à l'intervalle avant le titre suivant : un titre sauté
     * au bout de trente secondes ne compte pas pour trois minutes.
     */
    fun compute(period: WrappedPeriod, events: List<PlayEventRow>, knownBefore: Set<String>, zone: ZoneId, minPlays: Int = MIN_PLAYS): Wrapped? {
        val sorted = events.filter { it.playedAt >= period.start(zone) && it.playedAt < period.end(zone) }.sortedBy { it.playedAt }
        if (sorted.isEmpty() || sorted.size < minPlays) return null

        val listened = LongArray(sorted.size) { i ->
            val e = sorted[i]
            val own = if (e.durationMs > 0) e.durationMs else DEFAULT_TRACK_MS
            val gap = if (i + 1 < sorted.size) sorted[i + 1].playedAt - e.playedAt else Long.MAX_VALUE
            minOf(own, gap).coerceAtLeast(0)
        }

        val byArtist = HashMap<String, MutableList<Int>>()
        val byTrack = HashMap<String, MutableList<Int>>()
        sorted.forEachIndexed { i, e ->
            artistKey(e.artist)?.let { byArtist.getOrPut(it) { ArrayList() } += i }
            byTrack.getOrPut(e.trackId) { ArrayList() } += i
        }

        val topArtists = byArtist.values
            .map { idx ->
                // Pochette et nom : ceux du titre le plus écouté de l'artiste.
                val best = idx.groupBy { sorted[it].trackId }.maxByOrNull { it.value.size }!!.value.first()
                RankedArtist(sorted[best].artist.trim(), idx.size, idx.sumOf { listened[it] } / 60_000, sorted[best].cover)
            }
            .sortedWith(compareByDescending<RankedArtist> { it.plays }.thenByDescending { it.minutes }.thenBy { it.name })
            .take(5)

        val topTracks = byTrack.values
            .map { idx -> RankedTrack(sorted[idx.last()].toTrack(), idx.size) }
            .sortedWith(compareByDescending<RankedTrack> { it.plays }.thenBy { it.track.title })
            .take(5)

        val zoned = sorted.map { Instant.ofEpochMilli(it.playedAt).atZone(zone) }
        val hours = MutableList(24) { 0 }
        val weekdays = MutableList(7) { 0 }
        val perDay = sortedMapOfDays()
        zoned.forEachIndexed { i, t ->
            hours[t.hour]++
            weekdays[t.dayOfWeek.value - 1]++
            perDay[t.toLocalDate()] = (perDay[t.toLocalDate()] ?: 0L) + listened[i]
        }
        val busiest = perDay.maxByOrNull { it.value }

        val monthly = if (period.isYear) MutableList(12) { 0L }.also { m -> zoned.forEachIndexed { i, t -> m[t.monthValue - 1] += listened[i] } }
            .map { it / 60_000 } else emptyList()

        val distinctArtists = byArtist.size
        val newArtists = byArtist.keys.count { it !in knownBefore }
        val streak = longestStreak(perDay.keys)
        val peakHour = hours.indices.maxByOrNull { hours[it] } ?: 0
        val peakDay = weekdays.indices.maxByOrNull { weekdays[it] } ?: 0

        return Wrapped(
            period = period,
            plays = sorted.size,
            minutes = listened.sum() / 60_000,
            distinctTracks = byTrack.size,
            distinctArtists = distinctArtists,
            newArtists = newArtists,
            topArtists = topArtists,
            topTracks = topTracks,
            hours = hours,
            peakHour = peakHour,
            weekdays = weekdays,
            peakWeekday = DayOfWeek.of(peakDay + 1),
            activeDays = perDay.size,
            longestStreak = streak,
            busiestDay = busiest?.key,
            busiestDayMinutes = (busiest?.value ?: 0) / 60_000,
            monthlyMinutes = monthly,
            persona = persona(period, sorted.size, topArtists, topTracks, distinctArtists, hours, streak),
        )
    }

    /** Clé de regroupement d'un artiste : son nom sans casse ni espaces autour ; null si le nom est vide. */
    fun artistKey(name: String): String? = name.trim().lowercase().ifEmpty { null }

    private fun sortedMapOfDays() = java.util.TreeMap<LocalDate, Long>()

    /** Plus longue suite de jours consécutifs avec au moins une écoute. */
    fun longestStreak(days: Collection<LocalDate>): Int {
        var best = 0
        var run = 0
        var previous: LocalDate? = null
        for (d in days.sorted()) {
            run = if (previous != null && previous.plusDays(1) == d) run + 1 else 1
            best = maxOf(best, run)
            previous = d
        }
        return best
    }

    fun persona(
        period: WrappedPeriod,
        plays: Int,
        topArtists: List<RankedArtist>,
        topTracks: List<RankedTrack>,
        distinctArtists: Int,
        hours: List<Int>,
        streak: Int,
    ): Persona {
        if (plays <= 0) return Persona.Balanced
        val night = hours[23] + (0..4).sumOf { hours[it] }
        val morning = (5..8).sumOf { hours[it] }
        return when {
            (topTracks.firstOrNull()?.plays ?: 0) >= maxOf(8, plays / 10) -> Persona.Repeater
            (topArtists.firstOrNull()?.plays ?: 0) * 100 >= plays * 35 && distinctArtists > 1 -> Persona.Loyal
            night * 100 >= plays * 40 -> Persona.NightOwl
            morning * 100 >= plays * 35 -> Persona.EarlyBird
            distinctArtists >= 15 && distinctArtists * 100 >= plays * 60 -> Persona.Explorer
            streak * 100 >= period.days() * 35 -> Persona.Marathon
            else -> Persona.Balanced
        }
    }

    /** Moment de la journée d'une heure : matin, après-midi, soir ou nuit. */
    fun dayPart(hour: Int): DayPart = when (hour) {
        in 5..11 -> DayPart.Morning
        in 12..17 -> DayPart.Afternoon
        in 18..22 -> DayPart.Evening
        else -> DayPart.Night
    }

    /** Une équivalence parlante pour un temps d'écoute. */
    fun funFact(minutes: Long): String = when {
        minutes < 60 -> "De quoi écouter ${plural((minutes / 40).toInt().coerceAtLeast(1), "album")} à peu près."
        minutes < 60 * 24 -> "Soit ${minutes / 60} h de musique, ou environ ${plural((minutes / 40).toInt().coerceAtLeast(1), "album")}."
        else -> {
            val d = minutes / (60 * 24)
            "Soit ${plural(d.toInt(), "jour")} entier${if (d > 1) "s" else ""} de musique sans dormir."
        }
    }

    fun plural(n: Int, word: String): String = "$n $word" + if (n > 1) "s" else ""

    fun dayName(d: DayOfWeek): String = when (d) {
        DayOfWeek.MONDAY -> "lundi"
        DayOfWeek.TUESDAY -> "mardi"
        DayOfWeek.WEDNESDAY -> "mercredi"
        DayOfWeek.THURSDAY -> "jeudi"
        DayOfWeek.FRIDAY -> "vendredi"
        DayOfWeek.SATURDAY -> "samedi"
        DayOfWeek.SUNDAY -> "dimanche"
    }

    /** « 22 h » ou « 7 h ». */
    fun hourLabel(h: Int): String = "$h h"
}

enum class DayPart(val label: String) {
    Morning("Le matin"),
    Afternoon("L'après-midi"),
    Evening("En soirée"),
    Night("La nuit"),
}

private fun PlayEventRow.toTrack() = Track(trackId, title, artist, album, cover, durationMs)
