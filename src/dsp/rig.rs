//! Independent models for the serial A00-1 front end. Knob positions follow
//! the factory patch. The tapers and transfer functions are our own.
use super::{
    db,
    oversampling::{self, FACTOR as OS},
    DrivePair, Frame,
};
use crate::{cabinet, crunch::Biquad, strike::Peak};
use std::f32::consts::TAU;

#[derive(Default, Clone, Copy)]
pub(super) struct Low(f32);
impl Low {
    pub(super) fn tick(&mut self, x: f32, pole: f32) -> f32 {
        self.0 += pole * (x - self.0);
        self.0
    }
    pub(super) fn high(&mut self, x: f32, pole: f32) -> f32 {
        x - self.tick(x, pole)
    }
}
pub(super) fn pole(rate: f32, hz: f32) -> f32 {
    1. - (-TAU * hz / rate).exp()
}

#[derive(Default)]
pub(super) struct Gate {
    env: f32,
    gain: f32,
}
impl Gate {
    pub fn run(&mut self, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let threshold = db(-84. + p[0] * 0.62);
        let attack = 1. - (-1. / (rate * (0.00005 + 0.003 * p[1] * 0.01))).exp();
        let release = 1. - (-1. / (rate * (0.012 + 0.002 * p[2]))).exp();
        let hold = (-1. / (rate * 0.025)).exp();
        for x in block {
            self.env = x[0].abs().max(x[1].abs()).max(self.env * hold);
            let s = (self.env / threshold - 0.5).clamp(0., 1.);
            let target = s * s * (3. - 2. * s);
            self.gain += (target - self.gain) * if target > self.gain { attack } else { release };
            for v in x {
                *v *= self.gain;
            }
        }
    }
}

// A fast detector on the unprocessed input controls only the drive into
// the first nonlinear stage. A soft note backs off the drive. A hard pick
// approaches the stock gain without exceeding it. No output expansion.
#[derive(Clone)]
pub(super) struct Pick {
    level: f32,
    attack: f32,
    release: f32,
}
impl Pick {
    pub(super) fn new(rate: u32) -> Self {
        let rate = rate as f32;
        Self {
            level: 0.,
            attack: 1. - (-1. / (0.0015 * rate)).exp(),
            release: 1. - (-1. / (0.150 * rate)).exp(),
        }
    }

    #[inline]
    pub(super) fn drive(&mut self, x: f32) -> f32 {
        let x = x.abs().min(1.);
        let k = if x > self.level {
            self.attack
        } else {
            self.release
        };
        self.level += k * (x - self.level);
        if self.level < 1e-15 {
            self.level = 0.;
        }
        let power = self.level * self.level;
        0.42 + 0.58 * power / (power + 0.14 * 0.14)
    }
}

#[derive(Clone)]
struct Clip {
    pick: Option<Pick>,
    up: Biquad,
    prev: f32,
    high: Low,
    tone: Low,
    aa: Biquad,
    down: Biquad,
}
pub(super) struct Green(DrivePair<Clip>);
impl Green {
    pub fn new(rate: u32, dynamic: bool) -> Self {
        Self(DrivePair::new(Clip {
            pick: dynamic.then(|| Pick::new(rate)),
            up: oversampling::guard(rate),
            prev: 0.,
            high: Low::default(),
            tone: Low::default(),
            down: oversampling::guard(rate),
            aa: Biquad::lowpass(rate as f32 * OS as f32, 6400., 0.72),
        }))
    }
    pub fn run(&mut self, block: &mut [Frame], rate: f32, p: [f32; 3]) {
        let fs = rate * OS as f32;
        // The non-inverting path survives clipping. Only the AC feedback
        // path gets the full drive, including the fixed gain at minimum.
        let high = pole(fs, 720.);
        let tone = pole(fs, 1100. * 3.5_f32.powf(p[1] * 0.01));
        let gain = 4.6 + 42. * (p[0] * 0.01).powi(2);
        let level = 0.009 * p[2];
        self.0.process(block, |c, v| {
            // Keep the clean path intact as the feedback clipper cleans up.
            let gain = gain * c.pick.as_mut().map_or(1., |pick| pick.drive(v));
            let step = (v - c.prev) / OS as f32;
            // The high-pass state advances in order and does not depend on the tone filter.
            let samples: [f32; OS] = std::array::from_fn(|i| {
                let s = c.up.tick(c.prev + step * (i + 1) as f32);
                let clipped = 0.23 * (c.high.high(s, high) * gain / 0.23).tanh();
                s + clipped
            });
            let mut y = 0.;
            for sample in samples {
                y = c.down.tick(c.aa.tick(c.tone.tick(sample, tone)));
            }
            c.prev = v;
            y * level
        });
    }
}

