//! Rééchantillonneur stéréo par interpolation cubique (Catmull-Rom), à rapport variable (rattrapage de vitesse).

pub struct Resampler {
    in_rate: f64,
    out_rate: f64,
    buf: Vec<[f32; 2]>,
    pos: f64,
}

impl Resampler {
    pub fn new(in_rate: u32, out_rate: u32) -> Self {
        Self { in_rate: in_rate as f64, out_rate: out_rate as f64, buf: vec![[0.0; 2]], pos: 1.0 }
    }

    pub fn reset(&mut self) {
        self.buf = vec![[0.0; 2]];
        self.pos = 1.0;
    }

    /// `input` : trames stéréo. `speed` > 1 joue plus vite. Ajoute les échantillons entrelacés de sortie à `out`.
    pub fn process(&mut self, input: &[[f32; 2]], speed: f64, out: &mut Vec<f32>) {
        self.buf.extend_from_slice(input);
        let step = self.in_rate * speed / self.out_rate;
        loop {
            let i = self.pos.floor() as usize;
            if i + 2 >= self.buf.len() {
                break;
            }
            let t = (self.pos - i as f64) as f32;
            for c in 0..2 {
                let (p0, p1, p2, p3) = (self.buf[i - 1][c], self.buf[i][c], self.buf[i + 1][c], self.buf[i + 2][c]);
                out.push(
                    0.5 * ((2.0 * p1)
                        + (-p0 + p2) * t
                        + (2.0 * p0 - 5.0 * p1 + 4.0 * p2 - p3) * t * t
                        + (-p0 + 3.0 * p1 - 3.0 * p2 + p3) * t * t * t),
                );
            }
            self.pos += step;
        }
        let drop = (self.pos.floor() as usize).saturating_sub(1);
        if drop > 0 {
            self.buf.drain(..drop);
            self.pos -= drop as f64;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn identity_ratio_preserves_signal() {
        let mut r = Resampler::new(48_000, 48_000);
        let input: Vec<[f32; 2]> = (0..1000).map(|i| { let v = (i as f32 * 0.05).sin(); [v, v] }).collect();
        let mut out = vec![];
        r.process(&input[..500], 1.0, &mut out);
        r.process(&input[500..], 1.0, &mut out);
        assert!(out.len() >= 2 * 995);
        for k in 10..900 {
            assert!((out[2 * k] - input[k][0]).abs() < 1e-4, "k={k}");
        }
    }

    #[test]
    fn rate_conversion_length() {
        let mut r = Resampler::new(44_100, 48_000);
        let input = vec![[0.1f32, 0.1]; 44_100];
        let mut out = vec![];
        r.process(&input, 1.0, &mut out);
        let frames = out.len() / 2;
        assert!((frames as i64 - 48_000).abs() < 8, "frames={frames}");
    }

    #[test]
    fn speed_changes_length() {
        let mut r = Resampler::new(48_000, 48_000);
        let input = vec![[0.1f32, 0.1]; 48_000];
        let mut out = vec![];
        r.process(&input, 1.03, &mut out);
        let frames = out.len() / 2;
        assert!((frames as f64 - 48_000.0 / 1.03).abs() < 10.0, "frames={frames}");
    }
}
