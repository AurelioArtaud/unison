//! Contrôle à distance, façon Spotify Connect : depuis un appareil, on choisit sur lequel du compte la musique se
//! joue. Celui qui pilote affiche la file de l'autre à la place de la sienne et lui envoie ses commandes, sans jouer
//! de son. Les appareils se parlent par un canal temps réel privé de Supabase. Même protocole que `Remote.kt` dans
//! l'app Android.
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as Frame;
use unison_core::model::{SessionSnapshot, Track};
use unison_core::protocol::Cmd;
use unison_core::session_logic::system_now;
use unison_net::account::Account;

use crate::resume::Playing;

/// Un appareil redit son état à ce rythme, même sans changement. Doit rester sous 25 s : c'est le délai après lequel
/// les versions d'avant décembre 2026 considèrent un appareil parti.
const STATE_EVERY_MS: i64 = 20_000;
/// Sans nouvelles pendant ce temps, un appareil n'est plus là (deux battements manqués).
const GONE_AFTER_MS: i64 = 45_000;
/// Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite.
const JUMP_MS: i64 = 2_000;
const HEARTBEAT_EVERY_MS: i64 = 20_000;
/// Version annoncée dans l'état : à partir de 2, un appareil peut être choisi pour jouer la musique d'un autre.
pub const VERSION: u8 = 2;
/// Celui qui pilote le redit à ce rythme ; sans nouvelles pendant trois fois ce temps, on ne lui envoie plus la file.
const WATCH_EVERY_MS: i64 = 5_000;
/// La file n'est renvoyée que quand elle change : elle pèse lourd sur le quota du serveur. Ce rappel rattrape un
/// message perdu.
const SNAPSHOT_EVERY_MS: i64 = 120_000;
/// Deux envois de la file ne se suivent pas de plus près : un curseur tiré à la souris change la position à chaque tick.
const SNAPSHOT_MIN_GAP_MS: i64 = 1_000;
/// Au-delà, la file envoyée est coupée : un message du canal a une taille limite.
const QUEUE_SENT: usize = 200;
const HISTORY_SENT: usize = 20;
const TICK: Duration = Duration::from_millis(300);
/// Nom de l'événement diffusé sur le canal.
const EVENT: &str = "unison";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "action", rename_all = "lowercase")]
pub enum Action {
    Play,
    Pause,
    Next,
    Previous,
    Seek {
        #[serde(rename = "positionMs")]
        position_ms: i64,
    },
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum Message {
    /// « Qui est là ? » : les autres répondent avec leur état.
    Hello { from: String },
    State {
        from: String,
        name: String,
        track: Option<Track>,
        #[serde(default, rename = "positionMs")]
        position_ms: i64,
        #[serde(default)]
        playing: bool,
        #[serde(default)]
        v: u8,
    },
    /// Commande des versions 2.17 et antérieures, toujours comprise.
    Command {
        from: String,
        to: String,
        #[serde(flatten)]
        action: Action,
    },
    Bye { from: String },
    /// « J'ai changé des favoris ou des playlists » : les autres se synchronisent tout de suite.
    Changed { from: String },
    /// « Je te pilote » : envoie-moi ta file, et tiens-moi au courant.
    Watch { from: String, to: String },
    /// La file de l'appareil piloté. La position de l'ancre est celle au moment de l'envoi.
    Snapshot { from: String, to: String, snapshot: Box<SessionSnapshot> },
    Cmd { from: String, to: String, cmd: Cmd },
    /// « Continue ma lecture » : la file à jouer.
    Transfer { from: String, to: String, snapshot: Box<SessionSnapshot> },
}

/// Un autre appareil du compte, tel qu'on l'affiche.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Device {
    pub id: String,
    pub name: String,
    pub track: Option<Track>,
    /// Position estimée au moment de la demande.
    pub position_ms: i64,
    pub playing: bool,
    /// Faux pour un appareil à mettre à jour : il se voit, mais ne peut pas être choisi.
    pub pickable: bool,
}

/// Les autres appareils entendus récemment.
#[derive(Default)]
pub struct Devices(HashMap<String, (Device, i64)>);

