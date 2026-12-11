use unison_core::bass_boost::BassBoost;

fn sine(freq: f32, n: usize, sr: f32) -> Vec<f32> {
    (0..n).flat_map(|i| { let v = 0.3 * (2.0 * std::f32::consts::PI * freq * i as f32 / sr).sin(); [v, v] }).collect()
}

#[test]
fn level_zero_is_bit_exact() {
    let mut d = BassBoost::new(48_000, 2);
    let src = sine(440.0, 4_800, 48_000.0);
    let mut out = src.clone();
    d.process(&mut out);
    assert_eq!(src, out);
}

#[test]
fn boosts_bass_and_never_clips() {
    let mut d = BassBoost::new(48_000, 2);
    d.set_level(5);
    let mut low = sine(50.0, 48_000, 48_000.0);
    let before = low.iter().map(|v| v.abs()).fold(0.0, f32::max);
    d.process(&mut low);
    let tail = &low[low.len() / 2..];
    let after = tail.iter().map(|v| v.abs()).fold(0.0, f32::max);
    assert!(after > before * 0.9 && after <= 0.989 + 1e-6, "after={after}");
    let mut loud: Vec<f32> = vec![1.0; 4_800];
    d.process(&mut loud);
    assert!(loud.iter().all(|v| v.abs() <= 0.99));
}

use unison_core::frecency::*;

fn ctx(k: &str) -> PlayContext { PlayContext { key: k.into(), kind: "album".into(), title: k.into(), subtitle: String::new(), thumbnail: String::new() } }

#[test]
fn heat_halves_each_week() {
    let h = at(8.0, 0, HALF_LIFE_MS);
    assert!((h - 4.0).abs() < 1e-9);
    assert_eq!(at(0.0, 0, 100), 0.0);
    assert!((bump(2.0, 0, HALF_LIFE_MS) - 2.0).abs() < 1e-9);
}

#[test]
fn touch_counts_a_session_once() {
    let c = ctx("a");
    let r1 = touch(None, &c, 1_000);
    let r2 = touch(Some(&r1), &c, 1_000 + 60_000);
    assert_eq!(r2.heat, 1.0);
    assert_eq!(r2.last_at, 61_000);
    let r3 = touch(Some(&r2), &c, 61_000 + SESSION_GAP_MS);
    assert!(r3.heat > 1.9);
}

#[test]
fn shortcuts_keep_recent_and_hot() {
    let rows = vec![
        ContextRow { ctx: ctx("old-hot"), last_at: 10, heat: 9.0, heat_at: 10 },
        ContextRow { ctx: ctx("new"), last_at: 1_000, heat: 1.0, heat_at: 1_000 },
        ContextRow { ctx: ctx("mid"), last_at: 500, heat: 1.0, heat_at: 500 },
    ];
    let s = shortcuts(&rows, &[ctx("cold")], 1_000, 3, 2);
    let keys: Vec<_> = s.iter().map(|c| c.key.as_str()).collect();
    assert_eq!(keys, ["new", "mid", "old-hot"]);
    let s = shortcuts(&rows[..1], &[ctx("cold"), ctx("c2")], 1_000, 3, 2);
    assert_eq!(s.len(), 3);
}