pub(super) struct Head {
    pick: Option<Pick>,
    idle: [f32; 2],
    up: Biquad,
    prev: f32,
    bright: Low,
    interstage: Low,
    coupling: Low,
    dc: Low,
    plate: [Low; 3],
    sag: f32,
    eq: [Peak; 4],
    last: Option<[f32; 4]>,
    aa: [Biquad; 2],
    down: Biquad,
}
impl Head {
    const COLD_BIAS: f32 = 0.42;
    const PRE_BIAS: f32 = -0.12;

    pub fn new(rate: u32, dynamic: bool) -> Self {
        let fs = rate as f32 * OS as f32;
        Self {
            pick: dynamic.then(|| Pick::new(rate)),
            idle: [Self::COLD_BIAS, Self::PRE_BIAS].map(oversampling::idle),
            up: oversampling::guard(rate),
            prev: 0.,
            bright: Low::default(),
            interstage: Low::default(),
            coupling: Low::default(),
            dc: Low::default(),
            plate: [Low::default(); 3],
            sag: 0.,
            eq: std::array::from_fn(|_| Peak::new(rate as f32, 800., 1., 0.)),
            last: None,
            down: oversampling::guard(rate),
            aa: [
                Biquad::lowpass(fs, 11000., 0.54),
                Biquad::lowpass(fs, 11000., 1.31),
            ],
        }
    }
    pub fn run(&mut self, block: &mut [Frame], rate: f32, p: &[f32]) {
        // Selectable voicings share the oversampled valve stages. Voice 0
        // is the original 2204 transfer used by the six-control head.
        let (input_gain, cutoff, stage, bright_gain, mid_hz, scoop, output) =
            match p.get(6).copied().unwrap_or_default() as u8 {
                1 => (0.58, 74., 1.40, 0.42, 480., -4., 0.68),
                2 => (0.52, 93., 1.85, 0.86, 880., 1., 0.44),
                3 => (0.55, 86., 2.45, 0.52, 620., 0., 0.29),
                4 => (1.32, 152., 3.75, 0.94, 780., 1.5, 0.21),
                5 => (2.14, 188., 4.68, 0.71, 490., -4.5, 0.22),
                6 => (0.26, 33., 1.65, 0.19, 360., 0., 0.34),
                7 => (0.42, 61., 1.18, 0.27, 810., -2., 0.81),
                _ => (1., 145., 3.3, 1., 678., -1.5, 0.21),
            };
        let params = [p[3], p[4], p[5], p[1]];
        if self.last != Some(params) {
            for (stage, (hz, q, gain)) in self.eq.iter_mut().zip([
                (118., 0.74, 0.17 * (p[3] - 50.)),
                (mid_hz, 0.63, 0.16 * (p[4] - 50.) + scoop),
                (2150., 0.75, 0.14 * (p[5] - 50.)),
                (4080., 0.9, 0.12 * (p[1] - 50.) + 2.),
            ]) {
                stage.retune(&Peak::new(rate, hz, q, gain));
            }
            self.last = Some(params);
        }
        let fs = rate * OS as f32;
        let bright = pole(fs, 1250.);
        let low = pole(fs, cutoff);
        let coupling = pole(fs, if cutoff < 40. { 20. } else { 48. });
        let dc = pole(fs, 28.);
        // Limit the bandwidth between gain stages. A final low-pass alone
        // cannot undo high harmonics mixed back into the guitar band.
        let plate = pole(fs, 24000.);
        let (attack, release) = if self.pick.is_some() {
            (
                1. - (-1. / (0.012 * fs)).exp(),
                1. - (-1. / (0.105 * fs)).exp(),
            )
        } else {
            let follow = pole(fs, 4.);
            (follow, follow)
        };
        let drive = 7.5 * db((p[0] - 50.) * 0.36) * (p[0] / 5.).min(1.) * input_gain;
        let master = p[2] * 0.024;
        let boost = (1.1 - 0.009 * p[0]) * bright_gain;
        oversampling::batches(block, |frames, phases| {
            for (out, frame) in phases.iter_mut().zip(frames.iter()) {
                let input = (frame[0] + frame[1]) * 0.5;
                let drive = drive * self.pick.as_mut().map_or(1., |pick| pick.drive(input));
                let step = (input - self.prev) / OS as f32;
                for (i, v) in out.iter_mut().enumerate() {
                    let x = self.up.tick(self.prev + step * (i + 1) as f32);
                    *v = (x + boost * self.bright.high(x, bright)) * drive;
                }
                self.prev = input;
            }
            let buf = phases.as_flattened_mut();
            oversampling::tanh(buf);
            // Asymmetric cold stage and AC coupling ahead of the master.
            for v in buf.iter_mut() {
                let first = self.plate[0].tick(*v, plate);
                *v = self.interstage.high(first, low) * stage + Self::COLD_BIAS;
            }
            oversampling::tanh(buf);
            for v in buf.iter_mut() {
                let cold = self.plate[1].tick(*v - self.idle[0], plate);
                *v = self.coupling.high(cold, coupling) * 1.85 + Self::PRE_BIAS;
            }
            oversampling::tanh(buf);
            for v in buf.iter_mut() {
                let pre = self.plate[2].tick(*v - self.idle[1], plate);
                let demand = pre.abs() - self.sag;
                self.sag += if demand > 0. { attack } else { release } * demand;
                *v = pre * master / (1. + 0.25 * self.sag);
            }
            oversampling::tanh(buf);
            for (samples, frame) in phases.iter().zip(frames.iter_mut()) {
                let mut y = 0.;
                for &sample in samples {
                    let filtered = self.aa[0].tick(self.dc.high(sample, dc));
                    y = self.down.tick(self.aa[1].tick(filtered));
                }
                for band in &mut self.eq {
                    y = band.tick(y);
                }
                *frame = [y * output; 2];
            }
        });
    }
}

