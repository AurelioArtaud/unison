//! Synchro de la bibliothèque avec le compte Unison : historique d'écoute, favoris et playlists.
pub mod merge;
pub mod remote;
pub mod resume;

use merge::{Linked, PlaylistAction, Remote};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;
use std::sync::Arc;
use unison_core::model::Track;
use unison_library::{Library, PlayEvent};
use unison_net::account::{Account, KEY, URL};

const PAGE: usize = 1000;
const CHUNK: usize = 500;

/// Ce qu'on retient d'une synchro à l'autre, pour un compte donné.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct State {
    user_id: String,
    favorites: BTreeSet<String>,
    playlists: BTreeMap<String, Linked>,
    /// Dernière écoute de cet appareil envoyée.
    pushed: i64,
    /// Dates serveur des écoutes reçues. On repart de l'avant-dernière : une écoute enregistrée pendant la
    /// synchro précédente n'est pas perdue, et les doublons sont ignorés.
    cursor: String,
    previous_cursor: String,
}

/// Ce qu'une synchro a changé sur cet appareil.
#[derive(Debug, Default, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Report {
    pub plays: usize,
    pub favorites: usize,
    pub playlists: usize,
}

impl Report {
    pub fn changed(&self) -> bool {
        self.plays + self.favorites + self.playlists > 0
    }
}

pub struct Syncer {
    account: Arc<Account>,
    library: Arc<Library>,
    state_path: PathBuf,
    device: String,
    rest: String,
    key: String,
    http: reqwest::Client,
    lock: tokio::sync::Mutex<()>,
    /// La dernière reprise faite ici : (appareil à qui on a pris l'écoute, quand).
    takeover: std::sync::Mutex<Option<(String, i64)>>,
}

impl Syncer {
    pub fn new(account: Arc<Account>, library: Arc<Library>, state_path: PathBuf, device: String) -> Self {
        Self::with_server(account, library, state_path, device, format!("{URL}/rest/v1"), KEY.into())
    }

    pub fn with_server(account: Arc<Account>, library: Arc<Library>, state_path: PathBuf, device: String, rest: String, key: String) -> Self {
        let http = reqwest::Client::builder().timeout(std::time::Duration::from_secs(30)).build().unwrap_or_default();
        Self { account, library, state_path, device, rest, key, http, lock: Default::default(), takeover: Default::default() }
    }

