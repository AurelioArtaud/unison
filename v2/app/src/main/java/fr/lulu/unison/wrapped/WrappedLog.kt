package fr.lulu.unison.wrapped

import android.content.Context
import androidx.room.ColumnInfo
import androidx.room.Dao
import androidx.room.Database
import androidx.room.Entity
import androidx.room.Index
import androidx.room.Insert
import androidx.room.OnConflictStrategy
import androidx.room.PrimaryKey
import androidx.room.Query
import androidx.room.Room
import androidx.room.RoomDatabase
import androidx.room.migration.Migration
import androidx.sqlite.db.SupportSQLiteDatabase
import fr.lulu.unison.model.Track
import kotlinx.coroutines.flow.Flow
import java.time.ZoneId

/**
 * Une écoute, datée. L'historique de la bibliothèque ne garde qu'une ligne par titre (sa dernière écoute) : le
 * Wrapped a besoin de chaque écoute pour savoir ce qui s'est passé en novembre plutôt qu'en octobre.
 */
@Entity(tableName = "play_event", indices = [Index("playedAt"), Index("device", "seq", unique = true)])
data class PlayEventRow(
    @PrimaryKey(autoGenerate = true) val id: Long = 0,
    val trackId: String,
    val title: String,
    val artist: String,
    val album: String,
    val cover: String,
    val durationMs: Long,
    val playedAt: Long,
    /** Appareil où l'écoute a eu lieu, et son rang parmi les écoutes de cet appareil : la synchro s'en sert pour ne rien dupliquer. */
    @ColumnInfo(defaultValue = "''") val device: String = "",
    @ColumnInfo(defaultValue = "0") val seq: Long = 0,
)

/** Le plus grand rang connu pour un appareil. */
data class DeviceHave(val device: String, val max: Long)

@Dao
interface WrappedDao {
    /** Une écoute de cet appareil : son rang est calculé dans la même requête, donc sans trou ni doublon. */
    @Query(
        "INSERT INTO play_event (trackId, title, artist, album, cover, durationMs, playedAt, device, seq) VALUES " +
            "(:trackId, :title, :artist, :album, :cover, :durationMs, :playedAt, :device, " +
            "(SELECT COALESCE(MAX(seq), 0) + 1 FROM play_event WHERE device = :device))",
    )
    suspend fun insertLocal(trackId: String, title: String, artist: String, album: String, cover: String, durationMs: Long, playedAt: Long, device: String)

    /** Écoutes venues d'un autre appareil : ignorées si on les a déjà ; renvoie -1 pour chacune ignorée. */
    @Insert(onConflict = OnConflictStrategy.IGNORE)
    suspend fun insertAll(rows: List<PlayEventRow>): List<Long>

    @Query("SELECT device, MAX(seq) AS max FROM play_event WHERE device != '' GROUP BY device")
    suspend fun have(): List<DeviceHave>

    @Query("SELECT * FROM play_event WHERE device = :device AND seq > :after ORDER BY seq LIMIT :limit")
    suspend fun after(device: String, after: Long, limit: Int): List<PlayEventRow>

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
@Database(entities = [PlayEventRow::class], version = 2, exportSchema = false)
abstract class WrappedDb : RoomDatabase() {
    abstract fun dao(): WrappedDao
}

/** Journal des écoutes, sur le téléphone, qui nourrit les Wrapped. */
class WrappedLog(context: Context, private val device: String, private val zone: () -> ZoneId = { ZoneId.systemDefault() }) {
    /** Les écoutes d'avant la synchro sont rattachées à ce téléphone, dans l'ordre où elles ont été notées. */
    private val toV2 = object : Migration(1, 2) {
        override fun migrate(db: SupportSQLiteDatabase) {
            db.execSQL("ALTER TABLE `play_event` ADD COLUMN `device` TEXT NOT NULL DEFAULT ''")
            db.execSQL("ALTER TABLE `play_event` ADD COLUMN `seq` INTEGER NOT NULL DEFAULT 0")
            db.execSQL("UPDATE `play_event` SET `device` = ?, `seq` = `id`", arrayOf(device))
            db.execSQL("CREATE UNIQUE INDEX IF NOT EXISTS `index_play_event_device_seq` ON `play_event` (`device`, `seq`)")
        }
    }
    private val dao = Room.databaseBuilder(context, WrappedDb::class.java, "wrapped.db").addMigrations(toV2).build().dao()

    /** Date de la toute première écoute enregistrée, null tant qu'il n'y en a pas. */
    val firstPlay: Flow<Long?> = dao.firstPlay()

    suspend fun record(track: Track, at: Long) {
        dao.insertLocal(track.id, track.title, track.artist, track.album, track.cover, track.durationMs, at, device)
    }

    // --- Synchro avec un autre appareil ---

    /** Pour chaque appareil, le dernier rang qu'on possède. L'autre côté n'envoie que ce qui dépasse. */
    suspend fun have(): Map<String, Long> = dao.have().associate { it.device to it.max }

    /** Écoutes d'un appareil au-delà du rang [after], par paquets. */
    suspend fun after(device: String, after: Long, limit: Int): List<PlayEventRow> = dao.after(device, after, limit)

    /** Range des écoutes reçues ; renvoie celles qu'on ne connaissait pas. */
    suspend fun apply(rows: List<PlayEventRow>): List<PlayEventRow> {
        val clean = rows.filter { it.device.isNotBlank() && it.seq > 0 }
        if (clean.isEmpty()) return emptyList()
        val ids = dao.insertAll(clean)
        return clean.filterIndexed { i, _ -> ids[i] != -1L }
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
