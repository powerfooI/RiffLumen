use super::{db, oversampling::FACTOR as OS, DrivePair, Frame, Kind};
use crate::{crunch::Biquad, strike::Peak};
use std::f32::consts::TAU;

fn decay(rate: f32, ms: f32) -> f32 {
    (-1000. / (ms * rate)).exp()
}

fn limit_frame(x: &mut Frame, peak: f32, ceiling: f32) -> f32 {
    if peak <= ceiling {
        return 1.;
    }
    let gain = ceiling / peak;
    x[0] *= gain;
    x[1] *= gain;
    gain
}

/// Final, stereo-linked protection shared by monitoring and file preview.
/// Keep this detector separate from the user-configurable Limiter pedal.
pub(crate) struct OutputLimiter {
    peak: f32,
    sustained: f32,
    release: f32,
    attack: f32,
    recovery: f32,
}

impl OutputLimiter {
    pub fn new(rate: u32) -> Self {
        let fs = rate as f32;
        Self {
            peak: 0.,
            sustained: 0.,
            release: decay(fs, 90.),
            attack: 1. - decay(fs, 4.),
            recovery: decay(fs, 1200.),
        }
    }

    pub fn protect(&mut self, block: &mut [Frame], master: f32) -> f32 {
        const CEILING: f32 = 0.891_250_9; // -1 dBFS
        let max_hold = CEILING * master;
        let mut minimum = 1_f32;
        for x in block {
            let level = x[0].abs().max(x[1].abs());
            // Repeated peaks >6 dB over the ceiling would let the fast
            // release bring quiet echoes back up between notes. Follow
            // their body slowly enough to ignore an isolated pick transient.
            self.sustained *= self.recovery;
            if level > 2. * CEILING {
                self.sustained += self.attack * (level - self.sustained).max(0.);
            }
            // Only the extra master boost can be held. Turning it down
            // hands recovery back to the fast envelope without a gain jump.
            self.sustained = self.sustained.min(max_hold);
            self.peak = level.max(self.peak * self.release).max(self.sustained);
            minimum = minimum.min(limit_frame(x, self.peak, CEILING));
        }
        // A long silent stretch must not leave a subnormal detector state.
        if self.sustained < 1e-15 {
            self.sustained = 0.;
        }
        if self.peak < CEILING {
            self.peak = 0.;
        }
        minimum
    }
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
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], p: [f32; 3]) {
        let threshold = db(p[0]);
        if kind == Kind::Limiter {
            let release = decay(self.rate, p[1]);
            for x in block {
                let peak = x[0].abs().max(x[1].abs());
                self.peak = peak.max(self.peak * release);
                limit_frame(x, self.peak, threshold);
            }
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

// First-order antiderivative antialiasing (ADAA). Integrate the piecewise
// linear clip curve between oversamples. Evaluating the area geometrically
// avoids subtracting nearly equal antiderivatives for small input steps.
fn hard_clip(a: f32, b: f32) -> f32 {
    const L: f32 = 0.8;
    if a.abs() <= L && b.abs() <= L {
        return (a + b) * 0.5;
    }
    let (lo, hi) = if a < b { (a, b) } else { (b, a) };
    if lo >= L {
        return L;
    }
    if hi <= -L {
        return -L;
    }
    let span = hi - lo;
    // Crossing both knees cancels the area in the linear section.
    if lo < -L && hi > L {
        return L * ((hi + lo) / span);
    }
    // One knee: subtract the area of the unclipped triangle from the rail.
    if hi > L {
        let d = L - lo;
        L - 0.5 * d * (d / span)
    } else {
        let d = hi + L;
        -L + 0.5 * d * (d / span)
    }
}

#[derive(Clone)]
struct DriveChannel {
    hp: f32,
    prev: f32,
    lp: f32,
    anti_alias: Biquad,
    stopband: [Biquad; 2],
    up: Biquad,
    last_filtered: f32,
}
pub(super) struct Drive(DrivePair<DriveChannel>);
impl Drive {
    pub fn new(rate: u32) -> Self {
        let rate = rate as f32;
        let fs = rate * OS as f32;
        Self(DrivePair::new(DriveChannel {
            hp: 0.,
            prev: 0.,
            lp: 0.,
            last_filtered: 0.,
            // Attenuate interpolation images before hard clipping. The
            // fourth-order Butterworth after the existing 12 kHz section
            // rejects harmonics above the host Nyquist before decimation.
            up: Biquad::lowpass(fs, rate * 0.32, std::f32::consts::FRAC_1_SQRT_2),
            stopband: [0.541196, 1.306563]
                .map(|q| Biquad::lowpass(fs, (rate * 0.43).min(26000.), q)),
            anti_alias: Biquad::lowpass(fs, 12000., 0.707),
        }))
    }
    pub fn run(&mut self, kind: Kind, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let gain = db(p[0]);
        let trim = db(p[2]);
        let high = 1. - (-TAU * 350. / rate).exp();
        let low = 1. - (-TAU * (700. + p[1] * 85.) / rate).exp();
        self.0.process(block, |state, v| {
            state.hp += high * (v - state.hp);
            let target = gain * (v - 0.65 * state.hp);
            let delta = (target - state.prev) / OS as f32;
            let samples: [f32; OS] = std::array::from_fn(|i| state.prev + delta * (i + 1) as f32);
            let mut out = 0.;
            if kind == Kind::Distortion {
                for v in samples {
                    let up = state.up.tick(v);
                    let clipped = hard_clip(state.last_filtered, up);
                    state.last_filtered = up;
                    let filtered = state.anti_alias.tick(clipped);
                    let mid = state.stopband[0].tick(filtered);
                    out = state.stopband[1].tick(mid);
                }
            } else {
                for x in samples.map(f32::tanh) {
                    out = state.anti_alias.tick(x);
                }
            }
            state.prev = target;
            state.lp += low * (out - state.lp);
            state.lp * trim
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn integrated_hard_clip_handles_both_knees_and_constant_inputs() {
        let knee = 0.8_f32;
        let points = [
            0.,
            0.34,
            knee.next_down(),
            knee,
            knee.next_up(),
            1.,
            12.,
            1000.,
        ];
        let primitive = |x: f32| {
            let y = f64::from(x.abs());
            let c = y.min(f64::from(knee));
            c * (y - 0.5 * c)
        };
        for &a in &points {
            assert_eq!(hard_clip(a, a), a.min(knee));
            for b in points.into_iter().flat_map(|x| [x, -x]) {
                let y = hard_clip(a, b);
                assert_eq!(y, hard_clip(b, a));
                assert_eq!(y, -hard_clip(-a, -b));
                assert!(y.abs() <= knee);
                if a != b {
                    let expected = (primitive(a) - primitive(b)) / (f64::from(a) - f64::from(b));
                    assert!((f64::from(y) - expected).abs() < 2e-7, "{a} to {b}");
                }
            }
        }
    }

    #[test]
    fn output_hold_is_linked_and_only_follows_sustained_master_overload() {
        for (gain, hot_frames, held) in [(1., 4800, false), (32., 1, false), (32., 4800, true)] {
            let mut limiter = OutputLimiter::new(48000);
            let mut hot = vec![[-0.75, 6.]; hot_frames];
            let reduced = limiter.protect(&mut hot, gain);
            assert!((reduced * 6. - db(-1.)).abs() < 1e-6);
            assert!(hot.iter().all(|[l, r]| *l == -0.125 * r));

            let mut tail = vec![[0.1, -0.2]; 14400];
            limiter.protect(&mut tail, gain);
            let [l, r] = tail[14399];
            assert_eq!(l, -0.5 * r);
            if held {
                assert!(l < 0.025);
            } else {
                assert_eq!(l, 0.1);
            }

            // Dropping the master back to unity releases the slow hold.
            let mut normal = vec![[0.2; 2]; 14400];
            limiter.protect(&mut normal, 1.);
            assert_eq!(normal[14399], [0.2; 2]);
        }
    }

    #[test]
    fn pedal_limiter_still_uses_its_own_ceiling_and_release() {
        let mut pedal = Dynamics::new(48000);
        let mut frames = vec![[0.1; 2]; 9600];
        frames[..4800].fill([6.; 2]);
        pedal.run(Kind::Limiter, &mut frames, [-6., 20., 0.]);
        assert!((frames[4799][0] - db(-6.)).abs() < 1e-6);
        assert_eq!(frames[9599], [0.1; 2]);
    }
}