    /// Une synchro complète. Ne fait rien si l'on n'est pas connecté.
    pub async fn run(&self) -> Result<Report, String> {
        let _guard = self.lock.lock().await;
        let Some(user) = self.account.user_id().await else { return Ok(Report::default()) };
        let token = self.account.access_token().await.ok_or("Connexion au compte impossible pour l'instant")?;
        let mut state: State = std::fs::read_to_string(&self.state_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        if state.user_id != user {
            state = State { user_id: user, ..Default::default() };
        }
        let mut report = Report::default();
        // Chaque partie est enregistrée dès qu'elle a réussi.
        self.push_plays(&token, &mut state).await?;
        report.plays = self.pull_plays(&token, &mut state).await?;
        self.save(&state)?;
        report.favorites = self.sync_favorites(&token, &mut state).await?;
        self.save(&state)?;
        report.playlists = self.sync_playlists(&token, &mut state).await?;
        self.save(&state)?;
        Ok(report)
    }

    fn save(&self, state: &State) -> Result<(), String> {
        let body = serde_json::to_string(state).map_err(text)?;
        std::fs::write(&self.state_path, body).map_err(text)
    }

    // ---- reprise de lecture ----

    /// Dit au compte ce que joue cet appareil. Sans effet si l'on n'est pas connecté.
    pub async fn publish_playback(&self, now: &resume::Playing, device_name: &str) -> Result<(), String> {
        let Some(token) = self.account.access_token().await else { return Ok(()) };
        let mut track = serde_json::to_value(short(&now.track)).map_err(text)?;
        if let Some((from, at)) = self.takeover.lock().unwrap().clone() {
            track["takeoverFrom"] = json!(from);
            track["takeoverAt"] = json!(at);
        }
        let row = json!({
            "device": self.device, "device_name": cut(device_name, 64), "track": track,
            "position_ms": now.position_ms.max(0), "playing": now.playing, "changed_at": now_ms(),
        });
        self.upsert(&token, "playback_state", "user_id", "merge-duplicates", &[row]).await
    }

    /// Ce qu'un autre appareil du compte écoute, ou écoutait il y a peu.
    pub async fn remote_playback(&self) -> Result<Option<resume::Offer>, String> {
        let Some(token) = self.account.access_token().await else { return Ok(None) };
        let rows = self.get(&token, "playback_state", &[("select", "*".to_string())]).await?;
        Ok(rows.first().and_then(|r| {
            let remote = resume::Remote {
                device: string(r, "device"),
                device_name: string(r, "device_name"),
                track: serde_json::from_value(r["track"].clone()).ok()?,
                position_ms: number(r, "position_ms"),
                playing: flag(r, "playing"),
                changed_at: number(r, "changed_at"),
            };
            resume::offer(remote, &self.device, now_ms())
        }))
    }

    /// On vient de reprendre ici l'écoute de l'appareil `from` : il sera prié de se mettre en pause.
    pub fn take_over(&self, from: &str) {
        *self.takeover.lock().unwrap() = Some((from.to_owned(), now_ms()));
    }

    /// Un autre appareil a-t-il repris notre écoute depuis `after` ? Renvoie la date de cette reprise.
    pub async fn taken_over(&self, after: i64) -> Result<Option<i64>, String> {
        let Some(token) = self.account.access_token().await else { return Ok(None) };
        let rows = self.get(&token, "playback_state", &[("select", "device,track".to_string())]).await?;
        Ok(rows.first().and_then(|r| {
            let at = number(&r["track"], "takeoverAt");
            (string(r, "device") != self.device && string(&r["track"], "takeoverFrom") == self.device && at > after).then_some(at)
        }))
    }

    // ---- écoutes ----

    async fn push_plays(&self, token: &str, state: &mut State) -> Result<(), String> {
        loop {
            let events = self.library.local_events_after(state.pushed, CHUNK as i64).map_err(text)?;
            let Some(last) = events.last().map(|e| e.seq) else { return Ok(()) };
            let rows: Vec<Value> = events
                .iter()
                .filter(|e| !e.track.id.is_empty() && e.track.id.chars().count() <= 128 && e.played_at > 0)
                .map(|e| {
                    json!({
                        "device": self.device, "seq": e.seq, "track_id": e.track.id,
                        "title": cut(&e.track.title, 300), "artist": cut(&e.track.artist, 300), "album": cut(&e.track.album, 300),
                        "cover": cut(&e.track.cover, 600), "duration_ms": e.track.duration_ms.clamp(0, 86_400_000), "played_at": e.played_at,
                    })
                })
                .collect();
            self.upsert(token, "play_events", "user_id,device,seq", "ignore-duplicates", &rows).await?;
            state.pushed = last;
        }
    }

    async fn pull_plays(&self, token: &str, state: &mut State) -> Result<usize, String> {
        let since = state.previous_cursor.clone();
        let mut newest = state.cursor.clone();
        let mut added = 0;
        let mut offset = 0;
        loop {
            let mut query = vec![
                ("select", "*".to_string()),
                ("device", format!("neq.{}", self.device)),
                ("order", "synced_at,device,seq".into()),
                ("limit", PAGE.to_string()),
                ("offset", offset.to_string()),
            ];
            if !since.is_empty() {
                query.push(("synced_at", format!("gte.{since}")));
            }
            let rows: Vec<Value> = self.get(token, "play_events", &query).await?;
            for row in &rows {
                let event = PlayEvent {
                    device: string(row, "device"),
                    seq: number(row, "seq"),
                    track: track_of(row, "track_id", "duration_ms"),
                    played_at: number(row, "played_at"),
                };
                if self.library.merge_event(&event).map_err(text)? {
                    added += 1;
                }
                newest = string(row, "synced_at");
            }
            if rows.len() < PAGE {
                break;
            }
            offset += PAGE;
        }
        state.previous_cursor = std::mem::replace(&mut state.cursor, newest);
        Ok(added)
    }

    // ---- favoris ----

    async fn sync_favorites(&self, token: &str, state: &mut State) -> Result<usize, String> {
        let remote = self.get_all(token, "favorites", "track_id").await?;
        let remote: BTreeMap<String, Value> = remote.into_iter().map(|r| (string(&r, "track_id"), r)).collect();
        let local: BTreeMap<String, (Track, i64)> = self.library.favorite_rows().map_err(text)?.into_iter().map(|(t, at)| (t.id.clone(), (t, at))).collect();
        let plan = merge::favorites(
            &local.keys().cloned().collect(),
            &state.favorites,
            &remote.iter().map(|(id, r)| (id.clone(), !flag(r, "deleted"))).collect(),
        );
        let now = now_ms();
        let rows: Vec<Value> = plan
            .push
            .iter()
            .filter_map(|(id, deleted)| {
                let (track, added_at) = match local.get(id) {
                    Some((t, at)) => (t.clone(), *at),
                    None => {
                        let r = remote.get(id)?;
                        (track_of(r, "track_id", "duration_ms"), number(r, "added_at"))
                    }
                };
                Some(json!({
                    "track_id": track.id, "title": cut(&track.title, 300), "artist": cut(&track.artist, 300),
                    "album": cut(&track.album, 300), "cover": cut(&track.cover, 600),
                    "duration_ms": track.duration_ms.clamp(0, 86_400_000), "explicit": track.explicit,
                    "added_at": added_at, "deleted": deleted, "changed_at": now,
                }))
            })
            .collect();
        self.upsert(token, "favorites", "user_id,track_id", "merge-duplicates", &rows).await?;
        for id in &plan.add {
            if let Some(r) = remote.get(id) {
                self.library.put_favorite(&track_of(r, "track_id", "duration_ms"), number(r, "added_at")).map_err(text)?;
            }
        }
        for id in &plan.remove {
            self.library.remove_favorite(id).map_err(text)?;
        }
        state.favorites = plan.base;
        Ok(plan.add.len() + plan.remove.len())
    }

    // ---- playlists ----

    async fn sync_playlists(&self, token: &str, state: &mut State) -> Result<usize, String> {
        let remote_rows = self.get_all(token, "playlists", "id").await?;
        let by_id: BTreeMap<String, &Value> = remote_rows.iter().map(|r| (string(r, "id"), r)).collect();
        let remote: Vec<Remote> = remote_rows
            .iter()
            .map(|r| Remote {
                id: string(r, "id"),
                signature: signature(&string(r, "name"), &tracks_of(r)),
                deleted: flag(r, "deleted"),
                changed_at: number(r, "changed_at"),
            })
            .collect();
        let local: BTreeMap<i64, (String, i64, Vec<Track>)> =
            self.library.playlist_rows().map_err(text)?.into_iter().map(|(pid, name, at, tracks)| (pid, (name, at, tracks))).collect();
        let signatures = local.iter().map(|(pid, (name, _, tracks))| (*pid, signature(name, tracks))).collect();
        let actions = merge::playlists(&signatures, &state.playlists, &remote, new_uuid);

        let now = now_ms();
        let mut changed = 0;
        for action in actions {
            match action {
                PlaylistAction::Push { id, pid } => {
                    let (name, created_at, tracks) = &local[&pid];
                    let row = json!({
                        "id": id, "name": cut(name, 300), "tracks": tracks, "created_at": created_at,
                        "deleted": false, "changed_at": now,
                    });
                    self.upsert(token, "playlists", "user_id,id", "merge-duplicates", &[row]).await?;
                    state.playlists.insert(id, Linked { pid, signature: signature(name, tracks), changed_at: now });
                }
                PlaylistAction::PushDeleted { id } => {
                    let r = by_id[&id];
                    let row = json!({
                        "id": id, "name": string(r, "name"), "tracks": [], "created_at": number(r, "created_at"),
                        "deleted": true, "changed_at": now,
                    });
                    self.upsert(token, "playlists", "user_id,id", "merge-duplicates", &[row]).await?;
                    state.playlists.remove(&id);
                }
                PlaylistAction::Replace { id, pid } => {
                    self.write_remote(by_id[&id], Some(pid), state)?;
                    changed += 1;
                }
                PlaylistAction::Create { id } => {
                    self.write_remote(by_id[&id], None, state)?;
                    changed += 1;
                }
                PlaylistAction::DeleteLocal { pid } => {
                    self.library.delete_playlist(pid).map_err(text)?;
                    state.playlists.retain(|_, l| l.pid != pid);
                    changed += 1;
                }
                PlaylistAction::Link { id, pid } => {
                    let r = by_id[&id];
                    let linked = Linked { pid, signature: signature(&string(r, "name"), &tracks_of(r)), changed_at: number(r, "changed_at") };
                    state.playlists.insert(id, linked);
                }
            }
        }
        // Les liens vers des playlists supprimées des deux côtés ne servent plus.
        state.playlists.retain(|id, l| local.contains_key(&l.pid) || !by_id.get(id).is_some_and(|r| flag(r, "deleted")));
        Ok(changed)
    }

    fn write_remote(&self, r: &Value, pid: Option<i64>, state: &mut State) -> Result<(), String> {
        let name = string(r, "name");
        let tracks = tracks_of(r);
        let pid = self.library.write_playlist(pid, &name, number(r, "created_at"), &tracks).map_err(text)?;
        state.playlists.insert(string(r, "id"), Linked { pid, signature: signature(&name, &tracks), changed_at: number(r, "changed_at") });
        Ok(())
    }

    // ---- requêtes ----

    async fn get(&self, token: &str, table: &str, query: &[(&str, String)]) -> Result<Vec<Value>, String> {
        let res = self.http.get(format!("{}/{table}", self.rest)).header("apikey", &self.key).bearer_auth(token).query(query).send().await.map_err(offline)?;
        if !res.status().is_success() {
            return Err(format!("Le serveur a refusé la synchro ({table}, erreur {})", res.status().as_u16()));
        }
        res.json().await.map_err(offline)
    }

    async fn get_all(&self, token: &str, table: &str, order: &str) -> Result<Vec<Value>, String> {
        let mut all = vec![];
        loop {
            let query = [("select", "*".to_string()), ("order", order.to_string()), ("limit", PAGE.to_string()), ("offset", all.len().to_string())];
            let page = self.get(token, table, &query).await?;
            let full = page.len() == PAGE;
            all.extend(page);
            if !full {
                return Ok(all);
            }
        }
    }

    async fn upsert(&self, token: &str, table: &str, conflict: &str, resolution: &str, rows: &[Value]) -> Result<(), String> {
        for chunk in rows.chunks(CHUNK) {
            let res = self
                .http
                .post(format!("{}/{table}", self.rest))
                .query(&[("on_conflict", conflict)])
                .header("apikey", &self.key)
                .header("Prefer", format!("resolution={resolution},return=minimal"))
                .bearer_auth(token)
                .json(chunk)
                .send()
                .await
                .map_err(offline)?;
            if !res.status().is_success() {
                return Err(format!("Le serveur a refusé la synchro ({table}, erreur {})", res.status().as_u16()));
            }
        }
        Ok(())
    }
}

fn offline(_: reqwest::Error) -> String {
    "Serveur injoignable. Vérifie ta connexion.".into()
}

fn text<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

fn now_ms() -> i64 {
    unison_core::session_logic::system_now()
}

fn cut(s: &str, max: usize) -> String {
    s.chars().take(max).collect()
}

fn string(v: &Value, key: &str) -> String {
    v[key].as_str().unwrap_or_default().to_owned()
}

fn number(v: &Value, key: &str) -> i64 {
    v[key].as_i64().unwrap_or(0)
}

fn flag(v: &Value, key: &str) -> bool {
    v[key].as_bool().unwrap_or(false)
}

fn track_of(v: &Value, id: &str, duration: &str) -> Track {
    Track {
        id: string(v, id),
        title: string(v, "title"),
        artist: string(v, "artist"),
        album: string(v, "album"),
        cover: string(v, "cover"),
        duration_ms: number(v, duration),
        explicit: flag(v, "explicit"),
    }
}

/// Les titres d'une playlist du serveur ; une entrée illisible est ignorée.
fn tracks_of(row: &Value) -> Vec<Track> {
    row["tracks"].as_array().map(|a| a.iter().filter_map(|t| serde_json::from_value(t.clone()).ok()).collect()).unwrap_or_default()
}

/// Le titre tel qu'il est enregistré pour la reprise : la base limite sa taille.
fn short(t: &Track) -> Track {
    Track { title: cut(&t.title, 300), artist: cut(&t.artist, 300), album: cut(&t.album, 300), cover: cut(&t.cover, 600), ..t.clone() }
}

/// Ce qui fait qu'une playlist a changé : son nom, ses titres et leur ordre.
fn signature(name: &str, tracks: &[Track]) -> String {
    let mut s = cut(name, 300);
    for t in tracks {
        s.push('\n');
        s.push_str(&t.id);
    }
    s
}

fn new_uuid() -> String {
    use rand::Rng;
    let n: u128 = rand::rng().random();
    let n = (n & !(0xf << 76) & !(0x3 << 62)) | (0x4 << 76) | (0x2 << 62);
    let h = format!("{n:032x}");
    format!("{}-{}-{}-{}-{}", &h[..8], &h[8..12], &h[12..16], &h[16..20], &h[20..])
}