/// Ce qu'un message reçu demande de faire.
#[derive(Debug, PartialEq)]
pub enum Reaction {
    Nothing,
    SendState,
    Perform(Action),
    Sync,
    /// Cet appareil nous pilote.
    Watched(String),
    Apply(Cmd),
    Take(Box<SessionSnapshot>),
    /// La file d'un appareil, à afficher si c'est celui qu'on pilote.
    Mirror(String, Box<SessionSnapshot>),
}

impl Devices {
    pub fn receive(&mut self, message: Message, me: &str, at: i64) -> Reaction {
        match message {
            Message::Hello { from } if from != me => Reaction::SendState,
            Message::State { from, name, track, position_ms, playing, v } if from != me => {
                self.0.insert(from.clone(), (Device { id: from, name, track, position_ms, playing, pickable: v >= VERSION }, at));
                Reaction::Nothing
            }
            Message::Command { from, to, action } if to == me && from != me => Reaction::Perform(action),
            Message::Changed { from } if from != me => Reaction::Sync,
            Message::Watch { from, to } if to == me && from != me => Reaction::Watched(from),
            Message::Cmd { from, to, cmd } if to == me && from != me => Reaction::Apply(cmd),
            Message::Transfer { from, to, snapshot } if to == me && from != me => Reaction::Take(snapshot),
            Message::Snapshot { from, to, snapshot } if to == me && from != me => Reaction::Mirror(from, snapshot),
            Message::Bye { from } => {
                self.0.remove(&from);
                Reaction::Nothing
            }
            _ => Reaction::Nothing,
        }
    }

    /// Ce qui change l'affichage : qui est là, ce qu'il joue, et ce qu'il a dit de sa position. La position qui avance
    /// toute seule n'en fait pas partie, l'interface la calcule.
    pub fn shape(&self, at: i64) -> Vec<(String, Option<String>, bool, i64)> {
        let mut v: Vec<_> = self
            .0
            .values()
            .filter(|(_, seen)| at - seen <= GONE_AFTER_MS)
            .map(|(d, seen)| (d.id.clone(), d.track.as_ref().map(|t| t.id.clone()), d.playing, d.position_ms - if d.playing { *seen } else { 0 }))
            .collect();
        v.sort();
        v
    }

    /// Les appareils présents, avec leur position avancée jusqu'à `at`.
    pub fn list(&self, at: i64) -> Vec<Device> {
        let mut list: Vec<Device> = self
            .0
            .values()
            .filter(|(_, seen)| at - seen <= GONE_AFTER_MS)
            .map(|(d, seen)| {
                let mut d = d.clone();
                if d.playing {
                    d.position_ms += (at - seen).max(0);
                    if let Some(t) = d.track.as_ref().filter(|t| t.duration_ms > 0) {
                        d.position_ms = d.position_ms.min(t.duration_ms);
                    }
                }
                d
            })
            .collect();
        list.sort_by(|a, b| b.playing.cmp(&a.playing).then_with(|| a.id.cmp(&b.id)));
        list
    }
}

/// Faut-il redire son état ? `last` est ce qui a été dit, et quand.
pub fn state_due(last: Option<&(Option<Playing>, i64)>, now: Option<&Playing>, at: i64) -> bool {
    let Some((said, said_at)) = last else { return true };
    if at - said_at >= STATE_EVERY_MS {
        return true;
    }
    match (said, now) {
        (None, None) => false,
        (Some(a), Some(b)) => {
            let expected = a.position_ms + if a.playing { at - said_at } else { 0 };
            a.track.id != b.track.id || a.playing != b.playing || (b.position_ms - expected).abs() > JUMP_MS
        }
        _ => true,
    }
}

/// La file a-t-elle assez changé pour être renvoyée à ceux qui pilotent ?
pub fn snapshot_due(last: Option<&(SessionSnapshot, i64)>, now: &SessionSnapshot, at: i64) -> bool {
    let Some((sent, sent_at)) = last else { return true };
    if at - sent_at < SNAPSHOT_MIN_GAP_MS {
        return false;
    }
    let (a, b) = (&sent.anchor, &now.anchor);
    let expected = a.position_ms + if a.playing { at - sent_at } else { 0 };
    let ids = |s: &SessionSnapshot| s.queue.iter().map(|i| i.uid.clone()).collect::<Vec<_>>();
    at - sent_at >= SNAPSHOT_EVERY_MS
        || a.item.as_ref().map(|i| &i.uid) != b.item.as_ref().map(|i| &i.uid)
        || a.playing != b.playing
        || (b.position_ms - expected).abs() > JUMP_MS
        || sent.repeat != now.repeat
        || sent.shuffle != now.shuffle
        || sent.autoplay != now.autoplay
        || ids(sent) != ids(now)
}

