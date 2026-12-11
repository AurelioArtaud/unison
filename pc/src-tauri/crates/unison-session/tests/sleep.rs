use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};
use unison_audio::Sink;
use unison_core::model::*;
use unison_core::protocol::Cmd;
use unison_core::session_logic::system_now;
use unison_core::sleep_timer::SleepTimer;
use unison_library::Library;
use unison_session::{Config, Controller};

/// WAV mono 16 bits silencieux. Les « téléchargements » sont lus d'après leur contenu, pas leur extension.
fn wav(path: &Path, secs: u32) {
    let rate = 8_000u32;
    let len = rate * secs * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&len.to_le_bytes());
    b.resize(b.len() + len as usize, 0);
    std::fs::write(path, b).unwrap();
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// Contrôleur qui lit deux titres locaux de 2 s, « a » puis « b ».
fn playing(rt: &tokio::runtime::Runtime, name: &str) -> (Controller, Dir) {
    let dir = Dir(std::env::temp_dir().join(format!("unison-sleep-{name}-{}", std::process::id())));
    std::fs::create_dir_all(&dir.0).unwrap();
    wav(&dir.0.join("a.m4a"), 2);
    wav(&dir.0.join("b.m4a"), 2);
    let c = Controller::start(
        Config { sources: Arc::new(|_| None), me: Member { id: "me".into(), name: "Moi".into(), color: 1, is_host: true }, yt_dlp: "false".into(), downloads_dir: Some(dir.0.clone()), sink: Sink::Discard { rate: 48_000 } },
        Arc::new(Library::in_memory().unwrap()),
        Arc::new(|_| {}),
        rt.handle().clone(),
    )
    .unwrap();
    c.dispatch(Cmd::Autoplay { on: false });
    let t = |id: &str| Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 2_000, ..Default::default() };
    c.dispatch(Cmd::PlayAll { tracks: vec![t("a"), t("b")], index: 0, shuffle: false });
    (c, dir)
}

fn wait(f: impl Fn() -> bool, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

fn current(c: &Controller) -> String {
    c.snapshot().anchor.item.map(|i| i.track.id).unwrap_or_default()
}

#[test]
fn track_end_leaves_next_track_paused() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (c, _d) = playing(&rt, "end");
    std::thread::sleep(Duration::from_millis(500));
    c.set_sleep_timer(SleepTimer::TrackEnd);
    assert!(wait(|| current(&c) == "b", 6), "la file n'a pas avancé");
    assert!(!c.snapshot().anchor.playing, "le titre suivant joue");
    assert_eq!(c.sleep_timer(), None);

    // La lecture reprend normalement ensuite.
    c.dispatch(Cmd::Resume);
    assert!(wait(|| c.current_position().is_some_and(|(_, ms)| ms > 300), 5), "le titre suivant ne démarre pas");
}

#[test]
fn duration_pauses_and_clears() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (c, _d) = playing(&rt, "time");
    c.set_sleep_timer(SleepTimer::At(system_now() + 500));
    assert!(wait(|| !c.snapshot().anchor.playing, 3), "pas de pause");
    assert!(wait(|| c.sleep_timer().is_none(), 1));
    assert_eq!(current(&c), "a");
}

#[test]
fn cancelled_timer_lets_music_chain() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (c, _d) = playing(&rt, "cancel");
    c.set_sleep_timer(SleepTimer::TrackEnd);
    c.cancel_sleep_timer();
    assert!(wait(|| current(&c) == "b", 6));
    assert!(c.snapshot().anchor.playing);
}

#[test]
fn opening_a_session_cancels_timer() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (c, _d) = playing(&rt, "shared");
    c.set_sleep_timer(SleepTimer::in_minutes(5, system_now()));
    rt.block_on(unison_session::host_start(&c)).unwrap();
    assert!(wait(|| c.sleep_timer().is_none(), 2), "minuteur conservé en session");
    c.set_sleep_timer(SleepTimer::TrackEnd);
    assert_eq!(c.sleep_timer(), None);
    unison_session::host_stop(&c);
}

#[test]
fn track_end_on_the_last_track_does_not_stay_armed() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let (c, _d) = playing(&rt, "last");
    // Dernier titre de la file : rien ne suit.
    let t = |id: &str| Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 2_000, ..Default::default() };
    c.dispatch(Cmd::PlayAll { tracks: vec![t("a"), t("b")], index: 1, shuffle: false });
    assert!(wait(|| current(&c) == "b" && c.current_position().is_some_and(|(_, ms)| ms > 200), 5), "b ne démarre pas");
    c.set_sleep_timer(SleepTimer::TrackEnd);
    assert!(wait(|| c.sleep_timer().is_none(), 6), "le minuteur reste armé après la fin de la file");
}
