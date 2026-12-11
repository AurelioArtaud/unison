//! Session partagée : l'hôte ouvre un serveur WebSocket sur le réseau local, les invités s'y connectent.
//! Protocole v3, compatible avec l'app Android (voir `unison-core::protocol`).
use crate::controller::{Controller, Role, UiEvent};
use futures_util::{SinkExt, StreamExt};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::net::{TcpListener, TcpStream};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use tokio_tungstenite::tungstenite::Message;
use unison_core::model::*;
use unison_core::protocol::{Cmd, JoinInfo, Msg, PROTOCOL};
use unison_core::session_logic::system_now;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Idle,
    #[serde(rename_all = "camelCase")]
    Hosting { join_uri: String, host: String, port: u16 },
    Joining,
    #[serde(rename_all = "camelCase")]
    Guest { host_name: String },
    Lost,
    #[serde(rename_all = "camelCase")]
    Rejected { reason: String },
}

pub struct Link {
    kind: Kind,
    stop: tokio::sync::watch::Sender<bool>,
    pub status: Status,
}

enum Kind {
    Host { peers: Arc<Mutex<HashMap<String, UnboundedSender<String>>>> },
    Guest { out: UnboundedSender<String> },
}

const ALPHABET: &[u8] = b"abcdefghijkmnpqrstuvwxyz23456789";

fn token(n: usize) -> String {
    use rand::Rng;
    let mut r = rand::rng();
    (0..n).map(|_| char::from(ALPHABET[r.random_range(0..ALPHABET.len())])).collect()
}

/// Adresse IPv4 locale de la route par défaut (aucun paquet n'est envoyé).
pub fn local_ipv4() -> Option<String> {
    let s = std::net::UdpSocket::bind("0.0.0.0:0").ok()?;
    s.connect("192.0.2.1:9").ok()?;
    match s.local_addr().ok()?.ip() {
        std::net::IpAddr::V4(v4) if !v4.is_loopback() => Some(v4.to_string()),
        _ => None,
    }
}

fn set_status(c: &Controller, st: Status) {
    if let Some(l) = c.net.lock().unwrap().as_mut() {
        l.status = st.clone();
    }
    (c.ui)(UiEvent::Together { status: st });
}

pub fn status(c: &Controller) -> Status {
    c.net.lock().unwrap().as_ref().map(|l| l.status.clone()).unwrap_or(Status::Idle)
}

pub(crate) fn broadcast(c: &Controller, snap: &SessionSnapshot) {
    let net = c.net.lock().unwrap();
    if let Some(Link { kind: Kind::Host { peers }, .. }) = net.as_ref() {
        let text = Msg::State { snapshot: snap.clone() }.encode();
        for tx in peers.lock().unwrap().values() {
            let _ = tx.send(text.clone());
        }
    }
}

pub(crate) fn send_cmd(c: &Controller, cmd: Cmd) {
    if let Some(Link { kind: Kind::Guest { out }, .. }) = c.net.lock().unwrap().as_ref() {
        let _ = out.send(Msg::Command { cmd }.encode());
    }
}

fn change_members(c: &Controller, f: impl FnOnce(&mut SessionSnapshot)) {
    let snap = {
        let mut st = c.st.lock().unwrap();
        let mut n = st.snap.clone();
        f(&mut n);
        n.version += 1;
        st.snap = n.clone();
        n
    };
    c.publish(snap);
}

// ---------- hôte ----------

