use futures_util::{SinkExt, StreamExt};
use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::broadcast;
use tokio_tungstenite::tungstenite::Message as Frame;
use unison_core::model::Track;
use unison_net::account::Account;
use unison_sync::remote::{Action, Devices, Message, Player, Reaction, Remote, state_due};
use unison_sync::resume::Playing;

fn track(id: &str) -> Track {
    Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 200_000, ..Default::default() }
}

fn state(from: &str, playing: bool) -> Message {
    Message::State { from: from.into(), name: "PC".into(), track: Some(track("a")), position_ms: 10_000, playing }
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
fn a_device_advances_while_playing_and_disappears_when_silent() {
    let mut d = Devices::default();
    d.receive(state("phone", true), "pc", 1_000);
    assert_eq!(d.list(4_000)[0].position_ms, 13_000);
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
    assert!(state_due(Some(&said), Some(&p("a", 10_000, true)), 10_000));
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

#[derive(Default)]
struct Fake {
    playing: Mutex<Option<Playing>>,
    done: Mutex<Vec<Action>>,
}

impl Player for Fake {
    fn playing(&self) -> Option<Playing> {
        self.playing.lock().unwrap().clone()
    }
    fn perform(&self, action: Action) {
        if action == Action::Pause {
            if let Some(p) = self.playing.lock().unwrap().as_mut() {
                p.playing = false;
            }
        }
        self.done.lock().unwrap().push(action);
    }
}

fn start(url: &str, device: &str) -> (Arc<Remote>, Arc<Fake>) {
    let path = std::env::temp_dir().join(format!("unison-remote-{device}-{}.json", std::process::id()));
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
    *pc_player.playing.lock().unwrap() = Some(Playing { track: track("a"), position_ms: 1_000, playing: true });
    let (phone, _) = start(&url, "phone");

    until("le téléphone voit le PC", || phone.devices().iter().any(|d| d.id == "pc" && d.playing)).await;
    until("le PC voit le téléphone", || pc.devices().iter().any(|d| d.id == "phone")).await;

    phone.send("pc", Action::Pause);
    until("le PC reçoit la pause", || pc_player.done.lock().unwrap().contains(&Action::Pause)).await;
    until("le téléphone voit la pause", || phone.devices().iter().any(|d| d.id == "pc" && !d.playing)).await;
}
