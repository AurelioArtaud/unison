use unison_core::clock_sync::ClockSync;
use unison_core::model::*;
use unison_core::protocol::*;
use unison_core::session_logic::SessionLogic;
use unison_core::sync_policy::{decide, SyncAction};
use std::sync::atomic::{AtomicI64, Ordering};
use std::sync::Arc;

fn track(id: &str) -> Track {
    Track { id: id.into(), title: id.into(), artist: "a".into(), duration_ms: 200_000, ..Default::default() }
}

fn logic() -> SessionLogic {
    let n = Arc::new(AtomicI64::new(0));
    let c = n.clone();
    SessionLogic::new()
        .with_now(|| 1_000)
        .with_uid(move || format!("u{}", c.fetch_add(1, Ordering::SeqCst)))
        .with_shuffler(|mut v| {
            v.reverse();
            v
        })
        .with_random(|_| 0)
}

fn ids(q: &[QueueItem]) -> Vec<&str> {
    q.iter().map(|i| i.track.id.as_str()).collect()
}

#[test]
fn first_add_starts_playback_then_queues() {
    let l = logic();
    let s = l.apply(&SessionSnapshot::default(), &Cmd::AddMany { tracks: vec![track("a"), track("b"), track("c")], play_next: false, auto: false }, "me");
    assert_eq!(s.anchor.item.as_ref().unwrap().track.id, "a");
    assert_eq!(ids(&s.queue), ["b", "c"]);
    assert!(s.anchor.playing);
}

#[test]
fn skip_and_previous() {
    let l = logic();
    let s = l.apply(&SessionSnapshot::default(), &Cmd::PlayAll { tracks: vec![track("a"), track("b"), track("c")], index: 0, shuffle: false }, "me");
    let s = l.apply(&s, &Cmd::Skip, "me");
    assert_eq!(s.anchor.item.as_ref().unwrap().track.id, "b");
    assert_eq!(ids(&s.history), ["a"]);
    let s = l.apply(&s, &Cmd::Previous, "me");
    assert_eq!(s.anchor.item.as_ref().unwrap().track.id, "a");
    assert_eq!(ids(&s.queue), ["b", "c"]);
}

#[test]
fn shuffle_on_off_restores_order() {
    let l = logic();
    let s = l.apply(&SessionSnapshot::default(), &Cmd::PlayAll { tracks: vec![track("a"), track("b"), track("c"), track("d")], index: 0, shuffle: false }, "me");
    let s = l.apply(&s, &Cmd::Shuffle { on: true }, "me");
    assert_eq!(ids(&s.queue), ["d", "c", "b"]);
    let s = l.apply(&s, &Cmd::Shuffle { on: false }, "me");
    assert_eq!(ids(&s.queue), ["b", "c", "d"]);
    assert!(s.queue_order.is_empty());
}

#[test]
fn repeat_all_restarts_queue() {
    let l = logic();
    let mut s = l.apply(&SessionSnapshot::default(), &Cmd::PlayAll { tracks: vec![track("a"), track("b")], index: 0, shuffle: false }, "me");
    s = l.apply(&s, &Cmd::Repeat { mode: RepeatMode::All }, "me");
    s = l.advance(&s, false);
    s = l.advance(&s, false);
    assert_eq!(s.anchor.item.as_ref().unwrap().track.id, "a");
    assert_eq!(ids(&s.queue), ["b"]);
}

#[test]
fn pause_and_resume_keep_position() {
    let l = logic();
    let mut s = l.apply(&SessionSnapshot::default(), &Cmd::Add { track: track("a"), play_next: false }, "me");
    s.anchor.host_time_ms = 0;
    let s = l.apply(&s, &Cmd::Pause, "me");
    assert_eq!(s.anchor.position_ms, 1_000);
    assert!(!s.anchor.playing);
}

#[test]
fn wire_format_matches_android() {
    let msg = Msg::decode(r#"{"t":"hello","deviceId":"d","name":"n","color":5,"secret":"k","v":3}"#).unwrap();
    assert_eq!(msg, Msg::Hello { device_id: "d".into(), name: "n".into(), color: 5, secret: "k".into(), v: 3 });
    let skip = Msg::Command { cmd: Cmd::Skip }.encode();
    assert_eq!(skip, r#"{"t":"cmd","cmd":{"t":"skip"}}"#);
    let c = Msg::decode(r#"{"t":"cmd","cmd":{"t":"playAll","tracks":[{"id":"x","title":"t","artist":"a"}],"index":2}}"#).unwrap();
    assert!(matches!(c, Msg::Command { cmd: Cmd::PlayAll { index: 2, shuffle: false, .. } }));
    let state = Msg::decode(r#"{"t":"state","snapshot":{"sessionId":"s","transport":"LAN","repeat":"ALL","unknown":1}}"#).unwrap();
    match state {
        Msg::State { snapshot } => {
            assert_eq!(snapshot.transport, TransportKind::Lan);
            assert_eq!(snapshot.repeat, RepeatMode::All);
            assert!(snapshot.autoplay);
        }
        _ => panic!(),
    }
    assert_eq!(Msg::decode(r#"{"t":"bye"}"#), Some(Msg::Bye));
}

#[test]
fn join_uri_roundtrip() {
    let info = JoinInfo { session_id: "abcd2345".into(), secret: "k".repeat(16), host_name: "Lulu & Co".into(), transport: TransportKind::Lan, host: Some("192.168.1.4".into()), port: Some(4242) };
    assert_eq!(JoinInfo::parse(&info.to_uri()), Some(info));
    assert_eq!(JoinInfo::inspect("unison://join?v=2&s=a&k=b&h=1&p=2"), Parsed::Outdated);
    assert_eq!(JoinInfo::inspect("http://x"), Parsed::Invalid);
}

#[test]
fn clock_sync_picks_min_rtt() {
    let mut c = ClockSync::new();
    c.add_sample(0, 1_050, 100);
    c.add_sample(0, 1_010, 20);
    assert_eq!(c.rtt_ms(), Some(20));
    assert_eq!(c.offset_ms(), 1_000);
    assert_eq!(c.host_now(5), 1_005);
}

#[test]
fn sync_policy_bands() {
    assert_eq!(decide(10, false), SyncAction::Hold);
    assert_eq!(decide(10, true), SyncAction::Nudge(0.97));
    assert_eq!(decide(-60, false), SyncAction::Nudge(1.03));
    assert_eq!(decide(400, false), SyncAction::Jump);
}