pub async fn host_start(c: &Controller) -> Result<JoinInfo, String> {
    if c.net.lock().unwrap().is_some() {
        return Err("Une session est déjà ouverte".into());
    }
    let ip = local_ipv4().ok_or("Aucune adresse réseau locale trouvée")?;
    let listener = TcpListener::bind("0.0.0.0:0").await.map_err(|e| e.to_string())?;
    let port = listener.local_addr().map_err(|e| e.to_string())?.port();
    let secret = token(16);
    let (name, sid) = {
        let st = c.st.lock().unwrap();
        (st.me.name.clone(), st.snap.session_id.clone())
    };
    let info = JoinInfo { session_id: sid.clone(), secret: secret.clone(), host_name: name, transport: TransportKind::Lan, host: Some(ip.clone()), port: Some(port) };
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let peers: Arc<Mutex<HashMap<String, UnboundedSender<String>>>> = Default::default();
    {
        *c.net.lock().unwrap() = Some(Link { kind: Kind::Host { peers: peers.clone() }, stop: stop_tx, status: Status::Hosting { join_uri: info.to_uri(), host: ip, port } });
        c.st.lock().unwrap().role = Role::Host;
    }
    change_members(c, |s| s.transport = TransportKind::Lan);
    let st = status(c);
    (c.ui)(UiEvent::Together { status: st });

    let ctl = c.clone();
    let mut stop = stop_rx.clone();
    tokio::spawn(async move {
        loop {
            tokio::select! {
                _ = stop.changed() => break,
                acc = listener.accept() => {
                    let Ok((stream, _)) = acc else { continue };
                    let _ = stream.set_nodelay(true);
                    let (ctl, peers, secret, stop) = (ctl.clone(), peers.clone(), secret.clone(), stop_rx.clone());
                    tokio::spawn(async move { host_peer(ctl, stream, peers, secret, stop).await });
                }
            }
        }
    });
    Ok(info)
}

async fn host_peer(c: Controller, stream: TcpStream, peers: Arc<Mutex<HashMap<String, UnboundedSender<String>>>>, secret: String, mut stop: tokio::sync::watch::Receiver<bool>) {
    let Ok(ws) = tokio_tungstenite::accept_async(stream).await else { return };
    let (mut sink, mut stream) = ws.split();
    let hello = match tokio::time::timeout(Duration::from_secs(10), stream.next()).await {
        Ok(Some(Ok(Message::Text(t)))) => Msg::decode(t.as_str()),
        _ => None,
    };
    let Some(Msg::Hello { device_id, name, color, secret: given, v }) = hello else { return };
    if v != PROTOCOL || given != secret {
        let reason = if v != PROTOCOL { "Version incompatible" } else { "Code de session invalide" };
        let _ = sink.send(Message::Text(Msg::Rejected { reason: reason.into() }.encode().into())).await;
        return;
    }
    let member = Member { id: device_id.clone(), name: name.chars().take(20).collect(), color, is_host: false };
    let (tx, mut rx) = unbounded_channel::<String>();
    peers.lock().unwrap().insert(device_id.clone(), tx.clone());
    let m2 = member.clone();
    change_members(&c, |s| {
        s.members.retain(|m| m.id != m2.id);
        s.members.push(m2);
    });
    let welcome = Msg::Welcome { member_id: device_id.clone(), snapshot: c.snapshot() }.encode();
    if sink.send(Message::Text(welcome.into())).await.is_err() {
        peers.lock().unwrap().remove(&device_id);
        return;
    }
    let writer = tokio::spawn(async move {
        while let Some(t) = rx.recv().await {
            if sink.send(Message::Text(t.into())).await.is_err() {
                break;
            }
        }
        let _ = sink.close().await;
    });
    loop {
        tokio::select! {
            _ = stop.changed() => break,
            m = stream.next() => {
                match m {
                    Some(Ok(Message::Text(t))) => match Msg::decode(t.as_str()) {
                        Some(Msg::Command { cmd }) => c.apply_as(&device_id, cmd),
                        Some(Msg::Ping { client_time }) => {
                            let _ = tx.send(Msg::Pong { client_time, host_time: system_now() }.encode());
                        }
                        Some(Msg::Bye) => break,
                        _ => {}
                    },
                    Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break,
                    _ => {}
                }
            }
        }
    }
    writer.abort();
    peers.lock().unwrap().remove(&device_id);
    change_members(&c, |s| s.members.retain(|m| m.id != device_id));
}

pub fn host_stop(c: &Controller) {
    let link = c.net.lock().unwrap().take();
    if let Some(l) = link {
        let _ = l.stop.send(true);
    }
    c.st.lock().unwrap().role = Role::Solo;
    let me = c.me();
    change_members(c, |s| {
        s.members = vec![Member { is_host: true, ..me }];
        s.transport = TransportKind::Local;
    });
    (c.ui)(UiEvent::Together { status: Status::Idle });
}

// ---------- invité ----------

