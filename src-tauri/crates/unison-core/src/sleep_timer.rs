//! Minuteur de sommeil, sans effet de bord : le contrôleur l'interroge à chaque tick pour savoir quel volume
//! appliquer (le son baisse doucement sur les dernières secondes) et s'il faut arrêter la musique.
//! Même comportement que l'app Android.

/// Durée de la baisse du volume avant l'arrêt.
pub const FADE_MS: i64 = 15_000;
/// Durée maximale d'un minuteur : 12 heures.
pub const MAX_MIN: u32 = 720;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SleepTimer {
    /// Arrêt à cette heure (ms depuis l'époque Unix).
    At(i64),
    /// Arrêt quand le titre en cours se termine.
    TrackEnd,
}

impl SleepTimer {
    /// Arrêt dans `minutes` minutes, bornées entre 1 et [`MAX_MIN`].
    pub fn in_minutes(minutes: u32, now_ms: i64) -> Self {
        Self::At(now_ms + minutes.clamp(1, MAX_MIN) as i64 * 60_000)
    }

    pub fn ends_at_ms(self) -> Option<i64> {
        match self {
            Self::At(t) => Some(t),
            Self::TrackEnd => None,
        }
    }

    /// Multiplicateur de volume, de 1 (plein) à 0. Toujours 1 pour « à la fin du titre ».
    pub fn gain(self, now_ms: i64) -> f32 {
        match self {
            Self::At(end) => ((end - now_ms) as f32 / FADE_MS as f32).clamp(0.0, 1.0),
            Self::TrackEnd => 1.0,
        }
    }

    /// L'heure d'arrêt est passée.
    pub fn due(self, now_ms: i64) -> bool {
        self.ends_at_ms().is_some_and(|end| now_ms >= end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duration_is_bounded() {
        assert_eq!(SleepTimer::in_minutes(0, 0), SleepTimer::At(60_000));
        assert_eq!(SleepTimer::in_minutes(27, 1_000), SleepTimer::At(1_000 + 27 * 60_000));
        assert_eq!(SleepTimer::in_minutes(10_000, 0), SleepTimer::At(MAX_MIN as i64 * 60_000));
    }

    #[test]
    fn volume_fades_over_last_seconds() {
        let t = SleepTimer::At(100_000);
        assert_eq!(t.gain(0), 1.0);
        assert_eq!(t.gain(100_000 - FADE_MS), 1.0);
        assert_eq!(t.gain(100_000 - FADE_MS / 2), 0.5);
        assert_eq!(t.gain(100_000), 0.0);
        assert_eq!(t.gain(200_000), 0.0);
    }

    #[test]
    fn due_only_once_time_is_reached() {
        let t = SleepTimer::At(5_000);
        assert!(!t.due(4_999));
        assert!(t.due(5_000));
    }

    #[test]
    fn track_end_never_fades_nor_expires() {
        assert_eq!(SleepTimer::TrackEnd.gain(i64::MAX), 1.0);
        assert!(!SleepTimer::TrackEnd.due(i64::MAX));
        assert_eq!(SleepTimer::TrackEnd.ends_at_ms(), None);
    }
}
