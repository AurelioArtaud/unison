package fr.lulu.unison.wrapped

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.io.ByteArrayOutputStream
import java.util.Base64
import java.util.zip.Deflater
import java.util.zip.Inflater

/**
 * Ce qu'on envoie à un ami pour qu'il passe le quiz : un résumé du Wrapped, sans pochettes ni identifiants.
 * Rien ne passe par un serveur : tout tient dans le lien `unison://wrapped?d=…`.
 */
@Serializable
data class WrappedCard(
    @SerialName("v") val version: Int = VERSION,
    @SerialName("n") val name: String,
    /** Clé de la période (voir [WrappedPeriod.key]). */
    @SerialName("p") val period: String,
    @SerialName("m") val minutes: Long,
    @SerialName("c") val plays: Int,
    @SerialName("r") val artistCount: Int,
    @SerialName("a") val artists: List<String>,
    @SerialName("t") val tracks: List<String>,
    /** Artiste de chaque titre de [tracks], dans le même ordre. */
    @SerialName("u") val trackArtists: List<String>,
    @SerialName("h") val peakHour: Int,
    /** Jour de la semaine le plus écouté, de 1 (lundi) à 7 (dimanche). */
    @SerialName("d") val peakDay: Int,
    @SerialName("s") val streak: Int,
    @SerialName("e") val persona: String,
    /** Écoutes de chaque artiste de [artists]. Absent des cartes d'anciennes versions. */
    @SerialName("ap") val artistPlays: List<Int> = emptyList(),
    /** Écoutes de chaque titre de [tracks]. */
    @SerialName("tp") val trackPlays: List<Int> = emptyList(),
    @SerialName("nw") val newArtists: Int = 0,
    @SerialName("ad") val activeDays: Int = 0,
    /** Mois d'or d'une année (1 à 12), 0 sinon. */
    @SerialName("bm") val bestMonth: Int = 0,
) {
    companion object {
        const val VERSION = 1

        fun of(w: Wrapped, name: String) = WrappedCard(
            name = name.trim().take(MAX_NAME).ifBlank { "Un ami" },
            period = w.period.key,
            minutes = w.minutes,
            plays = w.plays,
            artistCount = w.distinctArtists,
            artists = w.topArtists.map { it.name.take(MAX_TEXT) },
            tracks = w.topTracks.map { it.track.title.take(MAX_TEXT) },
            trackArtists = w.topTracks.map { it.track.artist.take(MAX_TEXT) },
            peakHour = w.peakHour,
            peakDay = w.peakWeekday.value,
            streak = w.longestStreak,
            persona = w.persona.name,
            artistPlays = w.topArtists.map { it.plays },
            trackPlays = w.topTracks.map { it.plays },
            newArtists = w.newArtists,
            activeDays = w.activeDays,
            bestMonth = if (w.period.isYear) (w.monthlyMinutes.indices.maxByOrNull { w.monthlyMinutes[it] } ?: -1) + 1 else 0,
        )

        const val MAX_NAME = 24
        const val MAX_TEXT = 80
    }
}

object WrappedShare {
    private const val SCHEME = "unison://wrapped?d="
    private val json = Json { ignoreUnknownKeys = true }

    /** Taille maximale d'une carte décompressée : un lien plus gros n'a rien d'une carte. */
    private const val MAX_INFLATED = 8 * 1024
    private const val MAX_LINK_DATA = 6 * 1024

    private val linkPattern = Regex("""unison://wrapped\?d=([A-Za-z0-9_-]+)""")

    /** Les données du lien (la partie après `d=`), à glisser dans une route ou un lien. */
    fun encode(card: WrappedCard): String {
        val raw = json.encodeToString(WrappedCard.serializer(), card).toByteArray(Charsets.UTF_8)
        val deflater = Deflater(Deflater.BEST_COMPRESSION, true)
        val out = ByteArrayOutputStream()
        try {
            deflater.setInput(raw)
            deflater.finish()
            val buffer = ByteArray(512)
            while (!deflater.finished()) out.write(buffer, 0, deflater.deflate(buffer))
        } finally {
            deflater.end()
        }
        return Base64.getUrlEncoder().withoutPadding().encodeToString(out.toByteArray())
    }

    fun link(card: WrappedCard): String = SCHEME + encode(card)

    /** Le texte du partage : une invitation, puis le lien. */
    fun message(card: WrappedCard): String {
        val period = WrappedPeriod.parse(card.period)?.label ?: card.period
        return "Mon Wrapped Unison de $period : sauras-tu deviner ce que j'ai écouté ?\n" +
            "Copie tout ce message, puis dans Unison : Wrapped > « Coller un quiz ». " +
            "(Ou partage-le directement vers Unison avec « Ajouter à Unison ».)\n${link(card)}"
    }

    /** Retrouve le lien d'un Wrapped dans un texte reçu (partage, QR, lien ouvert), ou null. */
    fun extract(text: String): String? = linkPattern.find(text)?.groupValues?.get(1)

    /** Lit les données d'un lien ; null si elles sont abîmées, trop grosses ou d'une version inconnue. */
    fun decode(data: String): WrappedCard? {
        if (data.isEmpty() || data.length > MAX_LINK_DATA) return null
        val inflater = Inflater(true)
        return try {
            val packed = Base64.getUrlDecoder().decode(data)
            inflater.setInput(packed)
            val out = ByteArrayOutputStream()
            val buffer = ByteArray(512)
            while (!inflater.finished()) {
                val n = inflater.inflate(buffer)
                if (n == 0 && (inflater.needsInput() || inflater.needsDictionary())) break
                out.write(buffer, 0, n)
                if (out.size() > MAX_INFLATED) return null
            }
            val card = json.decodeFromString(WrappedCard.serializer(), out.toString(Charsets.UTF_8.name()))
            if (card.version != WrappedCard.VERSION) null else sanitize(card)
        } catch (_: Exception) {
            null
        } finally {
            inflater.end()
        }
    }

    /** Une carte reçue vient de l'extérieur : on borne tout ce qu'on affichera. */
    private fun sanitize(c: WrappedCard): WrappedCard? {
        if (WrappedPeriod.parse(c.period) == null) return null
        val tracks = c.tracks.take(5)
        return c.copy(
            name = c.name.trim().take(WrappedCard.MAX_NAME).ifBlank { "Un ami" },
            minutes = c.minutes.coerceIn(0, 10_000_000),
            plays = c.plays.coerceIn(0, 10_000_000),
            artistCount = c.artistCount.coerceIn(0, 10_000_000),
            artists = c.artists.take(5).map { it.take(WrappedCard.MAX_TEXT) },
            tracks = tracks.map { it.take(WrappedCard.MAX_TEXT) },
            trackArtists = List(tracks.size) { c.trackArtists.getOrNull(it).orEmpty().take(WrappedCard.MAX_TEXT) },
            peakHour = c.peakHour.coerceIn(0, 23),
            peakDay = c.peakDay.coerceIn(1, 7),
            streak = c.streak.coerceIn(0, 366),
            artistPlays = c.artistPlays.take(5).map { it.coerceIn(0, 10_000_000) },
            trackPlays = c.trackPlays.take(5).map { it.coerceIn(0, 10_000_000) },
            newArtists = c.newArtists.coerceIn(0, 10_000_000),
            activeDays = c.activeDays.coerceIn(0, 366),
            bestMonth = c.bestMonth.coerceIn(0, 12),
            persona = if (Persona.entries.any { it.name == c.persona }) c.persona else Persona.Balanced.name,
        )
    }
}