pub async fn join(c: &Controller, raw: &str) -> Result<(), String> {
    let info = match JoinInfo::inspect(raw) {
        unison_core::protocol::Parsed::Ok(i) => i,
        unison_core::protocol::Parsed::Outdated => return Err("Ce lien vient d'une version incompatible d'Unison".into()),
        unison_core::protocol::Parsed::Invalid => return Err("Lien de session invalide".into()),
    };
    if info.transport != TransportKind::Lan {
        return Err("Cette session utilise Nearby (Android seulement). Demande un lien réseau local.".into());
    }
    if c.net.lock().unwrap().is_some() {
        leave(c);
    }
    set_status_idle_to(c, Status::Joining);
    let (stop_tx, stop_rx) = tokio::sync::watch::channel(false);
    let (out_tx, out_rx) = unbounded_channel::<String>();
    {
        *c.net.lock().unwrap() = Some(Link { kind: Kind::Guest { out: out_tx.clone() }, stop: stop_tx, status: Status::Joining });
    }
    let first = guest_connect(c, &info, &out_tx, true).await;
    match first {
        Ok((sink_task, stream)) => {
            let ctl = c.clone();
            tokio::spawn(guest_loop(ctl, info, out_tx, out_rx, stop_rx, sink_task, stream));
            Ok(())
        }
        Err(e) => {
            *c.net.lock().unwrap() = None;
            c.st.lock().unwrap().role = Role::Solo;
            (c.ui)(UiEvent::Together { status: Status::Rejected { reason: e.clone() } });
            Err(e)
        }
    }
}

fn set_status_idle_to(c: &Controller, st: Status) {
    (c.ui)(UiEvent::Together { status: st });
}

type WsStream = futures_util::stream::SplitStream<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>>;
type WsSink = futures_util::stream::SplitSink<tokio_tungstenite::WebSocketStream<tokio_tungstenite::MaybeTlsStream<TcpStream>>, Message>;

/// Ouvre la connexion, fait la poignée de main, cale l'horloge puis adopte l'état de l'hôte.
async fn guest_connect(c: &Controller, info: &JoinInfo, _out: &UnboundedSender<String>, first: bool) -> Result<(WsSink, WsStream), String> {
    let url = format!("ws://{}:{}/", info.host.clone().unwrap_or_default(), info.port.unwrap_or_default());
    let (ws, _) = tokio::time::timeout(Duration::from_secs(8), tokio_tungstenite::connect_async(url))
        .await
        .map_err(|_| "Hôte injoignable (délai dépassé)".to_string())?
        .map_err(|e| format!("Connexion impossible : {e}"))?;
    if let tokio_tungstenite::MaybeTlsStream::Plain(s) = ws.get_ref() {
        let _ = s.set_nodelay(true);
    }
    let (mut sink, mut stream) = ws.split();
    let me = c.me();
    let hello = Msg::Hello { device_id: me.id.clone(), name: me.name.clone(), color: me.color, secret: info.secret.clone(), v: PROTOCOL };
    sink.send(Message::Text(hello.encode().into())).await.map_err(|e| e.to_string())?;
    let welcome = tokio::time::timeout(Duration::from_secs(10), async {
        while let Some(m) = stream.next().await {
            if let Ok(Message::Text(t)) = m {
                return Msg::decode(t.as_str());
            }
        }
        None
    })
    .await
    .map_err(|_| "L'hôte n'a pas répondu".to_string())?;
    let snapshot = match welcome {
        Some(Msg::Welcome { snapshot, .. }) => snapshot,
        Some(Msg::Rejected { reason }) => return Err(reason),
        _ => return Err("Réponse inattendue de l'hôte".into()),
    };
    // Horloge : quelques échantillons avant de se caler sur l'ancre.
    for _ in 0..8 {
        let t0 = system_now();
        sink.send(Message::Text(Msg::Ping { client_time: t0 }.encode().into())).await.map_err(|e| e.to_string())?;
        let got = tokio::time::timeout(Duration::from_millis(600), async {
            while let Some(m) = stream.next().await {
                if let Ok(Message::Text(t)) = m {
                    match Msg::decode(t.as_str()) {
                        Some(Msg::Pong { client_time, host_time }) if client_time == t0 => return Some(host_time),
                        _ => {}
                    }
                }
            }
            None
        })
        .await
        .ok()
        .flatten();
        if let Some(h) = got {
            c.st.lock().unwrap().clock.add_sample(t0, h, system_now());
        }
        tokio::time::sleep(Duration::from_millis(60)).await;
    }
    {
        let mut st = c.st.lock().unwrap();
        st.role = Role::Guest;
        if first {
            st.snap.session_id = String::new();
        }
    }
    let name = snapshot.host_name.clone();
    c.adopt(snapshot);
    set_status(c, Status::Guest { host_name: name });
    Ok((sink, stream))
}

