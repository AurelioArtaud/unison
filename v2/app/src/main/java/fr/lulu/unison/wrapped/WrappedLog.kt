package fr.lulu.unison.wrapped

import android.content.Context
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import fr.lulu.unison.model.Track
import kotlinx.coroutines.flow.Flow
import java.time.ZoneId

/**
 * Une écoute, datée. L'historique de la bibliothèque ne garde qu'une ligne par titre (sa dernière écoute) : le
 * Wrapped a besoin de chaque écoute pour savoir ce qui s'est passé en novembre plutôt qu'en octobre.
 */
@Entity(tableName = "play_event", indices = [Index("playedAt")])
data class PlayEventRow(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val trackId: String,
    val title: String,
    val artist: String,
    val album: String,
    val cover: String,
    val durationMs: Long,
    val playedAt: Long,
)

@Dao
interface WrappedDao {
    @Insert
    suspend fun insert(row: PlayEventRow)

    @Query("SELECT * FROM play_event WHERE playedAt >= :from AND playedAt < :to ORDER BY playedAt")
    suspend fun between(from: Long, to: Long): List<PlayEventRow>

    @Query("SELECT COUNT(*) FROM play_event WHERE playedAt >= :from AND playedAt < :to")
    suspend fun count(from: Long, to: Long): Int

    @Query("SELECT DISTINCT artist FROM play_event WHERE playedAt < :before")
    suspend fun artistsBefore(before: Long): List<String>

    @Query("SELECT MIN(playedAt) FROM play_event")
    fun firstPlay(): Flow<Long?>

    @Query("DELETE FROM play_event")
    suspend fun clear()
}

/** Base à part de la bibliothèque : son format n'a pas à suivre les migrations de la bibliothèque. */
@Database(entities = [PlayEventRow::class], version = 1, exportSchema = false)
abstract class WrappedDb : RoomDatabase() {
    abstract fun dao(): WrappedDao
}

/** Journal des écoutes, sur le téléphone, qui nourrit les Wrapped. */
class WrappedLog(context: Context, private val zone: () -> ZoneId = { ZoneId.systemDefault() }) {
    private val dao = Room.databaseBuilder(context, WrappedDb::class.java, "wrapped.db").build().dao()

    /** Date de la toute première écoute enregistrée, null tant qu'il n'y en a pas. */
    val firstPlay: Flow<Long?> = dao.firstPlay()

    suspend fun record(track: Track, at: Long) {
        dao.insert(PlayEventRow(0, track.id, track.title, track.artist, track.album, track.cover, track.durationMs, at))
    }

    /** Nombre d'écoutes d'une période. */
    suspend fun count(period: WrappedPeriod): Int = dao.count(period.start(zone()), period.end(zone()))

    /** Le Wrapped d'une période, ou null s'il n'y a pas assez d'écoutes. */
    suspend fun build(period: WrappedPeriod, minPlays: Int = WrappedStats.MIN_PLAYS): Wrapped? {
        val z = zone()
        val events = dao.between(period.start(z), period.end(z))
        if (events.size < minPlays) return null
        val known = dao.artistsBefore(period.start(z)).mapNotNullTo(HashSet()) { WrappedStats.artistKey(it) }
        return WrappedStats.compute(period, events, known, z, minPlays)
    }

    suspend fun clear() = dao.clear()
}
