use std::io::Write;
use std::sync::mpsc;
use std::sync::Arc;
use std::time::{Duration, Instant};
use unison_audio::{Engine, Event, FileSource, HttpSource, Opener, Sink};

fn wav(path: &std::path::Path, secs: f32, freq: f32, rate: u32) {
    let n = (secs * rate as f32) as u32;
    let mut f = std::fs::File::create(path).unwrap();
    f.write_all(b"RIFF").unwrap();
    f.write_all(&(36 + n * 4).to_le_bytes()).unwrap();
    f.write_all(b"WAVEfmt ").unwrap();
    f.write_all(&16u32.to_le_bytes()).unwrap();
    f.write_all(&1u16.to_le_bytes()).unwrap();
    f.write_all(&2u16.to_le_bytes()).unwrap();
    f.write_all(&rate.to_le_bytes()).unwrap();
    f.write_all(&(rate * 4).to_le_bytes()).unwrap();
    f.write_all(&4u16.to_le_bytes()).unwrap();
    f.write_all(&16u16.to_le_bytes()).unwrap();
    f.write_all(b"data").unwrap();
    f.write_all(&(n * 4).to_le_bytes()).unwrap();
    for i in 0..n {
        let v = ((i as f32 * freq * 2.0 * std::f32::consts::PI / rate as f32).sin() * 8000.0) as i16;
        f.write_all(&v.to_le_bytes()).unwrap();
        f.write_all(&v.to_le_bytes()).unwrap();
    }
}

fn wait_for(rx: &mpsc::Receiver<Event>, want: impl Fn(&Event) -> bool, secs: u64) -> Option<Event> {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if let Ok(e) = rx.recv_timeout(Duration::from_millis(50)) {
            if want(&e) {
                return Some(e);
            }
        }
    }
    None
}

fn setup() -> (Engine, mpsc::Receiver<Event>, tempdir::Dir) {
    let dir = tempdir::Dir::new();
    wav(&dir.path.join("a.wav"), 1.0, 440.0, 44_100);
    wav(&dir.path.join("b.wav"), 1.0, 660.0, 44_100);
    wav(&dir.path.join("c.wav"), 6.0, 220.0, 44_100);
    let base = dir.path.clone();
    let opener: Opener = Arc::new(move |id| {
        let f = std::fs::File::open(base.join(format!("{id}.wav"))).map_err(|e| e.to_string())?;
        Ok(Box::new(FileSource(f)))
    });
    let (tx, rx) = mpsc::channel();
    let e = Engine::start(opener, tx, Sink::Discard { rate: 48_000 }).unwrap();
    (e, rx, dir)
}

mod tempdir {
    pub struct Dir { pub path: std::path::PathBuf }
    impl Dir {
        pub fn new() -> Self {
            let p = std::env::temp_dir().join(format!("unison-test-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
            std::fs::create_dir_all(&p).unwrap();
            Dir { path: p }
        }
    }
    impl Drop for Dir { fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.path); } }
}

#[test]
fn gapless_chain_and_end() {
    let (e, rx, _d) = setup();
    e.play(1, "a", 0);
    e.preload(2, "b");
    e.set_playing(true);
    assert_eq!(wait_for(&rx, |e| matches!(e, Event::Started { token: 1 }), 3), Some(Event::Started { token: 1 }));
    let t0 = Instant::now();
    assert!(wait_for(&rx, |e| matches!(e, Event::Started { token: 2 }), 4).is_some(), "pas d'enchaînement");
    let gap = t0.elapsed().as_secs_f32();
    assert!((0.6..1.5).contains(&gap), "enchaînement à {gap}s");
    assert!(wait_for(&rx, |e| matches!(e, Event::Ended { token: 2 }), 4).is_some(), "pas de fin");
}

#[test]
fn position_advances_pause_and_seek() {
    let (e, rx, _d) = setup();
    e.play(7, "c", 0);
    e.set_playing(true);
    wait_for(&rx, |e| matches!(e, Event::Started { token: 7 }), 3).unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    let (tok, p1) = e.position().unwrap();
    assert_eq!(tok, 7);
    assert!((700..1500).contains(&p1), "p1={p1}");
    e.set_playing(false);
    std::thread::sleep(Duration::from_millis(100));
    let (_, p2) = e.position().unwrap();
    std::thread::sleep(Duration::from_millis(400));
    let (_, p3) = e.position().unwrap();
    assert!((p3 - p2).abs() < 30, "la pause avance: {p2} -> {p3}");
    e.seek(4000);
    e.set_playing(true);
    std::thread::sleep(Duration::from_millis(500));
    let (_, p4) = e.position().unwrap();
    assert!((4000..4900).contains(&p4), "p4={p4}");
}

#[test]
fn speed_nudge_changes_rate() {
    let (e, rx, _d) = setup();
    e.set_speed(1.03);
    e.play(9, "c", 0);
    e.set_playing(true);
    wait_for(&rx, |e| matches!(e, Event::Started { token: 9 }), 3).unwrap();
    std::thread::sleep(Duration::from_millis(2000));
    let (_, p) = e.position().unwrap();
    assert!((1800..2400).contains(&p) && p > 1990, "p={p}");
}

#[test]
fn unknown_track_reports_error() {
    let (e, rx, _d) = setup();
    e.play(3, "nope", 0);
    assert!(wait_for(&rx, |e| matches!(e, Event::Error { token: 3, .. }), 3).is_some());
}

#[test]
#[ignore = "réseau"]
fn live_youtube_stream() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let resolver = unison_net::resolve::Resolver::new("yt-dlp");
    let handle = rt.handle().clone();
    let opener: Opener = Arc::new(move |id| {
        let s = handle.block_on(resolver.resolve(id)).map_err(|e| e.to_string())?;
        let src = HttpSource::open(s.url, s.headers, s.content_length).map_err(|e| e.to_string())?;
        Ok(Box::new(src))
    });
    let (tx, rx) = mpsc::channel();
    let e = Engine::start(opener, tx, Sink::Discard { rate: 48_000 }).unwrap();
    e.play(1, "Jb6gcoR266U", 0);
    e.set_playing(true);
    assert!(wait_for(&rx, |e| matches!(e, Event::Started { token: 1 }), 30).is_some(), "pas de démarrage");
    std::thread::sleep(Duration::from_secs(3));
    let (_, p) = e.position().unwrap();
    println!("position après 3s: {p} ms");
    assert!((2000..4000).contains(&p));
    e.seek(200_000);
    std::thread::sleep(Duration::from_secs(2));
    let (_, p) = e.position().unwrap();
    println!("position après seek: {p} ms");
    assert!((200_000..204_000).contains(&p));
}

#[test]
#[ignore = "carte son"]
fn real_device_plays_tone() {
    let dir = tempdir::Dir::new();
    wav(&dir.path.join("a.wav"), 2.0, 440.0, 44_100);
    let base = dir.path.clone();
    let opener: Opener = Arc::new(move |id| {
        let f = std::fs::File::open(base.join(format!("{id}.wav"))).map_err(|e| e.to_string())?;
        Ok(Box::new(FileSource(f)))
    });
    let (tx, rx) = mpsc::channel();
    let e = Engine::start(opener, tx, Sink::Device).unwrap();
    e.set_volume(0.2);
    e.play(1, "a", 0);
    e.set_playing(true);
    assert!(wait_for(&rx, |e| matches!(e, Event::Ended { token: 1 }), 6).is_some());
}
