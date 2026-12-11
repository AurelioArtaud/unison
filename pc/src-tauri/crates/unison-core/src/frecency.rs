//! Score « récent et fréquent » : une chaleur qui gagne 1 à chaque écoute et perd la moitié chaque semaine.
use serde::{Deserialize, Serialize};

pub const HALF_LIFE_MS: i64 = 7 * 24 * 3_600_000;
pub const SESSION_GAP_MS: i64 = 30 * 60_000;

pub fn at(heat: f64, heat_at: i64, now: i64) -> f64 {
    if heat <= 0.0 {
        return 0.0;
    }
    let age = (now - heat_at).max(0) as f64;
    heat * 0.5f64.powf(age / HALF_LIFE_MS as f64)
}

pub fn bump(heat: f64, heat_at: i64, now: i64) -> f64 {
    at(heat, heat_at, now) + 1.0
}

pub mod kind {
    pub const PLAYLIST: &str = "playlist";
    pub const ALBUM: &str = "album";
    pub const YT_PLAYLIST: &str = "ytplaylist";
    pub const ARTIST: &str = "artist";
    pub const FAVORITES: &str = "favorites";
    pub const MOST_PLAYED: &str = "most";
    pub const DOWNLOADS: &str = "downloads";
}

pub const RADIO: &str = "~radio";

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PlayContext {
    pub key: String,
    pub kind: String,
    pub title: String,
    #[serde(default)]
    pub subtitle: String,
    #[serde(default)]
    pub thumbnail: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ContextRow {
    pub ctx: PlayContext,
    pub last_at: i64,
    pub heat: f64,
    pub heat_at: i64,
}

/// Nouvel état d'un contexte qu'on vient d'écouter : sa date avance toujours, sa chaleur seulement si la
/// précédente écoute date de plus de `SESSION_GAP_MS`.
pub fn touch(row: Option<&ContextRow>, ctx: &PlayContext, now: i64) -> ContextRow {
    match row {
        None => ContextRow { ctx: ctx.clone(), last_at: now, heat: 1.0, heat_at: now },
        Some(r) => {
            let fresh = now - r.last_at >= SESSION_GAP_MS;
            ContextRow {
                ctx: ctx.clone(),
                last_at: now,
                heat: if fresh { bump(r.heat, r.heat_at, now) } else { r.heat },
                heat_at: if fresh { now } else { r.heat_at },
            }
        }
    }
}

/// Raccourcis du haut de l'accueil : les plus chauds, avec toujours les `recent` derniers écoutés,
/// du plus récent au plus ancien. `cold` complète s'il manque des écoutes.
pub fn shortcuts(rows: &[ContextRow], cold: &[PlayContext], now: i64, slots: usize, recent: usize) -> Vec<PlayContext> {
    let mut latest: Vec<&ContextRow> = rows.iter().collect();
    latest.sort_by_key(|r| std::cmp::Reverse(r.last_at));
    let mut hottest: Vec<&ContextRow> = rows.iter().collect();
    hottest.sort_by(|a, b| at(b.heat, b.heat_at, now).partial_cmp(&at(a.heat, a.heat_at, now)).unwrap_or(std::cmp::Ordering::Equal));
    let mut chosen: Vec<&ContextRow> = vec![];
    for r in latest.into_iter().take(recent).chain(hottest) {
        if !chosen.iter().any(|c| c.ctx.key == r.ctx.key) {
            chosen.push(r);
        }
    }
    chosen.truncate(slots);
    chosen.sort_by_key(|r| std::cmp::Reverse(r.last_at));
    let mut out: Vec<PlayContext> = chosen.iter().map(|r| r.ctx.clone()).collect();
    for c in cold {
        if out.len() >= slots {
            break;
        }
        if !out.iter().any(|o| o.key == c.key) {
            out.push(c.clone());
        }
    }
    out
}
