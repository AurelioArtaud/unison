use unison_core::model::Track;
use unison_sync::resume::{Playing, Publisher, Remote, offer};

fn track(id: &str) -> Track {
    Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 200_000, ..Default::default() }
}

fn playing(id: &str, position_ms: i64, playing: bool) -> Playing {
    Playing { track: track(id), position_ms, playing }
}

#[test]
fn a_device_that_has_not_played_stays_silent() {
    assert!(!Publisher::default().due(&playing("a", 30_000, false), 0));
    assert!(Publisher::default().due(&playing("a", 0, true), 0));
}

#[test]
fn changes_are_sent_at_once_and_progress_from_time_to_time() {
    let mut p = Publisher::default();
    p.sent(playing("a", 0, true), 0);
    assert!(!p.due(&playing("a", 4_000, true), 4_000));
    assert!(p.due(&playing("a", 15_000, true), 15_000));
    assert!(p.due(&playing("a", 90_000, true), 4_000), "saut");
    assert!(p.due(&playing("b", 0, true), 4_000), "autre titre");
    assert!(p.due(&playing("a", 4_000, false), 4_000), "pause");
    p.sent(playing("a", 4_000, false), 4_000);
    assert!(!p.due(&playing("a", 4_000, false), 600_000), "toujours en pause");
}

fn remote(device: &str, position_ms: i64, playing: bool, changed_at: i64) -> Remote {
    Remote { device: device.into(), device_name: "téléphone".into(), track: track("a"), position_ms, playing, changed_at }
}

#[test]
fn offers_the_other_device_at_the_right_position() {
    let live = offer(remote("phone", 10_000, true, 1_000), "pc", 11_000).unwrap();
    assert_eq!((live.position_ms, live.live), (20_000, true));
    // Plus de nouvelles depuis longtemps : la position reste celle donnée.
    let stale = offer(remote("phone", 10_000, true, 0), "pc", 600_000).unwrap();
    assert_eq!((stale.position_ms, stale.live), (10_000, false));
}

#[test]
fn no_offer_for_own_old_or_finished_playback() {
    assert!(offer(remote("pc", 10_000, false, 0), "pc", 1_000).is_none());
    assert!(offer(remote("phone", 10_000, false, 0), "pc", 13 * 3_600_000).is_none());
    assert!(offer(remote("phone", 198_000, false, 0), "pc", 1_000).is_none());
}

#[test]
fn a_file_from_the_other_devices_disk_is_not_offered() {
    let mut r = remote("phone", 10_000, true, 1_000);
    r.track = track("local:abc123");
    assert!(offer(r, "pc", 2_000).is_none());
}
