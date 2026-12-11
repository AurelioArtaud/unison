#[derive(Debug, Clone, Copy, PartialEq)]
pub enum SyncAction {
    Hold,
    Nudge(f32),
    Jump,
}

pub const DEAD_BAND_MS: i64 = 25;
pub const SETTLED_MS: i64 = 8;
pub const NUDGE_BAND_MS: i64 = 150;
pub const FAST: f32 = 1.03;
pub const SLOW: f32 = 0.97;

pub fn decide(drift_ms: i64, nudging: bool) -> SyncAction {
    let d = drift_ms.abs();
    if d > NUDGE_BAND_MS {
        SyncAction::Jump
    } else if d <= if nudging { SETTLED_MS } else { DEAD_BAND_MS } {
        SyncAction::Hold
    } else {
        SyncAction::Nudge(if drift_ms > 0 { SLOW } else { FAST })
    }
}
