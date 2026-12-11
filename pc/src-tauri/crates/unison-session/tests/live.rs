use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use unison_audio::Sink;
use unison_core::model::*;
use unison_core::protocol::Cmd;
use unison_library::Library;
use unison_session::{Config, Controller, UiEvent};

fn track(id: &str, secs: i64) -> Track {
    Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: secs * 1000, ..Default::default() }
}

#[test]
#[ignore = "réseau"]
fn plays_chains_and_records() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let events: Arc<Mutex<Vec<UiEvent>>> = Default::default();
    let ev = events.clone();
    let ui: unison_session::UiSink = Arc::new(move |e| ev.lock().unwrap().push(e));
    let lib = Arc::new(Library::in_memory().unwrap());
    let c = Controller::start(
        Config { sources: Arc::new(|_| None), me: Member { id: "me".into(), name: "Lulu".into(), color: 1, is_host: true }, yt_dlp: "yt-dlp".into(), downloads_dir: None, sink: Sink::Discard { rate: 48_000 } },
        lib.clone(),
        ui,
        rt.handle().clone(),
    )
    .unwrap();
    // Around the World (7:10) puis Veridis Quo (5:45)
    c.play_tracks(vec![track("Jb6gcoR266U", 430), track("qe8Q7mjxjig", 346)], 0, false, None);
    let wait = |cond: &dyn Fn() -> bool, secs: u64| {
        let end = Instant::now() + Duration::from_secs(secs);
        while Instant::now() < end {
            if cond() { return true; }
            std::thread::sleep(Duration::from_millis(100));
        }
        false
    };
    assert!(wait(&|| c.current_position().is_some_and(|p| p.1 > 500), 40), "pas de lecture");
    println!("lecture ok: {:?}", c.current_position());
    // Saut à 4 s de la fin : le suivant doit s'enchaîner tout seul.
    c.dispatch(Cmd::Seek { position_ms: 426_000 });
    assert!(wait(&|| c.snapshot().anchor.item.as_ref().is_some_and(|i| i.track.id == "qe8Q7mjxjig"), 40), "pas d'enchaînement");
    println!("enchaîné: {:?}", c.snapshot().anchor.item.map(|i| i.track.id));
    assert!(wait(&|| c.current_position().is_some_and(|p| p.1 > 300 && p.1 < 20_000), 20), "le suivant ne joue pas");
    println!("suivant: {:?}", c.current_position());
    assert_eq!(c.snapshot().history.len(), 1);
    assert!(lib.history(10).unwrap().len() >= 1);
    // Pause : la position ne bouge plus.
    c.dispatch(Cmd::Pause);
    std::thread::sleep(Duration::from_millis(400));
    let p1 = c.current_position().unwrap().1;
    std::thread::sleep(Duration::from_millis(600));
    let p2 = c.current_position().unwrap().1;
    assert!((p2 - p1).abs() < 40, "{p1} -> {p2}");
    assert!(events.lock().unwrap().iter().any(|e| matches!(e, UiEvent::Position { .. })));
}