/// La file telle qu'on l'envoie : raccourcie, et sans les fichiers qui ne sont que sur ce disque.
fn trimmed(mut s: SessionSnapshot) -> SessionSnapshot {
    s.queue.retain(|i| !unison_library::local::is_local(&i.track.id));
    s.queue.truncate(QUEUE_SENT);
    s.history.retain(|i| !unison_library::local::is_local(&i.track.id));
    let old = s.history.len().saturating_sub(HISTORY_SENT);
    s.history.drain(..old);
    s.queue_order.truncate(QUEUE_SENT);
    s
}

/// La lecture en cours dans `s`, si elle peut passer sur un autre appareil.
fn movable(s: &SessionSnapshot) -> bool {
    s.anchor.playing && s.anchor.item.as_ref().is_some_and(|i| !unison_library::local::is_local(&i.track.id))
}

/// Le lecteur de cet appareil, vu par le contrôle à distance.
pub trait Player: Send + Sync + 'static {
    /// Ce qui joue ici ; `None` s'il n'y a rien à montrer (rien de lancé, ou session à plusieurs).
    fn playing(&self) -> Option<Playing>;
    fn perform(&self, action: Action);
    /// La file d'ici, avec la position du moment dans l'ancre ; `None` pendant une session à plusieurs.
    fn snapshot(&self) -> Option<SessionSnapshot>;
    fn apply(&self, cmd: Cmd);
    /// Continue ici la lecture d'un autre appareil.
    fn take(&self, snapshot: SessionSnapshot);
    /// Ce que l'interface doit montrer de l'appareil piloté ; `None` quand on revient à sa propre lecture.
    fn mirror(&self, snapshot: Option<&SessionSnapshot>);
    /// Faux si on ne pilote pas vraiment la lecture ici (session à plusieurs ou blind test) : on ne peut alors ni
    /// afficher ni choisir un autre appareil.
    fn mine(&self) -> bool;
}

/// L'appareil qu'on pilote, et la dernière file reçue de lui.
#[derive(Default)]
struct Control {
    target: Option<String>,
    mirror: Option<SessionSnapshot>,
    since: i64,
    watched_at: i64,
}

pub struct Remote {
    account: Arc<Account>,
    base: String,
    key: String,
    device: String,
    name: String,
    devices: Mutex<Devices>,
    control: Mutex<Control>,
    outbox: mpsc::UnboundedSender<Message>,
    inbox: tokio::sync::Mutex<mpsc::UnboundedReceiver<Message>>,
    /// Réveillé quand un autre appareil annonce un changement de la bibliothèque.
    pub changed: tokio::sync::Notify,
    /// Augmente à chaque changement de la liste des appareils (voir [`Devices::shape`]).
    shown: tokio::sync::watch::Sender<u64>,
}

impl Remote {
    pub fn new(account: Arc<Account>, device: &str, name: &str) -> Self {
        Self::with_server(account, device, name, unison_net::account::URL, unison_net::account::KEY)
    }

    pub fn with_server(account: Arc<Account>, device: &str, name: &str, base: &str, key: &str) -> Self {
        let (outbox, inbox) = mpsc::unbounded_channel();
        Self {
            account,
            base: base.into(),
            key: key.into(),
            device: device.into(),
            name: name.into(),
            devices: Default::default(),
            control: Default::default(),
            outbox,
            inbox: tokio::sync::Mutex::new(inbox),
            changed: Default::default(),
            shown: tokio::sync::watch::channel(0).0,
        }
    }

    pub fn devices(&self) -> Vec<Device> {
        self.devices.lock().unwrap().list(system_now())
    }

    /// Demande à l'appareil `to` de faire `action`.
    pub fn send(&self, to: &str, action: Action) {
        let _ = self.outbox.send(Message::Command { from: self.device.clone(), to: to.into(), action });
    }

    /// L'appareil qu'on pilote, ou `None` si la musique se joue ici.
    pub fn target(&self) -> Option<String> {
        self.control.lock().unwrap().target.clone()
    }

