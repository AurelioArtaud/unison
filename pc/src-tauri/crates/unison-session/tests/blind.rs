use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use unison_audio::Sink;
use unison_core::model::*;
use unison_core::protocol::Cmd;
use unison_library::Library;
use unison_session::{Config, Controller, UiEvent};

/// WAV mono silencieux, rangé comme un téléchargement.
fn wav(path: &std::path::Path, secs: u32) {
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

fn track(id: &str) -> Track {
    Track { id: id.into(), title: format!("secret {id}"), artist: "mystère".into(), duration_ms: 30_000, ..Default::default() }
}

fn wait(f: impl Fn() -> bool) -> bool {
    let end = Instant::now() + Duration::from_secs(5);
    while Instant::now() < end {
        if f() {
            return true;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    false
}

#[test]
fn clip_is_hidden_not_recorded_and_queue_comes_back() {
    let dir = std::env::temp_dir().join(format!("unison-blind-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    for id in ["a", "b", "x"] {
        wav(&dir.join(format!("{id}.m4a")), 30);
    }
    let rt = tokio::runtime::Runtime::new().unwrap();
    let shown: Arc<Mutex<Vec<String>>> = Default::default();
    let seen = shown.clone();
    let lib = Arc::new(Library::in_memory().unwrap());
    let c = Controller::start(
        Config { sources: Arc::new(|_| None), me: Member { id: "me".into(), name: "Moi".into(), color: 1, is_host: true }, yt_dlp: "false".into(), downloads_dir: Some(dir.clone()), sink: Sink::Discard { rate: 48_000 } },
        lib.clone(),
        Arc::new(move |e| {
            if let UiEvent::State { snapshot } = e {
                seen.lock().unwrap().extend(snapshot.anchor.item.map(|i| format!("{} {} {}", i.track.id, i.track.title, i.track.artist)));
            }
        }),
        rt.handle().clone(),
    )
    .unwrap();

    c.dispatch(Cmd::Autoplay { on: false });
    c.dispatch(Cmd::PlayAll { tracks: vec![track("a"), track("b")], index: 0, shuffle: false });
    assert!(wait(|| c.current_position().is_some_and(|p| p.1 > 200)));
    assert!(wait(|| lib.history(10).unwrap().len() == 1));
    shown.lock().unwrap().clear();

    assert!(c.blind_clip(track("x"), 0).is_err(), "extrait sans partie");
    assert!(!c.in_blind_test());
    c.blind_start().unwrap();
    // Other devices of the account (remote control, resume) must not see or drive the game.
    assert!(c.in_blind_test());
    let uid = c.blind_clip(track("x"), 10_000).unwrap();
    assert!(wait(|| c.current_position().is_some_and(|(u, ms)| u == uid && ms > 10_200)), "l'extrait ne démarre pas au bon endroit");

    // Les touches média ne peuvent pas sauter l'extrait.
    c.dispatch(Cmd::Skip);
    assert_eq!(c.snapshot().anchor.item.unwrap().uid, uid);

    let during = shown.lock().unwrap().clone();
    assert!(!during.is_empty() && during.iter().all(|s| !s.contains("secret") && !s.contains("mystère") && !s.starts_with('x')), "titre visible : {during:?}");
    assert_eq!(lib.history(10).unwrap().len(), 1, "l'extrait est dans l'historique");

    c.blind_end();
    assert!(!c.in_blind_test());
    let s = c.snapshot();
    assert_eq!(s.anchor.item.unwrap().track.id, "a");
    assert!(!s.anchor.playing);
    assert!(s.anchor.position_ms > 0);
    assert_eq!(s.queue.len(), 1);
    // Et la lecture repart.
    c.dispatch(Cmd::Resume);
    assert!(wait(|| c.snapshot().anchor.playing && c.current_position().is_some()));
    let _ = std::fs::remove_dir_all(dir);
}

