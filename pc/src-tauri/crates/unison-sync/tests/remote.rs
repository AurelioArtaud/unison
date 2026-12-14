use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message as Frame;
use unison_core::model::{PlayAnchor, QueueItem, SessionSnapshot, Track};
use unison_core::protocol::Cmd;
use unison_net::account::Account;
use unison_sync::remote::{Action, Devices, Message, Player, Reaction, Remote, snapshot_due, state_due};
use unison_sync::resume::Playing;

fn track(id: &str) -> Track {
    Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 200_000, ..Default::default() }
}

fn state(from: &str, playing: bool) -> Message {
    Message::State { from: from.into(), name: "PC".into(), track: Some(track("a")), position_ms: 10_000, playing, v: 2 }
}

fn queue(id: &str, playing: bool) -> SessionSnapshot {
    let item = QueueItem { uid: format!("uid-{id}"), track: track(id), added_by: "me".into() };
    SessionSnapshot { anchor: PlayAnchor { item: Some(item), position_ms: 1_000, host_time_ms: 0, playing }, ..Default::default() }
}

#[test]
fn messages_have_the_shape_android_expects() {
    let m = Message::Command { from: "a".into(), to: "b".into(), action: Action::Seek { position_ms: 5 } };
    let v = serde_json::to_value(&m).unwrap();
    assert_eq!(v, json!({ "kind": "command", "from": "a", "to": "b", "action": "seek", "positionMs": 5 }));
    assert_eq!(serde_json::from_value::<Message>(v).unwrap(), m);
}

#[test]
fn only_commands_meant_for_this_device_are_performed() {
    let mut d = Devices::default();
    let command = |from: &str, to: &str| Message::Command { from: from.into(), to: to.into(), action: Action::Pause };
    assert_eq!(d.receive(command("phone", "pc"), "pc", 0), Reaction::Perform(Action::Pause));
    assert_eq!(d.receive(command("phone", "tablet"), "pc", 0), Reaction::Nothing);
    assert_eq!(d.receive(command("pc", "pc"), "pc", 0), Reaction::Nothing);
    assert_eq!(d.receive(Message::Hello { from: "phone".into() }, "pc", 0), Reaction::SendState);
}

#[test]
fn a_library_change_elsewhere_asks_for_a_sync() {
    let mut d = Devices::default();
    let changed = |from: &str| Message::Changed { from: from.into() };
    assert_eq!(serde_json::to_value(changed("pc")).unwrap(), json!({ "kind": "changed", "from": "pc" }));
    assert_eq!(d.receive(changed("phone"), "pc", 0), Reaction::Sync);
    assert_eq!(d.receive(changed("pc"), "pc", 0), Reaction::Nothing);
}

#[test]
fn a_device_advances_while_playing_and_disappears_when_silent() {
    let mut d = Devices::default();
    d.receive(state("phone", true), "pc", 1_000);
    assert_eq!(d.list(4_000)[0].position_ms, 13_000);
    assert_eq!(d.list(46_000).len(), 1, "un battement manqué ne suffit pas");
    assert!(d.list(60_000).is_empty());
    d.receive(state("phone", false), "pc", 70_000);
    assert_eq!(d.list(73_000)[0].position_ms, 10_000);
    d.receive(Message::Bye { from: "phone".into() }, "pc", 74_000);
    assert!(d.list(74_000).is_empty());
}

#[test]
fn state_is_repeated_on_change_and_from_time_to_time() {
    let p = |id: &str, position_ms, playing| Playing { track: track(id), position_ms, playing };
    assert!(state_due(None, None, 0));
    let said = (Some(p("a", 0, true)), 0);
    assert!(!state_due(Some(&said), Some(&p("a", 3_000, true)), 3_000));
    assert!(state_due(Some(&said), Some(&p("a", 3_000, false)), 3_000));
    assert!(state_due(Some(&said), Some(&p("b", 0, true)), 3_000));
    assert!(state_due(Some(&said), Some(&p("a", 60_000, true)), 3_000));
    assert!(state_due(Some(&said), None, 3_000));
    assert!(!state_due(Some(&said), Some(&p("a", 10_000, true)), 10_000), "rien de neuf depuis 10 s");
    assert!(state_due(Some(&said), Some(&p("a", 20_000, true)), 20_000));
}

/// Un faux serveur temps réel : accepte les canaux et relaie les diffusions aux autres connexions.
async fn server() -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let (hub, _) = broadcast::channel::<(usize, String)>(256);
    tokio::spawn(async move {
        for id in 0.. {
            let Ok((stream, _)) = listener.accept().await else { return };
            let (hub, mut others) = (hub.clone(), hub.subscribe());
            tokio::spawn(async move {
                let mut ws = tokio_tungstenite::accept_async(stream).await.unwrap();
                loop {
                    tokio::select! {
                        m = ws.next() => {
                            let Some(Ok(Frame::Text(t))) = m else { return };
                            let v: Value = serde_json::from_str(t.as_str()).unwrap();
                            match v["event"].as_str().unwrap() {
                                "phx_join" => {
                                    assert_eq!(v["payload"]["config"]["private"], true);
                                    assert_eq!(v["topic"], "realtime:unison:user-1");
                                    let reply = json!({ "topic": v["topic"], "event": "phx_reply", "payload": { "status": "ok", "response": {} }, "ref": v["ref"] });
                                    ws.send(Frame::text(reply.to_string())).await.unwrap();
                                }
                                "broadcast" => { let _ = hub.send((id, t.to_string())); }
                                _ => {}
                            }
                        }
                        Ok((from, text)) = others.recv() => {
                            if from != id { ws.send(Frame::text(text)).await.unwrap(); }
                        }
                    }
                }
            });
        }
    });
    url
}