    /// La file de l'appareil piloté, ancrée sur l'horloge d'ici.
    pub fn mirrored(&self) -> Option<SessionSnapshot> {
        self.control.lock().unwrap().mirror.clone()
    }

    /// Envoie `cmd` à l'appareil `to`.
    pub fn send_cmd(&self, to: &str, cmd: Cmd) {
        let _ = self.outbox.send(Message::Cmd { from: self.device.clone(), to: to.into(), cmd });
    }

    /// Choisit où la musique se joue : `None` pour ici. La lecture en cours suit.
    pub fn choose(&self, to: Option<&str>, player: &dyn Player) {
        // Pendant une session à plusieurs ou un blind test, on ne pilote pas vraiment la lecture d'ici : le choix ne
        // mènerait à rien de réel, mais figerait l'interface sur un appareil qui ne joue en fait jamais.
        if !player.mine() {
            return;
        }
        // Lit l'état actuel, décide, et écrit sous un seul verrou tenu tout du long : sans ça, deux `choose()`
        // presque simultanés peuvent tous les deux lire le même `current`, passer la vérification, et s'écraser
        // l'un l'autre (`since`/`mirror` incohérents).
        let (current, mirror, was_target) = {
            let mut c = self.control.lock().unwrap();
            let current = c.target.clone();
            if current.as_deref() == to {
                return;
            }
            let mirror = c.mirror.clone();
            let was_target = current.clone();
            *c = match to {
                Some(id) => Control { target: Some(id.into()), since: system_now(), ..Default::default() },
                None => Control::default(),
            };
            (current, mirror, was_target)
        };
        // La lecture qui est en cours en ce moment, ici ou sur l'appareil piloté.
        let playing = match &current {
            None => player.snapshot(),
            Some(_) => mirror.map(|mut s| {
                s.anchor.position_ms = s.anchor.position_at(system_now());
                s
            }),
        };
        // Un fichier qui n'existe que sur ce disque ne peut pas suivre sur l'autre appareil (moving == None) : on le
        // met quand même en pause, sinon il continue de jouer tout seul pendant qu'on pilote une file (vide)
        // ailleurs.
        if playing.is_some() {
            match &current {
                None => player.apply(Cmd::Pause),
                Some(old) => self.send_cmd(old, Cmd::Pause),
            }
        }
        let moving = playing.filter(movable);
        match to {
            Some(id) => {
                player.mirror(Some(&SessionSnapshot::default()));
                if let Some(s) = moving {
                    let _ = self.outbox.send(Message::Transfer { from: self.device.clone(), to: id.into(), snapshot: Box::new(trimmed(s)) });
                }
                let _ = self.outbox.send(Message::Watch { from: self.device.clone(), to: id.into() });
                self.shown.send_modify(|n| *n += 1);
            }
            None => {
                if was_target.is_some() {
                    player.mirror(None);
                    self.shown.send_modify(|n| *n += 1);
                }
                if let Some(s) = moving {
                    player.take(s);
                }
            }
        }
    }

    /// Arrête de piloter, sans rien déplacer.
    pub fn release(&self, player: &dyn Player) {
        let was = std::mem::take(&mut *self.control.lock().unwrap()).target;
        if was.is_some() {
            player.mirror(None);
            self.shown.send_modify(|n| *n += 1);
        }
    }

    /// Pour être prévenu quand la liste des appareils, ou celui qu'on pilote, change.
    pub fn watch(&self) -> tokio::sync::watch::Receiver<u64> {
        self.shown.subscribe()
    }

    /// Dit au revoir aux autres appareils (à la fermeture de l'app) : ils cessent tout de suite de l'afficher.
    pub fn leave(&self) {
        let _ = self.outbox.send(Message::Bye { from: self.device.clone() });
    }

    /// Prévient les autres appareils qu'on vient d'envoyer des favoris ou des playlists.
    pub fn announce_changed(&self) {
        let _ = self.outbox.send(Message::Changed { from: self.device.clone() });
    }

