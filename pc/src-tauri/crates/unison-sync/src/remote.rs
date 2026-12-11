//! Contrôle à distance : les appareils connectés au même compte se voient et se commandent en direct, par un canal
//! temps réel privé de Supabase. Même protocole que `Remote.kt` dans l'app Android.
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use tokio_tungstenite::tungstenite::Message as Frame;
use unison_core::model::Track;
use unison_core::session_logic::system_now;
use unison_net::account::Account;

use crate::resume::Playing;

/// Un appareil redit son état à ce rythme, même sans changement.
const STATE_EVERY_MS: i64 = 10_000;
/// Sans nouvelles pendant ce temps, un appareil n'est plus là.
const GONE_AFTER_MS: i64 = 25_000;
/// Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite.
const JUMP_MS: i64 = 2_000;
const HEARTBEAT_EVERY_MS: i64 = 20_000;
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
    },
    Command {
        from: String,
        to: String,
        #[serde(flatten)]
        action: Action,
    },
    Bye { from: String },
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
}

impl Devices {
    pub fn receive(&mut self, message: Message, me: &str, at: i64) -> Reaction {
        match message {
            Message::Hello { from } if from != me => Reaction::SendState,
            Message::State { from, name, track, position_ms, playing } if from != me => {
                self.0.insert(from.clone(), (Device { id: from, name, track, position_ms, playing }, at));
                Reaction::Nothing
            }
            Message::Command { from, to, action } if to == me && from != me => Reaction::Perform(action),
            Message::Bye { from } => {
                self.0.remove(&from);
                Reaction::Nothing
            }
            _ => Reaction::Nothing,
        }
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

/// Le lecteur de cet appareil, vu par la télécommande.
pub trait Player: Send + Sync + 'static {
    /// Ce qui joue ici ; `None` s'il n'y a rien à montrer (rien de lancé, ou session à plusieurs).
    fn playing(&self) -> Option<Playing>;
    fn perform(&self, action: Action);
}

pub struct Remote {
    account: Arc<Account>,
    base: String,
    key: String,
    device: String,
    name: String,
    devices: Mutex<Devices>,
    outbox: mpsc::UnboundedSender<Message>,
    inbox: tokio::sync::Mutex<mpsc::UnboundedReceiver<Message>>,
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
            outbox,
            inbox: tokio::sync::Mutex::new(inbox),
        }
    }

    pub fn devices(&self) -> Vec<Device> {
        self.devices.lock().unwrap().list(system_now())
    }

    /// Demande à l'appareil `to` de faire `action`.
    pub fn send(&self, to: &str, action: Action) {
        let _ = self.outbox.send(Message::Command { from: self.device.clone(), to: to.into(), action });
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
        let mut beat_at = system_now();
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
                                Reaction::SendState => said = None,
                                Reaction::Perform(a) => player.perform(a),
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
                            };
                            out.push(frame(&topic, "broadcast", broadcast(&state)));
                            said = Some((now, at));
                        }
                    } else if system_now() - beat_at > 15_000 {
                        return Err("pas de réponse du canal".into());
                    }
                }
            }
            for f in out {
                socket.send(f).await.map_err(|e| e.to_string())?;
            }
        }
    }
}