// Build an original short FIR at the host rate. Model a closed 4x12's
// low resonance, cone breakup and short path differences at a center mic.
// This is a synthesized response, not a recording of a particular cabinet.
pub(super) fn v30(rate: u32) -> Vec<f32> {
    let fs = cabinet::MODEL_RATE as f32;
    let mut bass = [Low::default(); 2];
    let cut = pole(fs, 78.);
    let mut bands = [
        (119., 1.35, 8.0),
        (192., 1.05, 1.7),
        (368., 1.8, -3.5),
        (765., 1.2, -3.),
        (1370., 1.8, 0.7),
        (1810., 3.2, -4.1),
        (2460., 1.8, 3.6),
        (2970., 5.5, -3.6),
        (3580., 2.8, 6.6),
        (4130., 6., -3.6),
        (4710., 3.8, 3.8),
        (5950., 3., -3.5),
    ]
    .map(|(f, q, g)| Peak::new(fs, f, q, g));
    let mut lp = [0.55, 0.77, 1.25].map(|q| Biquad::lowpass(fs, 5780., q));
    let n = (fs * 0.032).ceil() as usize;
    let mut ir = vec![0.; n];
    for (ms, g) in [
        (0., 1.),
        (0.29, -0.18),
        (0.68, 0.14),
        (1.13, -0.09),
        (1.9, 0.06),
        (3.5, -0.04),
    ] {
        ir[(ms * fs * 0.001).round() as usize] += g;
    }
    for x in &mut ir {
        for f in &mut bass {
            *x = f.high(*x, cut);
        }
        for f in &mut bands {
            *x = f.tick(*x);
        }
        for f in &mut lp {
            *x = f.tick(*x);
        }
    }
    cabinet::model_impulse(ir, rate)
}

#[derive(Default)]
pub(super) struct CabFilter {
    low: [Low; 2],
    high: [Low; 2],
}
impl CabFilter {
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: [f32; 3]) {
        let lo = pole(rate, p[1]);
        let hi = pole(rate, p[2]);
        for x in data {
            for (c, v) in x.iter_mut().enumerate() {
                if p[1] > 19. {
                    *v = self.low[c].high(*v, lo);
                }
                if p[2] < 20001. {
                    *v = self.high[c].tick(*v, hi);
                }
            }
        }
    }
}

// Generate a short cabinet or instrument-body impulse off the audio thread.
// The resonant frequencies, damping and reflection paths are original models.
pub(super) fn speaker(rate: u32, p: &[i16]) -> Vec<f32> {
    if p[3] == crate::preset::STUDIO_4X12 {
        return super::studio::cabinet(rate, p[4] as usize, p[5] as usize);
    }
    placed_speaker(rate, p[3] as usize, p[4] as usize, p[5] as f32 * 0.08)
}

