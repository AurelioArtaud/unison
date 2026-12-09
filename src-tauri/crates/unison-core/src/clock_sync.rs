use std::collections::VecDeque;

#[derive(Debug, Clone, Copy)]
struct Sample {
    offset: i64,
    rtt: i64,
}

pub const MAX_SAMPLES: usize = 16;

#[derive(Debug, Default)]
pub struct ClockSync {
    samples: VecDeque<Sample>,
    offset_ms: i64,
    rtt_ms: Option<i64>,
}

impl ClockSync {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn offset_ms(&self) -> i64 {
        self.offset_ms
    }

    pub fn rtt_ms(&self) -> Option<i64> {
        self.rtt_ms
    }

    pub fn add_sample(&mut self, t0: i64, host_time: i64, t1: i64) {
        let rtt = (t1 - t0).max(0);
        let offset = host_time - (t0 + t1).div_euclid(2);
        self.samples.push_back(Sample { offset, rtt });
        while self.samples.len() > MAX_SAMPLES {
            self.samples.pop_front();
        }
        let best = self.samples.iter().min_by_key(|s| s.rtt).copied().unwrap();
        self.offset_ms = best.offset;
        self.rtt_ms = Some(best.rtt);
    }

    pub fn host_now(&self, local_now: i64) -> i64 {
        local_now + self.offset_ms
    }
}