/// Un faux lecteur : une file, et ce qu'on lui a demandé. `mine` simule un invité quand faux.
struct Fake {
    queue: Mutex<SessionSnapshot>,
    done: Mutex<Vec<Action>>,
    mirror: Mutex<Option<SessionSnapshot>>,
    mine: Mutex<bool>,
}

impl Default for Fake {
    fn default() -> Self {
        Fake { queue: Default::default(), done: Default::default(), mirror: Default::default(), mine: Mutex::new(true) }
    }
}

impl Fake {
    fn current(&self) -> Option<(String, bool)> {
        let q = self.queue.lock().unwrap();
        q.anchor.item.as_ref().map(|i| (i.track.id.clone(), q.anchor.playing))
    }
    fn shown(&self) -> Option<(String, bool)> {
        let m = self.mirror.lock().unwrap();
        let m = m.as_ref()?;
        m.anchor.item.as_ref().map(|i| (i.track.id.clone(), m.anchor.playing))
    }
}

impl Player for Fake {
    fn playing(&self) -> Option<Playing> {
        let q = self.queue.lock().unwrap();
        q.anchor.item.as_ref().map(|i| Playing { track: i.track.clone(), position_ms: q.anchor.position_ms, playing: q.anchor.playing })
    }
    fn perform(&self, action: Action) {
        if action == Action::Pause {
            self.queue.lock().unwrap().anchor.playing = false;
        }
        self.done.lock().unwrap().push(action);
    }
    fn snapshot(&self) -> Option<SessionSnapshot> {
        Some(self.queue.lock().unwrap().clone())
    }
    fn apply(&self, cmd: Cmd) {
        let mut q = self.queue.lock().unwrap();
        match cmd {
            Cmd::Pause => q.anchor.playing = false,
            Cmd::PlayAll { tracks, .. } => *q = queue(&tracks[0].id, true),
            _ => {}
        }
    }
    fn take(&self, snapshot: SessionSnapshot) {
        *self.queue.lock().unwrap() = snapshot;
    }
    fn mirror(&self, snapshot: Option<&SessionSnapshot>) {
        *self.mirror.lock().unwrap() = snapshot.cloned();
    }
    fn mine(&self) -> bool {
        *self.mine.lock().unwrap()
    }
}

fn start(url: &str, device: &str) -> (Arc<Remote>, Arc<Fake>) {
    let path = std::env::temp_dir().join(format!("unison-remote-{device}-{}-{}.json", std::process::id(), url.rsplit(':').next().unwrap()));
    let session = json!({ "userId": "user-1", "email": "a@b.c", "accessToken": "t", "refreshToken": "r", "expiresAt": 4_000_000_000_000u64 });
    std::fs::write(&path, session.to_string()).unwrap();
    let account = Arc::new(Account::with_server(path, url, "key"));
    let remote = Arc::new(Remote::with_server(account, device, device, url, "key"));
    let player = Arc::new(Fake::default());
    let (r, p) = (remote.clone(), player.clone());
    tokio::spawn(async move { r.run(p).await });
    (remote, player)
}

async fn until(what: &str, check: impl Fn() -> bool) {
    for _ in 0..200 {
        if check() {
            return;
        }
        tokio::time::sleep(Duration::from_millis(25)).await;
    }
    panic!("jamais arrivé : {what}");
}

#[tokio::test(flavor = "multi_thread")]
async fn one_device_sees_and_pauses_the_other() {
    let url = server().await;
    let (pc, pc_player) = start(&url, "pc");
    *pc_player.queue.lock().unwrap() = queue("a", true);
    let (phone, _) = start(&url, "phone");

    until("le téléphone voit le PC", || phone.devices().iter().any(|d| d.id == "pc" && d.playing)).await;
    until("le PC voit le téléphone", || pc.devices().iter().any(|d| d.id == "phone")).await;

    phone.send("pc", Action::Pause);
    until("le PC reçoit la pause", || pc_player.done.lock().unwrap().contains(&Action::Pause)).await;
    until("le téléphone voit la pause", || phone.devices().iter().any(|d| d.id == "pc" && !d.playing)).await;
}

