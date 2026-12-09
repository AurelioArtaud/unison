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
