//! Discord Rich Presence : « Écoute Unison » avec titre, artiste, pochette et progression.
//! Nécessite l'identifiant d'une application créée sur discord.com/developers (son nom s'affiche dans le statut).
use discord_rich_presence::activity::{Activity, ActivityType, Assets, Button, Party, StatusDisplayType, Timestamps};
use discord_rich_presence::{DiscordIpc, DiscordIpcClient};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Mutex;
use std::time::{Duration, Instant};
use unison_core::session_logic::system_now;
use unison_session::UiEvent;

#[derive(Clone, Debug, PartialEq)]
struct Now {
    id: String,
    title: String,
    artist: String,
    album: String,
    cover: String,
    duration_ms: i64,
    pos_ms: i64,
    playing: bool,
    listeners: usize,
}

enum Msg {
    Config { enabled: bool, app_id: String },
    Show(Now),
    Clear,
}

struct Last {
    uid: Option<String>,
    playing: bool,
    pos_ms: i64,
    at: Instant,
    listeners: usize,
    now: Option<Now>,
}

pub struct Presence {
    tx: Sender<Msg>,
    last: Mutex<Last>,
}

fn activity<'a>(n: &'a Now, link: &'a str, details: &'a str, state: &'a str) -> Activity<'a> {
    let mut a = Activity::new()
        .activity_type(ActivityType::Listening)
        .status_display_type(StatusDisplayType::State)
        .details(details)
        .state(state);
    if n.cover.starts_with("https://") && n.cover.len() < 250 {
        a = a.assets(Assets::new().large_image(n.cover.as_str()).large_text(n.album.as_str()));
    }
    if n.playing {
        let start = system_now() - n.pos_ms;
        let mut ts = Timestamps::new().start(start);
        if n.duration_ms > 0 {
            ts = ts.end(start + n.duration_ms);
        }
        a = a.timestamps(ts);
    }
    if n.listeners > 1 {
        a = a.party(Party::new().size([n.listeners as i32, n.listeners as i32]));
    }
    a.buttons(vec![Button::new("Écouter sur YouTube Music", link)])
}

fn worker(rx: mpsc::Receiver<Msg>) {
    let mut cfg: Option<(bool, String)> = None;
    let mut client: Option<DiscordIpcClient> = None;
    let mut pending: Option<Now> = None;
    let mut retry_at = Instant::now();
    loop {
        match rx.recv_timeout(Duration::from_secs(5)) {
            Ok(Msg::Config { enabled, app_id }) => {
                if cfg.as_ref().map(|c| (&c.0, &c.1)) != Some((&enabled, &app_id)) {
                    if let Some(mut c) = client.take() {
                        let _ = c.clear_activity();
                        let _ = c.close();
                    }
                    cfg = Some((enabled, app_id));
                    retry_at = Instant::now();
                }
            }
            Ok(Msg::Show(n)) => pending = Some(n),
            Ok(Msg::Clear) => {
                pending = None;
                if let Some(c) = client.as_mut() {
                    let _ = c.clear_activity();
                }
                continue;
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        let Some((true, app_id)) = cfg.clone() else {
            if let Some(mut c) = client.take() {
                let _ = c.clear_activity();
                let _ = c.close();
            }
            continue;
        };
        if app_id.trim().is_empty() {
            continue;
        }
        if client.is_none() && Instant::now() >= retry_at {
            match DiscordIpcClient::new(app_id.trim()) {
                c => {
                    let mut c = c;
                    if c.connect().is_ok() {
                        client = Some(c);
                    } else {
                        retry_at = Instant::now() + Duration::from_secs(15);
                    }
                }
            }
        }
        if let (Some(c), Some(n)) = (client.as_mut(), pending.as_ref()) {
            let link = format!("https://music.youtube.com/watch?v={}", n.id);
            let state = if n.playing { n.artist.clone() } else { format!("⏸ {}", n.artist) };
            let details = if n.title.chars().count() < 2 { format!("{} ", n.title) } else { n.title.clone() };
            let act = activity(n, &link, &details, if state.chars().count() < 2 { "—" } else { &state });
            if c.set_activity(act).is_err() {
                client = None;
                retry_at = Instant::now() + Duration::from_secs(5);
            } else {
                pending = None;
            }
        }
    }
}

impl Presence {
    pub fn new(enabled: bool, app_id: String) -> Presence {
        let (tx, rx) = mpsc::channel();
        std::thread::Builder::new().name("unison-discord".into()).spawn(move || worker(rx)).ok();
        let _ = tx.send(Msg::Config { enabled, app_id });
        Presence { tx, last: Mutex::new(Last { uid: None, playing: false, pos_ms: 0, at: Instant::now(), listeners: 1, now: None }) }
    }

    pub fn configure(&self, enabled: bool, app_id: String) {
        let _ = self.tx.send(Msg::Config { enabled, app_id });
        if enabled {
            if let Some(n) = self.last.lock().unwrap().now.clone() {
                let _ = self.tx.send(Msg::Show(n));
            }
        }
    }

    pub fn on_event(&self, ev: &UiEvent) {
        let mut last = self.last.lock().unwrap();
        match ev {
            UiEvent::State { snapshot } => {
                let item = snapshot.anchor.item.as_ref();
                let uid = item.map(|i| i.uid.clone());
                let listeners = snapshot.members.len();
                let changed = last.uid != uid || last.playing != snapshot.anchor.playing || last.listeners != listeners;
                if !changed {
                    return;
                }
                last.uid = uid;
                last.playing = snapshot.anchor.playing;
                last.listeners = listeners;
                last.pos_ms = snapshot.anchor.position_ms;
                last.at = Instant::now();
                match item {
                    Some(i) => {
                        let t = &i.track;
                        let n = Now { id: t.id.clone(), title: t.title.clone(), artist: t.artist.clone(), album: t.album.clone(), cover: t.cover.clone(), duration_ms: t.duration_ms, pos_ms: snapshot.anchor.position_ms, playing: snapshot.anchor.playing, listeners };
                        last.now = Some(n.clone());
                        let _ = self.tx.send(Msg::Show(n));
                    }
                    None => {
                        last.now = None;
                        let _ = self.tx.send(Msg::Clear);
                    }
                }
            }
            UiEvent::Position { uid, position_ms, playing, loading } => {
                if last.uid != *uid || *loading {
                    return;
                }
                let expected = last.pos_ms + if last.playing { last.at.elapsed().as_millis() as i64 } else { 0 };
                if (expected - position_ms).abs() > 2_500 {
                    last.pos_ms = *position_ms;
                    last.at = Instant::now();
                    last.playing = *playing;
                    if let Some(mut n) = last.now.clone() {
                        n.pos_ms = *position_ms;
                        n.playing = *playing;
                        last.now = Some(n.clone());
                        let _ = self.tx.send(Msg::Show(n));
                    }
                }
            }
            _ => {}
        }
    }
}
