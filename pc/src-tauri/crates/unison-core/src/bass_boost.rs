use std::f64::consts::PI;

pub const CUTOFF_HZ: f64 = 100.0;
pub const LEVEL_DB: [f64; 6] = [0.0, 3.0, 5.0, 7.0, 9.0, 11.0];
pub const PREAMP_SHARE: f64 = 0.5;
pub const CEILING: f64 = 0.989;
pub const RELEASE_S: f64 = 0.12;
pub const RAMP_DB_PER_S: f64 = 60.0;
pub const BLOCK: usize = 64;

pub fn gain_for(level: usize) -> f64 {
    LEVEL_DB[level.min(LEVEL_DB.len() - 1)]
}

pub struct BassBoost {
    sample_rate: f64,
    channels: usize,
    level: usize,
    level_db: f64,
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    z1: Vec<f64>,
    z2: Vec<f64>,
    envelope: f64,
    release: f64,
    step_db: f64,
}

impl BassBoost {
    pub fn new(sample_rate: u32, channels: usize) -> Self {
        let sr = sample_rate as f64;
        let mut d = Self {
            sample_rate: sr,
            channels,
            level: 0,
            level_db: 0.0,
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: vec![0.0; channels],
            z2: vec![0.0; channels],
            envelope: 0.0,
            release: (-1.0 / (RELEASE_S * sr)).exp(),
            step_db: RAMP_DB_PER_S * BLOCK as f64 / sr,
        };
        d.design(0.0);
        d
    }

    pub fn set_level(&mut self, level: usize) {
        self.level = level.min(LEVEL_DB.len() - 1);
    }

    pub fn level(&self) -> usize {
        self.level
    }

    pub fn reset(&mut self) {
        self.z1.iter_mut().for_each(|v| *v = 0.0);
        self.z2.iter_mut().for_each(|v| *v = 0.0);
        self.envelope = 0.0;
    }

    /// Traite `buf` (échantillons entrelacés, -1..1) sur place.
    pub fn process(&mut self, buf: &mut [f32]) {
        let ch = self.channels;
        let frames = buf.len() / ch;
        let mut f = 0;
        while f < frames {
            let n = BLOCK.min(frames - f);
            self.ramp();
            if self.level_db == 0.0 {
                for i in f * ch..(f + n) * ch {
                    let c = i % ch;
                    self.filter(c, buf[i] as f64);
                }
                f += n;
                continue;
            }
            let pre = 10f64.powf(-self.level_db * PREAMP_SHARE / 20.0);
            for frame in f..f + n {
                let base = frame * ch;
                let mut peak = 0.0f64;
                for c in 0..ch {
                    let y = self.filter(c, buf[base + c] as f64 * pre);
                    buf[base + c] = y as f32;
                    peak = peak.max(y.abs());
                }
                self.envelope = if peak > self.envelope {
                    peak
                } else {
                    self.envelope * self.release + peak * (1.0 - self.release)
                };
                if self.envelope > CEILING {
                    let g = CEILING / self.envelope;
                    for c in 0..ch {
                        buf[base + c] = (buf[base + c] as f64 * g) as f32;
                    }
                }
            }
            f += n;
        }
    }

    fn ramp(&mut self) {
        let want = gain_for(self.level);
        if want == self.level_db {
            return;
        }
        self.level_db = if (want - self.level_db).abs() <= self.step_db {
            want
        } else {
            self.level_db + self.step_db * (want - self.level_db).signum()
        };
        self.design(self.level_db);
    }

    fn design(&mut self, gain_db: f64) {
        let a = 10f64.powf(gain_db / 40.0);
        let w0 = 2.0 * PI * CUTOFF_HZ / self.sample_rate;
        let cw = w0.cos();
        let alpha = w0.sin() / 2.0 * 2f64.sqrt();
        let sa = 2.0 * a.sqrt() * alpha;
        let a0 = (a + 1.0) + (a - 1.0) * cw + sa;
        self.b0 = a * ((a + 1.0) - (a - 1.0) * cw + sa) / a0;
        self.b1 = 2.0 * a * ((a - 1.0) - (a + 1.0) * cw) / a0;
        self.b2 = a * ((a + 1.0) - (a - 1.0) * cw - sa) / a0;
        self.a1 = -2.0 * ((a - 1.0) + (a + 1.0) * cw) / a0;
        self.a2 = ((a + 1.0) + (a - 1.0) * cw - sa) / a0;
    }

    fn filter(&mut self, c: usize, x: f64) -> f64 {
        let y = self.b0 * x + self.z1[c];
        self.z1[c] = self.b1 * x - self.a1 * y + self.z2[c];
        self.z2[c] = self.b2 * x - self.a2 * y;
        y
    }
}
