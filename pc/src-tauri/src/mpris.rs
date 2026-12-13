//! Touches média et lecteur affiché par le système : MPRIS sous Linux (waybar, KDE Connect, playerctl…), contrôles
//! média de Windows (SMTC : touches du clavier, panneau du volume, écran de verrouillage).
use souvlaki::{MediaControlEvent, MediaControls, MediaMetadata, MediaPlayback, MediaPosition, PlatformConfig, SeekDirection};
use std::sync::Mutex;
use std::time::Duration;
use unison_core::protocol::Cmd;
use unison_session::{Controller, UiEvent};

struct Last {
    uid: Option<String>,
    playing: bool,
    pos_ms: i64,
    at: std::time::Instant,
}

pub struct Mpris {
    controls: Mutex<MediaControls>,
    last: Mutex<Last>,
}

impl Mpris {
    /// `hwnd` : fenêtre principale, obligatoire sous Windows, ignorée ailleurs.
    pub fn new(ctl: Controller, hwnd: Option<*mut std::ffi::c_void>) -> Option<Mpris> {
        let mut controls = MediaControls::new(PlatformConfig { dbus_name: "unison", display_name: "Unison", hwnd }).ok()?;
        let c = ctl.clone();
        controls
            .attach(move |e: MediaControlEvent| {
                let snap = c.snapshot();
                match e {
                    MediaControlEvent::Play => c.dispatch(Cmd::Resume),
                    MediaControlEvent::Pause => c.dispatch(Cmd::Pause),
                    MediaControlEvent::Toggle => c.dispatch(if snap.anchor.playing { Cmd::Pause } else { Cmd::Resume }),
                    MediaControlEvent::Next => c.dispatch(Cmd::Skip),
                    MediaControlEvent::Previous => c.dispatch(Cmd::Previous),
                    MediaControlEvent::Stop => c.dispatch(Cmd::Pause),
                    MediaControlEvent::SetPosition(p) => c.dispatch(Cmd::Seek { position_ms: p.0.as_millis() as i64 }),
                    MediaControlEvent::SeekBy(dir, d) => {
                        let now = c.current_position().map(|p| p.1).unwrap_or(snap.anchor.position_ms);
                        let delta = d.as_millis() as i64;
                        let to = if matches!(dir, SeekDirection::Forward) { now + delta } else { now - delta };
                        c.dispatch(Cmd::Seek { position_ms: to.max(0) });
                    }
                    MediaControlEvent::Seek(dir) => {
                        let now = c.current_position().map(|p| p.1).unwrap_or(0);
                        let to = if matches!(dir, SeekDirection::Forward) { now + 10_000 } else { now - 10_000 };
                        c.dispatch(Cmd::Seek { position_ms: to.max(0) });
                    }
                    _ => {}
                }
            })
            .ok()?;
        Some(Mpris { controls: Mutex::new(controls), last: Mutex::new(Last { uid: None, playing: false, pos_ms: 0, at: std::time::Instant::now() }) })
    }

    fn set_playback(&self, playing: bool, has_track: bool, pos_ms: i64) {
        let progress = Some(MediaPosition(Duration::from_millis(pos_ms.max(0) as u64)));
        let pb = if !has_track {
            MediaPlayback::Stopped
        } else if playing {
            MediaPlayback::Playing { progress }
        } else {
            MediaPlayback::Paused { progress }
        };
        let _ = self.controls.lock().unwrap().set_playback(pb);
    }

    pub fn on_event(&self, ev: &UiEvent) {
        match ev {
            UiEvent::State { snapshot } => {
                let item = snapshot.anchor.item.as_ref();
                let uid = item.map(|i| i.uid.clone());
                let mut last = self.last.lock().unwrap();
                if last.uid != uid {
                    if let Some(i) = item {
                        let t = &i.track;
                        let _ = self.controls.lock().unwrap().set_metadata(MediaMetadata {
                            title: Some(&t.title),
                            artist: Some(&t.artist),
                            album: Some(&t.album),
                            cover_url: if t.cover.is_empty() { None } else { Some(&t.cover) },
                            duration: if t.duration_ms > 0 { Some(Duration::from_millis(t.duration_ms as u64)) } else { None },
                        });
                    }
                    last.uid = uid;
                    last.pos_ms = snapshot.anchor.position_ms;
                    last.at = std::time::Instant::now();
                    last.playing = snapshot.anchor.playing;
                    self.set_playback(snapshot.anchor.playing, item.is_some(), snapshot.anchor.position_ms);
                } else if last.playing != snapshot.anchor.playing {
                    last.playing = snapshot.anchor.playing;
                    last.pos_ms = snapshot.anchor.position_ms;
                    last.at = std::time::Instant::now();
                    self.set_playback(snapshot.anchor.playing, item.is_some(), snapshot.anchor.position_ms);
                }
            }
            UiEvent::Position { uid, position_ms, playing, .. } => {
                let mut last = self.last.lock().unwrap();
                if last.uid != *uid {
                    return;
                }
                let expected = last.pos_ms + if last.playing { last.at.elapsed().as_millis() as i64 } else { 0 };
                if (expected - position_ms).abs() > 1_500 {
                    last.pos_ms = *position_ms;
                    last.at = std::time::Instant::now();
                    last.playing = *playing;
                    self.set_playback(*playing, uid.is_some(), *position_ms);
                }
            }
            _ => {}
        }
    }
}