async fn guest_loop(
    c: Controller,
    info: JoinInfo,
    out_tx: UnboundedSender<String>,
    mut out_rx: tokio::sync::mpsc::UnboundedReceiver<String>,
    mut stop: tokio::sync::watch::Receiver<bool>,
    mut sink: WsSink,
    mut stream: WsStream,
) {
    let mut attempt = 0u32;
    loop {
        let mut ping = tokio::time::interval(Duration::from_secs(10));
        let dropped = loop {
            tokio::select! {
                _ = stop.changed() => {
                    let _ = sink.send(Message::Text(Msg::Bye.encode().into())).await;
                    let _ = sink.close().await;
                    return;
                }
                _ = ping.tick() => {
                    let _ = sink.send(Message::Text(Msg::Ping { client_time: system_now() }.encode().into())).await;
                }
                Some(t) = out_rx.recv() => {
                    if sink.send(Message::Text(t.into())).await.is_err() { break true; }
                }
                m = stream.next() => {
                    match m {
                        Some(Ok(Message::Text(t))) => match Msg::decode(t.as_str()) {
                            Some(Msg::State { snapshot }) => { attempt = 0; c.adopt(snapshot) }
                            Some(Msg::Pong { client_time, host_time }) => {
                                c.st.lock().unwrap().clock.add_sample(client_time, host_time, system_now());
                            }
                            Some(Msg::Bye) | Some(Msg::Rejected { .. }) => break true,
                            _ => {}
                        },
                        Some(Ok(Message::Close(_))) | None | Some(Err(_)) => break true,
                        _ => {}
                    }
                }
            }
        };
        if !dropped || *stop.borrow() {
            return;
        }
        // Connexion perdue : jusqu'à 6 tentatives, avec une attente qui s'allonge.
        let mut ok = false;
        while attempt < 6 {
            attempt += 1;
            tokio::select! {
                _ = stop.changed() => return,
                _ = tokio::time::sleep(Duration::from_secs(attempt as u64)) => {}
            }
            set_status(&c, Status::Joining);
            if let Ok((s, r)) = guest_connect(&c, &info, &out_tx, false).await {
                sink = s;
                stream = r;
                ok = true;
                break;
            }
        }
        if !ok {
            let was = c.net.lock().unwrap().take();
            drop(was);
            c.st.lock().unwrap().role = Role::Solo;
            let me = c.me();
            let snap = {
                let mut st = c.st.lock().unwrap();
                let mut n = st.snap.clone();
                n.members = vec![Member { is_host: true, ..me }];
                n.transport = TransportKind::Local;
                n.version += 1;
                st.snap = n.clone();
                n
            };
            c.publish(snap);
            (c.ui)(UiEvent::Together { status: Status::Lost });
            return;
        }
    }
}

pub fn leave(c: &Controller) {
    let link = c.net.lock().unwrap().take();
    let was_guest = matches!(link.as_ref().map(|l| &l.kind), Some(Kind::Guest { .. }));
    if let Some(l) = link {
        let _ = l.stop.send(true);
    }
    if was_guest {
        c.st.lock().unwrap().role = Role::Solo;
        let me = c.me();
        let snap = {
            let mut st = c.st.lock().unwrap();
            let mut n = SessionSnapshot { session_id: String::new(), host_name: me.name.clone(), members: vec![Member { is_host: true, ..me }], autoplay: st.snap.autoplay, ..Default::default() };
            n.session_id = token(8);
            n.version = st.snap.version + 1;
            st.snap = n.clone();
            n
        };
        c.publish(snap);
        (c.ui)(UiEvent::Together { status: Status::Idle });
    } else {
        host_stop(c);
    }
}
