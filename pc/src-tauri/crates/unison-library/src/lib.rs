//! Bibliothèque locale : favoris, historique, playlists, albums enregistrés, artistes suivis, téléchargements.
//! Même schéma que la base Room (v5) de l'app Android.
pub mod local;

use rusqlite::{params, Connection, OptionalExtension, Row};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::sync::Mutex;
use unison_core::frecency::{self, ContextRow, PlayContext};
use unison_core::model::Track;

#[derive(Debug, thiserror::Error)]
pub enum LibError {
    #[error("base de données : {0}")]
    Db(#[from] rusqlite::Error),
}
pub type Result<T> = std::result::Result<T, LibError>;

const TRACK_COLS: &str = "trackId, title, artist, album, cover, durationMs, explicit";

const SCHEMA: &str = "
CREATE TABLE IF NOT EXISTS favorite (trackId TEXT NOT NULL PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, explicit INTEGER NOT NULL, addedAt INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS history (trackId TEXT NOT NULL PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, explicit INTEGER NOT NULL, playedAt INTEGER NOT NULL, plays INTEGER NOT NULL, heat REAL NOT NULL DEFAULT 0, heatAt INTEGER NOT NULL DEFAULT 0, ctx TEXT);
CREATE TABLE IF NOT EXISTS play_context (key TEXT NOT NULL PRIMARY KEY, kind TEXT NOT NULL, title TEXT NOT NULL, subtitle TEXT NOT NULL, thumbnail TEXT NOT NULL, lastAt INTEGER NOT NULL, heat REAL NOT NULL, heatAt INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS playlist (pid INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, name TEXT NOT NULL, createdAt INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS playlist_track (rowId INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, pid INTEGER NOT NULL, position INTEGER NOT NULL, trackId TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, explicit INTEGER NOT NULL);
CREATE INDEX IF NOT EXISTS index_playlist_track_pid ON playlist_track (pid);
CREATE TABLE IF NOT EXISTS saved (browseId TEXT NOT NULL PRIMARY KEY, title TEXT NOT NULL, subtitle TEXT NOT NULL, thumbnail TEXT NOT NULL, isAlbum INTEGER NOT NULL, addedAt INTEGER NOT NULL);
CREATE TABLE IF NOT EXISTS download (trackId TEXT NOT NULL PRIMARY KEY, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, explicit INTEGER NOT NULL, state INTEGER NOT NULL, bytes INTEGER NOT NULL, totalBytes INTEGER NOT NULL, itag INTEGER NOT NULL, loudnessDb REAL, addedAt INTEGER NOT NULL, sourceId TEXT NOT NULL DEFAULT 'yt', codec TEXT, bitrateKbps INTEGER, sampleRate INTEGER, bitDepth INTEGER);
CREATE TABLE IF NOT EXISTS subscription (browseId TEXT NOT NULL PRIMARY KEY, name TEXT NOT NULL, thumbnail TEXT NOT NULL, addedAt INTEGER NOT NULL);
";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistSummary {
    pub pid: i64,
    pub name: String,
    pub count: i64,
    pub cover: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct PlaylistTrack {
    pub row_id: i64,
    pub track: Track,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Saved {
    pub browse_id: String,
    pub title: String,
    pub subtitle: String,
    pub thumbnail: String,
    pub is_album: bool,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Subscription {
    pub browse_id: String,
    pub name: String,
    pub thumbnail: String,
    pub added_at: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct HistoryEntry {
    pub track: Track,
    pub played_at: i64,
    pub plays: i64,
    pub heat: f64,
    pub heat_at: i64,
    pub ctx: Option<String>,
}

/// Une écoute datée, pour le Wrapped (l'historique ne garde qu'une ligne par titre).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct WrappedPlay {
    pub track_id: String,
    pub title: String,
    pub artist: String,
    pub album: String,
    pub cover: String,
    pub duration_ms: i64,
    pub played_at: i64,
}

pub mod download_state {
    pub const QUEUED: i64 = 0;
    pub const DOWNLOADING: i64 = 1;
    pub const PAUSED: i64 = 2;
    pub const DONE: i64 = 3;
    pub const FAILED: i64 = 4;
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "camelCase")]
pub struct Download {
    pub track: Track,
    pub state: i64,
    pub bytes: i64,
    pub total_bytes: i64,
    pub itag: i64,
    pub added_at: i64,
}

/// Une écoute datée, pour la synchro entre appareils. `device` vide : faite sur cet ordinateur, et son rang est
/// alors son numéro de ligne.
#[derive(Debug, Clone, PartialEq)]
pub struct PlayEvent {
    pub device: String,
    pub seq: i64,
    pub track: Track,
    pub played_at: i64,
}

const EVENT_SCHEMA: &str = "
CREATE TABLE play_event (id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, device TEXT NOT NULL DEFAULT '', seq INTEGER, trackId TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, playedAt INTEGER NOT NULL);
CREATE UNIQUE INDEX index_play_event_device_seq ON play_event (device, seq);
CREATE INDEX index_play_event_playedAt ON play_event (playedAt);
INSERT INTO play_event (trackId, title, artist, album, cover, durationMs, playedAt) SELECT trackId, title, artist, album, cover, durationMs, playedAt FROM history ORDER BY playedAt;
";

pub struct Library {
    db: Mutex<Connection>,
    /// Compte les changements faits ici (pas ceux reçus par la synchro) : ils sont à envoyer sans attendre.
    revision: std::sync::atomic::AtomicU64,
}

fn track_of(r: &Row, o: usize) -> rusqlite::Result<Track> {
    Ok(Track {
        id: r.get(o)?,
        title: r.get(o + 1)?,
        artist: r.get(o + 2)?,
        album: r.get(o + 3)?,
        cover: r.get(o + 4)?,
        duration_ms: r.get(o + 5)?,
        explicit: r.get::<_, i64>(o + 6)? != 0,
    })
}

fn now() -> i64 {
    unison_core::session_logic::system_now()
}

impl Library {
    pub fn open(path: &Path) -> Result<Self> {
        if let Some(p) = path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        Self::init(Connection::open(path)?)
    }

    pub fn in_memory() -> Result<Self> {
        Self::init(Connection::open_in_memory()?)
    }

    fn init(c: Connection) -> Result<Self> {
        c.pragma_update(None, "journal_mode", "WAL").ok();
        c.execute_batch(SCHEMA)?;
        // Le journal des écoutes démarre avec ce que l'historique connaît déjà.
        let has_events: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE name = 'play_event'", [], |r| r.get(0))?;
        if has_events == 0 {
            c.execute_batch(&format!("BEGIN;{EVENT_SCHEMA}COMMIT;"))?;
        } else {
            // A first version of the Wrapped created play_event without device/seq: add them in place.
            let has_device: i64 = c.query_row("SELECT COUNT(*) FROM pragma_table_info('play_event') WHERE name = 'device'", [], |r| r.get(0))?;
            if has_device == 0 {
                c.execute_batch(
                    "BEGIN;
                     ALTER TABLE play_event ADD COLUMN device TEXT NOT NULL DEFAULT '';
                     ALTER TABLE play_event ADD COLUMN seq INTEGER;
                     CREATE UNIQUE INDEX IF NOT EXISTS index_play_event_device_seq ON play_event (device, seq);
                     CREATE INDEX IF NOT EXISTS index_play_event_playedAt ON play_event (playedAt);
                     COMMIT;",
                )?;
            }
        }
        Ok(Self { db: Mutex::new(c), revision: Default::default() })
    }

    fn with<T>(&self, f: impl FnOnce(&Connection) -> rusqlite::Result<T>) -> Result<T> {
        Ok(f(&self.db.lock().unwrap())?)
    }

    pub fn revision(&self) -> u64 {
        self.revision.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn edited<T>(&self, result: Result<T>) -> Result<T> {
        if result.is_ok() {
            self.revision.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
        result
    }

    // ---- favoris ----

    pub fn favorites(&self) -> Result<Vec<Track>> {
        self.with(|c| {
            let mut s = c.prepare(&format!("SELECT {TRACK_COLS} FROM favorite ORDER BY addedAt DESC"))?;
            s.query_map([], |r| track_of(r, 0))?.collect()
        })
    }

    pub fn favorite_ids(&self) -> Result<Vec<String>> {
        self.with(|c| c.prepare("SELECT trackId FROM favorite")?.query_map([], |r| r.get(0))?.collect())
    }

    pub fn is_favorite(&self, id: &str) -> Result<bool> {
        self.with(|c| c.query_row("SELECT COUNT(*) FROM favorite WHERE trackId = ?", [id], |r| r.get::<_, i64>(0)).map(|n| n > 0))
    }

    /// Ajoute ou retire des favoris ; renvoie vrai si le titre en fait désormais partie.
    pub fn toggle_favorite(&self, t: &Track) -> Result<bool> {
        self.edited(self.toggle_favorite_inner(t))
    }

    fn toggle_favorite_inner(&self, t: &Track) -> Result<bool> {
        if self.is_favorite(&t.id)? {
            self.with(|c| c.execute("DELETE FROM favorite WHERE trackId = ?", [&t.id]))?;
            Ok(false)
        } else {
            self.add_favorites(std::slice::from_ref(t))?;
            Ok(true)
        }
    }

    pub fn add_favorites(&self, tracks: &[Track]) -> Result<()> {
        self.edited(self.add_favorites_inner(tracks))
    }

    fn add_favorites_inner(&self, tracks: &[Track]) -> Result<()> {
        self.with(|c| {
            let t0 = now();
            for (i, t) in tracks.iter().enumerate() {
                c.execute(
                    "INSERT OR IGNORE INTO favorite VALUES (?,?,?,?,?,?,?,?)",
                    params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64, t0 - i as i64],
                )?;
            }
            Ok(())
        })
    }

    // ---- historique ----

    /// Note une écoute : historique du titre et chaleur du contexte d'où on l'a lancé.
    pub fn record_play(&self, t: &Track, ctx: Option<&PlayContext>, radio: bool) -> Result<()> {
        self.edited(self.record_play_inner(t, ctx, radio))
    }

    fn record_play_inner(&self, t: &Track, ctx: Option<&PlayContext>, radio: bool) -> Result<()> {
        let now = now();
        let key = if radio { Some(frecency::RADIO.to_string()) } else { ctx.map(|c| c.key.clone()) };
        self.with(|c| {
            c.execute(
                "INSERT INTO play_event (trackId, title, artist, album, cover, durationMs, playedAt) VALUES (?,?,?,?,?,?,?)",
                params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, now],
            )?;
            let old: Option<(i64, f64, i64)> = c
                .query_row("SELECT plays, heat, heatAt FROM history WHERE trackId = ?", [&t.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))
                .optional()?;
            let (plays, heat, heat_at) = old.unwrap_or((0, 0.0, now));
            c.execute(
                "INSERT OR REPLACE INTO history VALUES (?,?,?,?,?,?,?,?,?,?,?,?)",
                params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64, now, plays + 1, frecency::bump(heat, heat_at, now), now, key],
            )?;
            if let (Some(ctx), false) = (ctx, radio) {
                let row = Self::context_row(c, &ctx.key)?;
                let n = frecency::touch(row.as_ref(), ctx, now);
                c.execute(
                    "INSERT OR REPLACE INTO play_context VALUES (?,?,?,?,?,?,?,?)",
                    params![n.ctx.key, n.ctx.kind, n.ctx.title, n.ctx.subtitle, n.ctx.thumbnail, n.last_at, n.heat, n.heat_at],
                )?;
            }
            c.execute("DELETE FROM history WHERE trackId NOT IN (SELECT trackId FROM history ORDER BY playedAt DESC LIMIT 500)", [])?;
            c.execute("DELETE FROM play_context WHERE key NOT IN (SELECT key FROM play_context ORDER BY lastAt DESC LIMIT 60)", [])?;
            Ok(())
        })
    }

    fn context_row(c: &Connection, key: &str) -> rusqlite::Result<Option<ContextRow>> {
        c.query_row("SELECT key, kind, title, subtitle, thumbnail, lastAt, heat, heatAt FROM play_context WHERE key = ?", [key], Self::ctx_of).optional()
    }

    fn ctx_of(r: &Row) -> rusqlite::Result<ContextRow> {
        Ok(ContextRow {
            ctx: PlayContext { key: r.get(0)?, kind: r.get(1)?, title: r.get(2)?, subtitle: r.get(3)?, thumbnail: r.get(4)? },
            last_at: r.get(5)?,
            heat: r.get(6)?,
            heat_at: r.get(7)?,
        })
    }

    pub fn contexts(&self, limit: i64) -> Result<Vec<ContextRow>> {
        self.with(|c| {
            c.prepare("SELECT key, kind, title, subtitle, thumbnail, lastAt, heat, heatAt FROM play_context ORDER BY lastAt DESC LIMIT ?")?
                .query_map([limit], Self::ctx_of)?
                .collect()
        })
    }

    pub fn history(&self, limit: i64) -> Result<Vec<HistoryEntry>> {
        self.with(|c| {
            c.prepare(&format!("SELECT {TRACK_COLS}, playedAt, plays, heat, heatAt, ctx FROM history ORDER BY playedAt DESC LIMIT ?"))?
                .query_map([limit], |r| {
                    Ok(HistoryEntry { track: track_of(r, 0)?, played_at: r.get(7)?, plays: r.get(8)?, heat: r.get(9)?, heat_at: r.get(10)?, ctx: r.get(11)? })
                })?
                .collect()
        })
    }

    pub fn most_played(&self, limit: i64) -> Result<Vec<Track>> {
        self.with(|c| {
            c.prepare(&format!("SELECT {TRACK_COLS} FROM history WHERE plays >= 2 ORDER BY plays DESC, playedAt DESC LIMIT ?"))?
                .query_map([limit], |r| track_of(r, 0))?
                .collect()
        })
    }

    /// Toutes les écoutes, de la plus ancienne à la plus récente.
    pub fn play_events(&self) -> Result<Vec<WrappedPlay>> {
        self.with(|c| {
            c.prepare("SELECT trackId, title, artist, album, cover, durationMs, playedAt FROM play_event ORDER BY playedAt, id")?
                .query_map([], |r| {
                    Ok(WrappedPlay { track_id: r.get(0)?, title: r.get(1)?, artist: r.get(2)?, album: r.get(3)?, cover: r.get(4)?, duration_ms: r.get(5)?, played_at: r.get(6)? })
                })?
                .collect()
        })
    }

    pub fn clear_history(&self) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM history", [])?;
            c.execute("DELETE FROM play_event", [])?;
            c.execute("DELETE FROM play_context", [])?;
            Ok(())
        })
    }

    // ---- synchro entre appareils ----

    /// Les écoutes faites sur cet ordinateur au-delà du rang `after`.
    pub fn local_events_after(&self, after: i64, limit: i64) -> Result<Vec<PlayEvent>> {
        self.with(|c| {
            c.prepare("SELECT id, trackId, title, artist, album, cover, durationMs, playedAt FROM play_event WHERE device = '' AND id > ? ORDER BY id LIMIT ?")?
                .query_map([after, limit], |r| {
                    Ok(PlayEvent {
                        device: String::new(),
                        seq: r.get(0)?,
                        track: Track { id: r.get(1)?, title: r.get(2)?, artist: r.get(3)?, album: r.get(4)?, cover: r.get(5)?, duration_ms: r.get(6)?, explicit: false },
                        played_at: r.get(7)?,
                    })
                })?
                .collect()
        })
    }

    /// Range une écoute faite sur un autre appareil ; si elle est nouvelle, elle compte dans l'historique sans
    /// toucher au contexte d'écoute, propre à cet ordinateur. Renvoie vrai si elle était inconnue.
    pub fn merge_event(&self, e: &PlayEvent) -> Result<bool> {
        let t = &e.track;
        let at = e.played_at;
        self.with(|c| {
            let added = c.execute(
                "INSERT OR IGNORE INTO play_event (device, seq, trackId, title, artist, album, cover, durationMs, playedAt) VALUES (?,?,?,?,?,?,?,?,?)",
                params![e.device, e.seq, t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, at],
            )?;
            if added == 0 {
                return Ok(false);
            }
            let old: Option<(i64, i64, f64, i64)> = c
                .query_row("SELECT playedAt, plays, heat, heatAt FROM history WHERE trackId = ?", [&t.id], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)))
                .optional()?;
            match old {
                None => {
                    c.execute(
                        "INSERT INTO history VALUES (?,?,?,?,?,?,?,?,1,1.0,?,NULL)",
                        params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64, at, at],
                    )?;
                }
                Some((played_at, plays, heat, heat_at)) => {
                    let heat = if at >= heat_at { frecency::bump(heat, heat_at, at) } else { heat };
                    c.execute(
                        "UPDATE history SET playedAt = ?, plays = ?, heat = ?, heatAt = ? WHERE trackId = ?",
                        params![played_at.max(at), plays + 1, heat, heat_at.max(at), t.id],
                    )?;
                }
            }
            c.execute("DELETE FROM history WHERE trackId NOT IN (SELECT trackId FROM history ORDER BY playedAt DESC LIMIT 500)", [])?;
            Ok(true)
        })
    }

    /// Les favoris avec leur date d'ajout.
    pub fn favorite_rows(&self) -> Result<Vec<(Track, i64)>> {
        self.with(|c| {
            c.prepare(&format!("SELECT {TRACK_COLS}, addedAt FROM favorite"))?
                .query_map([], |r| Ok((track_of(r, 0)?, r.get(7)?)))?
                .collect()
        })
    }

    pub fn put_favorite(&self, t: &Track, added_at: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO favorite VALUES (?,?,?,?,?,?,?,?)",
                params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64, added_at],
            )
            .map(|_| ())
        })
    }

    pub fn remove_favorite(&self, id: &str) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM favorite WHERE trackId = ?", [id]).map(|_| ()))
    }

    /// Toutes les playlists : identifiant, nom, date de création et titres dans l'ordre.
    pub fn playlist_rows(&self) -> Result<Vec<(i64, String, i64, Vec<Track>)>> {
        let heads: Vec<(i64, String, i64)> = self.with(|c| {
            c.prepare("SELECT pid, name, createdAt FROM playlist")?.query_map([], |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)))?.collect()
        })?;
        heads
            .into_iter()
            .map(|(pid, name, at)| Ok((pid, name, at, self.playlist_tracks(pid)?.into_iter().map(|p| p.track).collect())))
            .collect()
    }

    /// Écrit une playlist reçue d'un autre appareil : la remplace si `pid` est donné, sinon la crée.
    pub fn write_playlist(&self, pid: Option<i64>, name: &str, created_at: i64, tracks: &[Track]) -> Result<i64> {
        let mut db = self.db.lock().unwrap();
        let tx = db.transaction()?;
        let pid = match pid {
            Some(pid) => {
                tx.execute("UPDATE playlist SET name = ? WHERE pid = ?", params![name, pid])?;
                tx.execute("DELETE FROM playlist_track WHERE pid = ?", [pid])?;
                pid
            }
            None => {
                tx.execute("INSERT INTO playlist (name, createdAt) VALUES (?, ?)", params![name, created_at])?;
                tx.last_insert_rowid()
            }
        };
        for (i, t) in tracks.iter().enumerate() {
            tx.execute(
                "INSERT INTO playlist_track (pid, position, trackId, title, artist, album, cover, durationMs, explicit) VALUES (?,?,?,?,?,?,?,?,?)",
                params![pid, i as i64 + 1, t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64],
            )?;
        }
        tx.commit()?;
        Ok(pid)
    }

    // ---- playlists ----

    pub fn create_playlist(&self, name: &str) -> Result<i64> {
        self.edited(self.create_playlist_inner(name))
    }

    fn create_playlist_inner(&self, name: &str) -> Result<i64> {
        self.with(|c| {
            c.execute("INSERT INTO playlist (name, createdAt) VALUES (?, ?)", params![name.trim(), now()])?;
            Ok(c.last_insert_rowid())
        })
    }

    pub fn rename_playlist(&self, pid: i64, name: &str) -> Result<()> {
        self.edited(self.rename_playlist_inner(pid, name))
    }

    fn rename_playlist_inner(&self, pid: i64, name: &str) -> Result<()> {
        self.with(|c| c.execute("UPDATE playlist SET name = ? WHERE pid = ?", params![name.trim(), pid]).map(|_| ()))
    }

    pub fn delete_playlist(&self, pid: i64) -> Result<()> {
        self.edited(self.delete_playlist_inner(pid))
    }

    fn delete_playlist_inner(&self, pid: i64) -> Result<()> {
        self.with(|c| {
            c.execute("DELETE FROM playlist_track WHERE pid = ?", [pid])?;
            c.execute("DELETE FROM playlist WHERE pid = ?", [pid])?;
            c.execute("DELETE FROM play_context WHERE key = ?", [format!("p:{pid}")])?;
            Ok(())
        })
    }

    pub fn playlists(&self) -> Result<Vec<PlaylistSummary>> {
        self.with(|c| {
            c.prepare(
                "SELECT p.pid, p.name, (SELECT COUNT(*) FROM playlist_track t WHERE t.pid = p.pid), \
                 (SELECT t.cover FROM playlist_track t WHERE t.pid = p.pid ORDER BY t.position LIMIT 1) \
                 FROM playlist p ORDER BY p.createdAt DESC",
            )?
            .query_map([], |r| Ok(PlaylistSummary { pid: r.get(0)?, name: r.get(1)?, count: r.get(2)?, cover: r.get(3)? }))?
            .collect()
        })
    }

    pub fn playlist(&self, pid: i64) -> Result<Option<PlaylistSummary>> {
        Ok(self.playlists()?.into_iter().find(|p| p.pid == pid))
    }

    pub fn playlist_tracks(&self, pid: i64) -> Result<Vec<PlaylistTrack>> {
        self.with(|c| {
            c.prepare(&format!("SELECT rowId, {TRACK_COLS} FROM playlist_track WHERE pid = ? ORDER BY position"))?
                .query_map([pid], |r| Ok(PlaylistTrack { row_id: r.get(0)?, track: track_of(r, 1)? }))?
                .collect()
        })
    }

    /// Ajoute les titres absents de la playlist ; renvoie le nombre ajouté.
    pub fn append_to_playlist(&self, pid: i64, tracks: &[Track]) -> Result<usize> {
        self.edited(self.append_to_playlist_inner(pid, tracks))
    }

    fn append_to_playlist_inner(&self, pid: i64, tracks: &[Track]) -> Result<usize> {
        self.with(|c| {
            let mut pos: i64 = c.query_row("SELECT COALESCE(MAX(position), 0) FROM playlist_track WHERE pid = ?", [pid], |r| r.get(0))?;
            let mut seen = std::collections::HashSet::new();
            let mut added = 0;
            for t in tracks {
                if !seen.insert(t.id.clone()) {
                    continue;
                }
                let n: i64 = c.query_row("SELECT COUNT(*) FROM playlist_track WHERE pid = ? AND trackId = ?", params![pid, t.id], |r| r.get(0))?;
                if n > 0 {
                    continue;
                }
                pos += 1;
                c.execute(
                    "INSERT INTO playlist_track (pid, position, trackId, title, artist, album, cover, durationMs, explicit) VALUES (?,?,?,?,?,?,?,?,?)",
                    params![pid, pos, t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64],
                )?;
                added += 1;
            }
            Ok(added)
        })
    }

    pub fn remove_playlist_track(&self, row_id: i64) -> Result<()> {
        self.edited(self.remove_playlist_track_inner(row_id))
    }

    fn remove_playlist_track_inner(&self, row_id: i64) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM playlist_track WHERE rowId = ?", [row_id]).map(|_| ()))
    }

    /// Déplace la ligne `row_id` à l'index `to` (0 = tête) de sa playlist.
    pub fn move_playlist_track(&self, row_id: i64, to: usize) -> Result<()> {
        self.edited(self.move_playlist_track_inner(row_id, to))
    }

    fn move_playlist_track_inner(&self, row_id: i64, to: usize) -> Result<()> {
        self.with(|c| {
            let pid: i64 = c.query_row("SELECT pid FROM playlist_track WHERE rowId = ?", [row_id], |r| r.get(0))?;
            let mut ids: Vec<i64> = c.prepare("SELECT rowId FROM playlist_track WHERE pid = ? ORDER BY position")?.query_map([pid], |r| r.get(0))?.collect::<rusqlite::Result<_>>()?;
            ids.retain(|i| *i != row_id);
            ids.insert(to.min(ids.len()), row_id);
            for (i, id) in ids.iter().enumerate() {
                c.execute("UPDATE playlist_track SET position = ? WHERE rowId = ?", params![i as i64 + 1, id])?;
            }
            Ok(())
        })
    }

    // ---- albums / playlists YouTube enregistrés ----

    pub fn save(&self, s: &Saved) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT OR REPLACE INTO saved VALUES (?,?,?,?,?,?)",
                params![s.browse_id, s.title, s.subtitle, s.thumbnail, s.is_album as i64, if s.added_at > 0 { s.added_at } else { now() }],
            )
            .map(|_| ())
        })
    }

    pub fn unsave(&self, browse_id: &str) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM saved WHERE browseId = ?", [browse_id]).map(|_| ()))
    }

    pub fn saved(&self) -> Result<Vec<Saved>> {
        self.with(|c| {
            c.prepare("SELECT browseId, title, subtitle, thumbnail, isAlbum, addedAt FROM saved ORDER BY addedAt DESC")?
                .query_map([], |r| {
                    Ok(Saved { browse_id: r.get(0)?, title: r.get(1)?, subtitle: r.get(2)?, thumbnail: r.get(3)?, is_album: r.get::<_, i64>(4)? != 0, added_at: r.get(5)? })
                })?
                .collect()
        })
    }

    // ---- artistes suivis ----

    pub fn subscribe(&self, browse_id: &str, name: &str, thumbnail: &str) -> Result<()> {
        self.with(|c| c.execute("INSERT OR IGNORE INTO subscription VALUES (?,?,?,?)", params![browse_id, name, thumbnail, now()]).map(|_| ()))
    }

    pub fn unsubscribe(&self, browse_id: &str) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM subscription WHERE browseId = ?", [browse_id]).map(|_| ()))
    }

    pub fn subscriptions(&self) -> Result<Vec<Subscription>> {
        self.with(|c| {
            c.prepare("SELECT browseId, name, thumbnail, addedAt FROM subscription ORDER BY addedAt DESC")?
                .query_map([], |r| Ok(Subscription { browse_id: r.get(0)?, name: r.get(1)?, thumbnail: r.get(2)?, added_at: r.get(3)? }))?
                .collect()
        })
    }

    // ---- téléchargements ----

    pub fn upsert_download(&self, t: &Track, state: i64, bytes: i64, total: i64, itag: i64) -> Result<()> {
        self.with(|c| {
            c.execute(
                "INSERT INTO download (trackId, title, artist, album, cover, durationMs, explicit, state, bytes, totalBytes, itag, addedAt) VALUES (?,?,?,?,?,?,?,?,?,?,?,?) \
                 ON CONFLICT(trackId) DO UPDATE SET state=excluded.state, bytes=excluded.bytes, totalBytes=excluded.totalBytes, itag=excluded.itag",
                params![t.id, t.title, t.artist, t.album, t.cover, t.duration_ms, t.explicit as i64, state, bytes, total, itag, now()],
            )
            .map(|_| ())
        })
    }

    pub fn downloads(&self) -> Result<Vec<Download>> {
        self.with(|c| {
            c.prepare(&format!("SELECT {TRACK_COLS}, state, bytes, totalBytes, itag, addedAt FROM download ORDER BY addedAt DESC"))?
                .query_map([], |r| {
                    Ok(Download { track: track_of(r, 0)?, state: r.get(7)?, bytes: r.get(8)?, total_bytes: r.get(9)?, itag: r.get(10)?, added_at: r.get(11)? })
                })?
                .collect()
        })
    }

    pub fn delete_download(&self, id: &str) -> Result<()> {
        self.with(|c| c.execute("DELETE FROM download WHERE trackId = ?", [id]).map(|_| ()))
    }

    /// Cherche dans les favoris, playlists, historique et téléchargements (sans doublon).
    pub fn search_tracks(&self, q: &str, limit: usize) -> Result<Vec<Track>> {
        let like = format!("%{}%", q.trim().replace('%', ""));
        self.with(|c| {
            let mut out: Vec<Track> = vec![];
            let mut seen = std::collections::HashSet::new();
            for table in ["favorite", "playlist_track", "history", "download"] {
                let sql = format!("SELECT {TRACK_COLS} FROM {table} WHERE title LIKE ?1 OR artist LIKE ?1 OR album LIKE ?1 LIMIT 200");
                for t in c.prepare(&sql)?.query_map([&like], |r| track_of(r, 0))? {
                    let t = t?;
                    if seen.insert(t.id.clone()) {
                        out.push(t);
                    }
                }
            }
            out.truncate(limit);
            Ok(out)
        })
    }
}
