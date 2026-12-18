use super::{db, Frame, Kind};
use crate::{crunch::Biquad, strike::Peak};
use std::f32::consts::TAU;

fn decay(rate: f32, ms: f32) -> f32 {
    (-1000. / (ms * rate)).exp()
}

/// Stereo-linked peak detector. Limiter uses zero lookahead and immediate
/// attack; a common gain envelope preserves the stereo image.
pub(crate) struct Dynamics {
    peak: f32,
    gain: f32,
    rate: f32,
    attack: f32,
    close: f32,
}
impl Dynamics {
    pub fn new(rate: u32) -> Self {
        let fs = rate as f32;
        Self {
            peak: 0.,
            gain: 1.,
            rate: fs,
            attack: decay(fs, 4.),
            close: decay(fs, 3.),
        }
    }
    pub fn limit(&mut self, block: &mut [Frame], ceiling: f32, release_ms: f32) {
        let release = decay(self.rate, release_ms);
        for x in block {
            let peak = x[0].abs().max(x[1].abs());
            self.peak = peak.max(self.peak * release);
            if self.peak > ceiling {
                let g = ceiling / self.peak;
                x[0] *= g;
                x[1] *= g;
            }
        }
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], p: [f32; 3]) {
        let threshold = db(p[0]);
        if kind == Kind::Limiter {
            self.limit(block, threshold, p[1]);
            return;
        }
        let gate = kind == Kind::Gate;
        let release = decay(self.rate, if gate { p[1] } else { 100. });
        let floor = if gate { db(-p[2]) } else { 0. };
        let makeup = if gate { 1. } else { db(p[2]) };
        for x in block {
            let peak = x[0].abs().max(x[1].abs());
            self.peak = peak.max(self.peak * release);
            let target = if gate {
                // Soft knee over the 6 dB immediately below threshold.
                let u = (2. * self.peak / threshold - 1.).clamp(0., 1.);
                floor + (1. - floor) * u * u * (3. - 2. * u)
            } else if self.peak > threshold {
                (threshold / self.peak).powf(1. - 1. / p[1])
            } else {
                1.
            };
            let coeff = if gate {
                if target > self.gain {
                    0.
                } else {
                    self.close
                }
            } else {
                self.attack
            };
            self.gain = target + coeff * (self.gain - target);
            x[0] *= self.gain * makeup;
            x[1] *= self.gain * makeup;
        }
    }
}

pub(super) struct Equalizer {
    filters: [[Peak; 3]; 2],
    last: Option<[f32; 3]>,
    low: Frame,
}
impl Equalizer {
    pub fn new(rate: u32) -> Self {
        Self {
            filters: std::array::from_fn(|_| {
                std::array::from_fn(|_| Peak::new(rate as f32, 800., 1., 0.))
            }),
            last: None,
            low: [0.; 2],
        }
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        if kind == Kind::Tilt {
            let coeff = 1. - (-TAU * 900. / rate).exp();
            let tilt = (p[0] - 50.) / 50.;
            for x in block {
                for (v, z) in x.iter_mut().zip(&mut self.low) {
                    *z += coeff * (*v - *z);
                    *v -= tilt.abs() * if tilt < 0. { *v - *z } else { *z };
                }
            }
            return;
        }
        let bands = if kind == Kind::Eq { 3 } else { 1 };
        if self.last != Some(p) {
            for i in 0..bands {
                let (hz, q, gain) = match kind {
                    Kind::Eq => ([120., 800., 3200.][i], 0.78, p[i]),
                    Kind::Wah => (340. * 7_f32.powf(p[0] * 0.01), p[1] * 0.1, 16.),
                    _ => (p[0], p[2] * 0.1, p[1]),
                };
                let filter = Peak::new(rate, hz.min(0.48 * rate), q, gain);
                for channel in &mut self.filters {
                    channel[i].retune(&filter);
                }
            }
            self.last = Some(p);
        }
        for x in block {
            for (sample, bank) in x.iter_mut().zip(&mut self.filters) {
                let mut value = *sample;
                for filter in &mut bank[..bands] {
                    value = filter.tick(value);
                }
                if kind == Kind::Wah {
                    *sample += p[2] * 0.01 * (value * 0.5 - *sample);
                } else {
                    *sample = value;
                }
            }
        }
    }
}

pub(super) struct Drive {
    hp: Frame,
    prev: Frame,
    lp: Frame,
    anti_alias: [Biquad; 2],
}
impl Drive {
    pub fn new(rate: u32) -> Self {
        let lpf = Biquad::lowpass(rate as f32 * 4., 12000., 0.707);
        Self {
            hp: [0.; 2],
            prev: [0.; 2],
            lp: [0.; 2],
            anti_alias: [lpf.clone(), lpf],
        }
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let gain = db(p[0]);
        let trim = db(p[2]);
        let high = 1. - (-TAU * 350. / rate).exp();
        let low = 1. - (-TAU * (700. + p[1] * 85.) / rate).exp();
        for x in block {
            for (ch, v) in x.iter_mut().enumerate() {
                self.hp[ch] += high * (*v - self.hp[ch]);
                let target = gain * (*v - 0.65 * self.hp[ch]);
                let delta = (target - self.prev[ch]) * 0.25;
                let mut out = 0.;
                for k in 1..=4 {
                    let s = self.prev[ch] + delta * k as f32;
                    let clipped = if kind == Kind::Distortion {
                        s.clamp(-0.8, 0.8)
                    } else {
                        s.tanh()
                    };
                    out = self.anti_alias[ch].tick(clipped);
                }
                self.prev[ch] = target;
                self.lp[ch] += low * (out - self.lp[ch]);
                *v = self.lp[ch] * trim;
            }
        }
    }
}