pub(crate) fn placed_speaker(rate: u32, profile: usize, mic_index: usize, edge: f32) -> Vec<f32> {
    let fs = cabinet::MODEL_RATE as f32;
    let acoustic = profile >= 10;
    // Air resonance, cone/body resonance, upper bandwidth and midrange.
    let (fundamental, color, cutoff, mid) = [
        (148., 3180., 5900., 1.),
        (119., 2620., 5400., -2.),
        (108., 2830., 5600., 0.),
        (125., 3460., 6300., 2.),
        (96., 3020., 6000., -3.),
        (113., 2300., 4850., 2.5),
        (104., 2780., 5420., 1.5),
        (93., 3680., 5130., -2.),
        (65., 1850., 6700., 0.),
        (57., 1630., 5800., -1.),
        (101., 205., 11600., -3.),
        (118., 234., 12500., -1.),
        (91., 187., 10400., -4.),
        (132., 248., 12800., 0.),
        (258., 492., 13400., 3.),
        (55., 116., 5100., -1.),
    ][profile];
    let mic = [1., 0.78, 1.14, 0.88][mic_index];
    let pole_bass = pole(fs, fundamental * 0.56);
    let mut bass = [Low::default(); 2];
    let mut lp =
        [0.56, 0.92].map(|q| Biquad::lowpass(fs, (cutoff * mic * (1. - edge)).min(fs * 0.44), q));
    let mut bands = if acoustic {
        [
            (fundamental, 5., 6.),
            (color, 4., 5.),
            (color * 1.53, 3., -4.),
            (color * 2.3, 3.8, 3.),
            (820., 1., mid),
            (1820., 1.5, -2.),
            (3770., 0.8, 2.),
        ]
    } else {
        [
            (fundamental, 1.35, 6.5),
            (325., 1.35, -3.),
            (810., 1.1, mid),
            (color * 0.74, 2.7, -3.),
            (color, 2., 5. - edge * 7.),
            (color * 1.31, 3., -4.),
            (color * 1.63, 3., 3.),
        ]
    }
    .map(|(hz, q, gain)| Peak::new(fs, hz, q, gain));
    let mut ir = vec![0.; (fs * 0.048) as usize];
    ir[0] = 0.85;
    for (ms, level) in [(0.28, -0.13), (0.72, 0.17), (1.56, -0.08), (3.3, 0.06)] {
        let delay = ms * (if acoustic { 1.65 } else { 1. } + edge);
        ir[(delay * 0.001 * fs) as usize] = level;
    }
    for value in &mut ir {
        for f in &mut bass {
            *value = f.high(*value, pole_bass);
        }
        for f in &mut bands {
            *value = f.tick(*value);
        }
        for f in &mut lp {
            *value = f.tick(*value);
        }
    }
    cabinet::model_impulse(ir, rate)
}

#[derive(Default)]
pub(super) struct Envelope {
    env: f32,
    phase: f32,
    state: [Frame; 2],
}
impl Envelope {
    pub fn run(&mut self, data: &mut [Frame], rate: f32, p: &[f32], swell: bool) {
        let release = (-1. / (0.024 * rate)).exp();
        if swell {
            let threshold = db(p[2]);
            let step = 1000. / (rate * p[0]);
            for x in data {
                self.env = (self.env * release).max(x[0].abs()).max(x[1].abs());
                if self.env >= threshold {
                    self.phase = (self.phase + step).min(1.);
                } else {
                    self.phase = (self.phase - 100. / rate).max(0.);
                }
                let gain = self.phase * (1. + (self.phase - 1.) * p[1] * 0.01);
                *x = x.map(|s| s * gain);
            }
            return;
        }
        // Topology-preserving state-variable bandpass, stereo-linked envelope.
        let damping = 1.2 - p[2] * 0.01;
        for x in data {
            self.env = (self.env * release).max(x[0].abs()).max(x[1].abs());
            let sweep = if p[4] > 0. {
                self.phase = (self.phase + p[4] * 0.001 / rate) % 8.;
                [0.2, 0.7, 0.3, 0.9, 0.5, 1., 0.7, 0.35][self.phase as usize]
            } else {
                (self.env * (1. + 0.24 * p[0])).min(1.)
            };
            let g = (0.5 * TAU * (100. + p[1] * 8. + sweep * 2500.) / rate).tan();
            let a = 1. / (1. + g * (g + damping));
            for (s, [bp, lp]) in x.iter_mut().zip(&mut self.state) {
                let band = (*bp + g * (*s - *lp)) * a;
                *lp += 2. * g * band;
                *bp = 2. * band - *bp;
                *s += p[3] * 0.01 * (band * damping * 1.6 - *s);
            }
        }
    }
}
