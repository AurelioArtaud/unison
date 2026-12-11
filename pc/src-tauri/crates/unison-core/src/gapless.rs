use crate::model::{QueueItem, RepeatMode, SessionSnapshot};

pub fn upcoming(s: &SessionSnapshot) -> Option<QueueItem> {
    let current = s.anchor.item.as_ref()?;
    if s.repeat == RepeatMode::One {
        return Some(current.clone());
    }
    if let Some(first) = s.queue.first() {
        return Some(first.clone());
    }
    if s.repeat == RepeatMode::All && s.shuffle && !s.history.is_empty() {
        return None;
    }
    if s.repeat == RepeatMode::All {
        return Some(s.history.first().unwrap_or(current).clone());
    }
    None
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Step {
    Keep,
    Jump(usize),
    Load,
}

pub fn step(playlist: &[String], current_index: usize, want: &str) -> Step {
    if playlist.get(current_index).map(String::as_str) == Some(want) {
        return Step::Keep;
    }
    match playlist.iter().position(|u| u == want) {
        Some(i) => Step::Jump(i),
        None => Step::Load,
    }
}

pub fn needs_jump(shared: bool, anchor_changed: bool, drift_ms: i64, solo_tol: i64, shared_tol: i64) -> bool {
    if shared {
        drift_ms.abs() > shared_tol
    } else {
        anchor_changed && drift_ms.abs() > solo_tol
    }
}
