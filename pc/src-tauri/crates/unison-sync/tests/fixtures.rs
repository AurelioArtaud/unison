//! Le protocole du canal temps réel, tel qu'écrit dans `protocol/fixtures/remote.json` et testé aussi par l'app
//! Android (`ProtocolFixturesTest.kt`) : les deux apps ne peuvent plus s'écarter sans qu'un test casse.
use serde_json::Value;
use std::collections::BTreeMap;
use unison_core::model::{PlayAnchor, QueueItem, RepeatMode, SessionSnapshot, Track};
use unison_core::protocol::Cmd;
use unison_sync::remote::{Action, Message};

const FIXTURES: &str = include_str!("../../../../../protocol/fixtures/remote.json");

fn expected() -> BTreeMap<&'static str, Message> {
    let command = |action| Message::Command { from: "pc".into(), to: "phone".into(), action };
    let state = |track: Option<Track>, position_ms, playing| Message::State { from: "pc".into(), name: "Bureau".into(), track, position_ms, playing, v: 2 };
    let track = Track {
        id: "a".into(),
        title: "Titre".into(),
        artist: "Artiste".into(),
        album: "Album".into(),
        cover: "https://example.com/a.jpg".into(),
        duration_ms: 200_000,
        explicit: false,
    };
    let item = QueueItem { uid: "u".into(), track: track.clone(), added_by: "me".into() };
    let snapshot = SessionSnapshot {
        queue: vec![item.clone()],
        anchor: PlayAnchor { item: Some(item), position_ms: 5_000, host_time_ms: 0, playing: true },
        repeat: RepeatMode::All,
        ..Default::default()
    };
    BTreeMap::from([
        ("watch", Message::Watch { from: "pc".into(), to: "phone".into() }),
        ("cmd", Message::Cmd { from: "pc".into(), to: "phone".into(), cmd: Cmd::PlayAll { tracks: vec![track.clone()], index: 0, shuffle: false } }),
        ("transfer", Message::Transfer { from: "pc".into(), to: "phone".into(), snapshot: Box::new(snapshot) }),
        ("hello", Message::Hello { from: "pc".into() }),
        ("stateIdle", state(None, 0, false)),
        ("statePlaying", state(Some(track), 10_000, true)),
        ("play", command(Action::Play)),
        ("pause", command(Action::Pause)),
        ("next", command(Action::Next)),
        ("previous", command(Action::Previous)),
        ("seek", command(Action::Seek { position_ms: 5_000 })),
        ("changed", Message::Changed { from: "pc".into() }),
        ("bye", Message::Bye { from: "pc".into() }),
    ])
}

fn list(side: &str) -> BTreeMap<String, Value> {
    let all: Value = serde_json::from_str(FIXTURES).unwrap();
    serde_json::from_value(all[side].clone()).unwrap()
}

#[test]
fn the_desktop_sends_exactly_its_fixtures() {
    let fixtures = list("fromPc");
    for (name, message) in expected() {
        assert_eq!(serde_json::to_value(&message).unwrap(), fixtures[name], "{name}");
    }
    assert_eq!(fixtures.len(), expected().len());
}

#[test]
fn the_desktop_reads_what_both_apps_send() {
    for side in ["fromPc", "fromAndroid"] {
        let fixtures = list(side);
        for (name, message) in expected() {
            let read: Message = serde_json::from_value(fixtures[name].clone()).unwrap_or_else(|e| panic!("{side}.{name} : {e}"));
            assert_eq!(read, message, "{side}.{name}");
        }
    }
}

/// Un hôte refuse toute autre version : le PC et le téléphone doivent parler la même.
#[test]
fn the_session_protocol_matches_android() {
    let session: Value = serde_json::from_str(include_str!("../../../../../protocol/fixtures/session.json")).unwrap();
    assert_eq!(session["protocol"], unison_core::protocol::PROTOCOL);
}