fn fake_remote(device: &str) -> Arc<Remote> {
    let path = std::env::temp_dir().join(format!("unison-remote-{device}-{}-{}.json", std::process::id(), rand_suffix()));
    let session = json!({ "userId": "user-1", "email": "a@b.c", "accessToken": "t", "refreshToken": "r", "expiresAt": 4_000_000_000_000u64 });
    std::fs::write(&path, session.to_string()).unwrap();
    let account = Arc::new(Account::with_server(path, "http://localhost:0", "key"));
    Arc::new(Remote::with_server(account, device, device, "http://localhost:0", "key"))
}

fn rand_suffix() -> u128 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()
}

/// `Player::mine` renvoie faux pour un invité d'une session à plusieurs : le choix ne doit alors rien changer.
#[test]
fn a_guest_cannot_choose_a_device() {
    let remote = fake_remote("pc");
    let player = Fake::default();
    *player.queue.lock().unwrap() = queue("a", true);
    *player.mine.lock().unwrap() = false;

    remote.choose(Some("phone"), &player);

    assert_eq!(remote.target(), None);
    assert_eq!(player.current(), Some(("a".into(), true)));
}

/// Un fichier qui n'existe que sur ce disque ne peut pas suivre sur un autre appareil : il doit se mettre en pause
/// au lieu de continuer à jouer tout seul pendant qu'on pilote la file (vide) de l'autre appareil.
#[test]
fn a_local_only_track_is_paused_when_switching_device() {
    let remote = fake_remote("pc");
    let player = Fake::default();
    *player.queue.lock().unwrap() = queue("local:a", true);

    remote.choose(Some("phone"), &player);

    assert_eq!(remote.target(), Some("phone".into()));
    assert_eq!(player.current(), Some(("local:a".into(), false)));
}

/// Deux `choose()` presque simultanés vers le même appareil ne doivent switcher qu'une fois : sinon `since` et
/// `mirror` deviennent incohérents, et l'appareil piloté reçoit deux fois la même transition.
#[test]
fn choosing_the_same_device_twice_at_once_only_switches_once() {
    let remote = fake_remote("pc");
    let player = Arc::new(Fake::default());
    *player.queue.lock().unwrap() = queue("a", true);
    let watch = remote.watch();

    let barrier = Arc::new(std::sync::Barrier::new(8));
    let threads: Vec<_> = (0..8)
        .map(|_| {
            let (r, p, b) = (remote.clone(), player.clone(), barrier.clone());
            std::thread::spawn(move || {
                b.wait();
                r.choose(Some("phone"), p.as_ref());
            })
        })
        .collect();
    for t in threads {
        t.join().unwrap();
    }

    assert_eq!(remote.target(), Some("phone".into()));
    assert_eq!(*watch.borrow(), 1, "une seule des 8 tentatives doit vraiment avoir basculé");
}

#[tokio::test(flavor = "multi_thread")]
async fn playback_moves_to_the_chosen_device_and_back() {
    let url = server().await;
    let (pc, pc_player) = start(&url, "pc");
    let (_phone, phone_player) = start(&url, "phone");
    *pc_player.queue.lock().unwrap() = queue("a", true);
    until("le PC peut choisir le téléphone", || pc.devices().iter().any(|d| d.id == "phone" && d.pickable)).await;

    // Choisi d'un seul côté : la musique passe sur le téléphone, qui n'a rien eu à faire.
    pc.choose(Some("phone"), pc_player.as_ref());
    until("le téléphone joue", || phone_player.current() == Some(("a".into(), true))).await;
    assert_eq!(pc_player.current(), Some(("a".into(), false)));
    until("le PC affiche le téléphone", || pc_player.shown() == Some(("a".into(), true))).await;

    // Un titre lancé depuis le PC part sur le téléphone.
    pc.send_cmd("phone", Cmd::PlayAll { tracks: vec![track("b")], index: 0, shuffle: false });
    until("le téléphone joue le nouveau titre", || phone_player.current() == Some(("b".into(), true))).await;
    until("le PC l'affiche", || pc_player.shown() == Some(("b".into(), true))).await;

    // Retour sur le PC : il continue la lecture, le téléphone s'arrête.
    pc.choose(None, pc_player.as_ref());
    assert_eq!(pc_player.current(), Some(("b".into(), true)));
    assert_eq!(pc_player.shown(), None);
    until("le téléphone se met en pause", || phone_player.current() == Some(("b".into(), false))).await;
}

#[test]
fn the_queue_is_only_sent_again_when_it_changes() {
    let playing = queue("a", true);
    assert!(snapshot_due(None, &playing, 0));
    let sent = (playing.clone(), 0);
    let mut later = playing.clone();
    later.anchor.position_ms += 60_000;
    assert!(!snapshot_due(Some(&sent), &later, 60_000), "la lecture avance : rien à redire");
    assert!(!snapshot_due(Some(&(queue("a", false), 0)), &queue("a", false), 60_000), "en pause : rien à redire");
    assert!(snapshot_due(Some(&sent), &queue("b", true), 1_000));
    assert!(snapshot_due(Some(&sent), &queue("a", false), 1_000));
    assert!(snapshot_due(Some(&(queue("a", false), 0)), &queue("a", false), 120_000));
}