    /// Reste sur le canal tant qu'un compte est connecté, et s'y reconnecte après une coupure.
    pub async fn run(&self, player: Arc<dyn Player>) {
        let mut inbox = self.inbox.lock().await;
        let mut wait = 1;
        loop {
            if let Some(user) = self.account.user_id().await {
                // Une commande donnée pendant qu'on était coupé n'a plus de sens.
                while inbox.try_recv().is_ok() {}
                let started = system_now();
                if let Err(e) = self.session(&user, player.as_ref(), &mut inbox).await {
                    eprintln!("contrôle à distance : {e}");
                }
                self.devices.lock().unwrap().0.clear();
                self.release(player.as_ref());
                self.shown.send_modify(|n| *n += 1);
                // Une connexion qui a tenu repart vite ; un refus répété s'espace.
                wait = if system_now() - started > 60_000 { 1 } else { (wait * 2).min(60) };
            } else {
                wait = 1;
            }
            tokio::time::sleep(Duration::from_secs(wait)).await;
        }
    }

    async fn session(&self, user: &str, player: &dyn Player, inbox: &mut mpsc::UnboundedReceiver<Message>) -> Result<(), String> {
        let Some(mut token) = self.account.access_token().await else { return Ok(()) };
        // Choisit le chiffrement des connexions sécurisées ; sans effet si c'est déjà fait.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let url = format!("{}/realtime/v1/websocket?apikey={}&vsn=1.0.0", self.base.replacen("http", "ws", 1), self.key);
        let (mut socket, _) = tokio::time::timeout(Duration::from_secs(15), tokio_tungstenite::connect_async(url))
            .await
            .map_err(|_| "serveur trop lent".to_string())?
            .map_err(|e| e.to_string())?;
        let topic = format!("realtime:unison:{user}");
        let mut reference = 1u64;
        let mut frame = |topic: &str, event: &str, payload: Value| {
            let f = json!({ "topic": topic, "event": event, "payload": payload, "ref": reference.to_string(), "join_ref": "1" });
            reference += 1;
            Frame::text(f.to_string())
        };
        let broadcast = |m: &Message| json!({ "type": "broadcast", "event": EVENT, "payload": m });

        let config = json!({ "broadcast": { "self": false, "ack": false }, "presence": { "enabled": false }, "private": true });
        socket.send(frame(&topic, "phx_join", json!({ "config": config, "access_token": token }))).await.map_err(|e| e.to_string())?;

        let mut joined = false;
        let mut said: Option<(Option<Playing>, i64)> = None;
        let mut shape = vec![];
        let mut beat_at = system_now();
        // Ceux qui nous pilotent (et quand ils l'ont dit), et la dernière file qu'on leur a envoyée.
        let mut watchers: HashMap<String, i64> = HashMap::new();
        let mut sent: Option<(SessionSnapshot, i64)> = None;
        let mut tick = tokio::time::interval(TICK);
        loop {
            let mut out: Vec<Frame> = vec![];
            tokio::select! {
                incoming = socket.next() => {
                    let text = match incoming {
                        Some(Ok(Frame::Text(t))) => t,
                        Some(Ok(Frame::Close(_))) | None => return Err("connexion fermée".into()),
                        Some(Ok(_)) => continue,
                        Some(Err(e)) => return Err(e.to_string()),
                    };
                    let Ok(v) = serde_json::from_str::<Value>(text.as_str()) else { continue };
                    if v["topic"] != topic.as_str() {
                        continue;
                    }
                    match v["event"].as_str().unwrap_or_default() {
                        "phx_reply" if !joined => {
                            if v["payload"]["status"] != "ok" {
                                return Err(format!("canal refusé : {}", v["payload"]["response"]));
                            }
                            joined = true;
                            out.push(frame(&topic, "broadcast", broadcast(&Message::Hello { from: self.device.clone() })));
                        }
                        "phx_error" | "phx_close" => return Err("canal fermé".into()),
                        "broadcast" if v["payload"]["event"] == EVENT => {
                            let Ok(m) = serde_json::from_value::<Message>(v["payload"]["payload"].clone()) else { continue };
                            let reaction = self.devices.lock().unwrap().receive(m, &self.device, system_now());
                            match reaction {
                                Reaction::Nothing => {}
                                // Un appareil qui (re)arrive n'a pas forcément notre file : elle repart aussi.
                                Reaction::SendState => {
                                    said = None;
                                    sent = None;
                                }
                                Reaction::Perform(a) => player.perform(a),
                                Reaction::Sync => self.changed.notify_one(),
                                // Celui qui nous pilote ne peut pas être piloté par nous en même temps.
                                Reaction::Watched(by) => {
                                    self.release(player);
                                    if watchers.insert(by, system_now()).is_none() {
                                        sent = None;
                                    }
                                }
                                Reaction::Apply(cmd) => {
                                    self.release(player);
                                    player.apply(cmd);
                                }
                                Reaction::Take(snapshot) => {
                                    self.release(player);
                                    player.take(*snapshot);
                                }
                                Reaction::Mirror(from, mut snapshot) => {
                                    let mut c = self.control.lock().unwrap();
                                    if c.target.as_deref() == Some(from.as_str()) {
                                        snapshot.anchor.host_time_ms = system_now();
                                        c.mirror = Some((*snapshot).clone());
                                        drop(c);
                                        player.mirror(Some(&snapshot));
                                    }
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Some(command) = inbox.recv(), if joined => {
                    out.push(frame(&topic, "broadcast", broadcast(&command)));
                }
                _ = tick.tick() => {
                    // Déconnexion ou changement de compte : on quitte le canal.
                    if self.account.user_id().await.as_deref() != Some(user) {
                        if joined {
                            let _ = socket.send(frame(&topic, "broadcast", broadcast(&Message::Bye { from: self.device.clone() }))).await;
                        }
                        return Ok(());
                    }
                    let at = system_now();
                    if at - beat_at >= HEARTBEAT_EVERY_MS {
                        beat_at = at;
                        out.push(frame("phoenix", "heartbeat", json!({})));
                        // Le jeton du compte expire : le canal doit recevoir le nouveau.
                        if let Some(fresh) = self.account.access_token().await.filter(|t| *t != token) {
                            token = fresh;
                            out.push(frame(&topic, "access_token", json!({ "access_token": token })));
                        }
                    }
                    if joined {
                        let now = player.playing();
                        if state_due(said.as_ref(), now.as_ref(), at) {
                            let state = Message::State {
                                from: self.device.clone(),
                                name: self.name.clone(),
                                track: now.as_ref().map(|p| p.track.clone()),
                                position_ms: now.as_ref().map_or(0, |p| p.position_ms),
                                playing: now.as_ref().is_some_and(|p| p.playing),
                                v: VERSION,
                            };
                            out.push(frame(&topic, "broadcast", broadcast(&state)));
                            said = Some((now, at));
                        }

                        // Côté piloté : la file part vers ceux qui nous pilotent, à chaque changement.
                        watchers.retain(|_, seen| at - *seen <= 3 * WATCH_EVERY_MS);
                        if !watchers.is_empty() {
                            if let Some(snapshot) = player.snapshot() {
                                if snapshot_due(sent.as_ref(), &snapshot, at) {
                                    for to in watchers.keys() {
                                        let m = Message::Snapshot { from: self.device.clone(), to: to.clone(), snapshot: Box::new(trimmed(snapshot.clone())) };
                                        out.push(frame(&topic, "broadcast", broadcast(&m)));
                                    }
                                    sent = Some((snapshot, at));
                                }
                            }
                        }

                        // Côté pilote : on lâche si l'autre disparaît, ou si la musique repart ici.
                        let (target, since, watched_at) = {
                            let c = self.control.lock().unwrap();
                            (c.target.clone(), c.since, c.watched_at)
                        };
                        if let Some(target) = target {
                            let gone = at - since > 5_000 && !self.devices().iter().any(|d| d.id == target);
                            let here = player.snapshot().is_none_or(|s| s.anchor.playing);
                            if gone || here {
                                self.release(player);
                            } else if at - watched_at >= WATCH_EVERY_MS {
                                self.control.lock().unwrap().watched_at = at;
                                out.push(frame(&topic, "broadcast", broadcast(&Message::Watch { from: self.device.clone(), to: target })));
                            }
                        }
                    } else if system_now() - beat_at > 15_000 {
                        return Err("pas de réponse du canal".into());
                    }
                }
            }
            let now_shape = self.devices.lock().unwrap().shape(system_now());
            if now_shape != shape {
                shape = now_shape;
                self.shown.send_modify(|n| *n += 1);
            }
            for f in out {
                socket.send(f).await.map_err(|e| e.to_string())?;
            }
        }
    }
}
