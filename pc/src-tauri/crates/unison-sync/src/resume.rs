//! Reprise de lecture : chaque appareil dit au compte ce qu'il joue, et les autres proposent de le reprendre.
//! Mêmes règles que `Resume.kt` dans l'app Android.
use serde::Serialize;
use unison_core::model::Track;

/// Pendant la lecture, la position est redonnée à ce rythme.
const EVERY_MS: i64 = 60_000;
/// Un écart plus grand que ça avec la position attendue est un saut : il est signalé tout de suite.
const JUMP_MS: i64 = 5_000;
/// Au-delà, un appareil qui se disait en lecture ne donne plus de nouvelles : sa position n'avance plus.
const LIVE_MS: i64 = 90_000;
/// Une écoute plus ancienne n'est plus proposée.
const OFFER_FOR_MS: i64 = 12 * 3_600_000;

/// Ce que joue cet appareil à un instant donné.
#[derive(Debug, Clone, PartialEq)]
pub struct Playing {
    pub track: Track,
    pub position_ms: i64,
    pub playing: bool,
}

/// Décide quand envoyer son état. Un appareil qui n'a rien joué depuis son lancement n'envoie rien : il
/// écraserait ce qu'un autre est en train d'écouter.
#[derive(Debug, Default)]
pub struct Publisher {
    last: Option<(Playing, i64)>,
}

impl Publisher {
    pub fn due(&self, now: &Playing, at: i64) -> bool {
        let Some((last, sent_at)) = &self.last else { return now.playing };
        let expected = last.position_ms + if last.playing { at - sent_at } else { 0 };
        let changed = last.track.id != now.track.id || last.playing != now.playing || (now.position_ms - expected).abs() > JUMP_MS;
        changed || (now.playing && at - sent_at >= EVERY_MS)
    }

    pub fn sent(&mut self, now: Playing, at: i64) {
        self.last = Some((now, at));
    }
}

/// L'état enregistré sur le compte.
#[derive(Debug, Clone)]
pub struct Remote {
    pub device: String,
    pub device_name: String,
    pub track: Track,
    pub position_ms: i64,
    pub playing: bool,
    pub changed_at: i64,
}

/// Une écoute à reprendre.
#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Offer {
    /// L'appareil qui écoutait.
    pub device: String,
    pub track: Track,
    pub position_ms: i64,
    pub device_name: String,
    /// Vrai si l'autre appareil est en train de jouer.
    pub live: bool,
    pub changed_at: i64,
}

/// Ce qu'on peut proposer à l'appareil `me`, ou rien.
pub fn offer(r: Remote, me: &str, at: i64) -> Option<Offer> {
    let age = (at - r.changed_at).max(0);
    // A file on the other device's disk ("local:…") cannot be played here.
    if r.device == me || r.track.id.is_empty() || unison_library::local::is_local(&r.track.id) || age > OFFER_FOR_MS {
        return None;
    }
    let live = r.playing && age <= LIVE_MS;
    let position = r.position_ms + if live { age } else { 0 };
    // Presque fini : rien à reprendre.
    if r.track.duration_ms > 0 && position >= r.track.duration_ms - JUMP_MS {
        return None;
    }
    Some(Offer { device: r.device, track: r.track, position_ms: position.max(0), device_name: r.device_name, live, changed_at: r.changed_at })
}
