//! Independent models for the serial A00-1 front end. Knob positions follow
//! the factory patch. The tapers and transfer functions are our own.
use super::{db, Frame};
use crate::{crunch::Biquad, strike::Peak};
use std::f32::consts::TAU;

#[derive(Default, Clone, Copy)]
struct Low(f32);
impl Low {
    fn tick(&mut self, x: f32, pole: f32) -> f32 {
        self.0 += pole * (x - self.0);
        self.0
    }
    fn high(&mut self, x: f32, pole: f32) -> f32 {
        x - self.tick(x, pole)
    }
}
fn pole(rate: f32, hz: f32) -> f32 {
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

const OS: usize = 4;
struct Clip {
    prev: f32,
    high: Low,
    tone: Low,
    aa: Biquad,
}
pub(super) struct Green([Clip; 2]);
impl Green {
    pub fn new(rate: u32) -> Self {
        Self(std::array::from_fn(|_| Clip {
            prev: 0.,
            high: Low::default(),
            tone: Low::default(),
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
        for x in block {
            for (v, c) in x.iter_mut().zip(&mut self.0) {
                let step = (*v - c.prev) / OS as f32;
                let mut y = 0.;
                for i in 1..=OS {
                    let s = c.prev + step * i as f32;
                    let clipped = 0.23 * (c.high.high(s, high) * gain / 0.23).tanh();
                    y = c.aa.tick(c.tone.tick(s + clipped, tone));
                }
                c.prev = *v;
                *v = y * level;
            }
        }
    }
}

pub(super) struct Head {
    prev: f32,
    bright: Low,
    interstage: Low,
    coupling: Low,
    dc: Low,
    sag: f32,
    eq: [Peak; 4],
    last: Option<[f32; 4]>,
    aa: [Biquad; 2],
}
impl Head {
    pub fn new(rate: u32) -> Self {
        let fs = rate as f32 * OS as f32;
        Self {
            prev: 0.,
            bright: Low::default(),
            interstage: Low::default(),
            coupling: Low::default(),
            dc: Low::default(),
            sag: 0.,
            eq: std::array::from_fn(|_| Peak::new(rate as f32, 800., 1., 0.)),
            last: None,
            aa: [
                Biquad::lowpass(fs, 11000., 0.54),
                Biquad::lowpass(fs, 11000., 1.31),
            ],
        }
    }
    pub fn run(&mut self, block: &mut [Frame], rate: f32, p: &[f32]) {
        let params = [p[3], p[4], p[5], p[1]];
        if self.last != Some(params) {
            for (stage, (hz, q, gain)) in self.eq.iter_mut().zip([
                (118., 0.74, 0.17 * (p[3] - 50.)),
                (678., 0.63, 0.16 * (p[4] - 50.) - 1.5),
                (2150., 0.75, 0.14 * (p[5] - 50.)),
                (4080., 0.9, 0.12 * (p[1] - 50.) + 2.),
            ]) {
                stage.retune(&Peak::new(rate, hz, q, gain));
            }
            self.last = Some(params);
        }
        let fs = rate * OS as f32;
        let bright = pole(fs, 1250.);
        let low = pole(fs, 145.);
        let coupling = pole(fs, 48.);
        let dc = pole(fs, 28.);
        let follow = pole(fs, 4.);
        let drive = 7.5 * db((p[0] - 50.) * 0.36) * (p[0] / 5.).min(1.);
        let master = p[2] * 0.024;
        let boost = 1.1 - 0.009 * p[0];
        for frame in block {
            let input = (frame[0] + frame[1]) * 0.5;
            let step = (input - self.prev) / OS as f32;
            let mut y = 0.;
            for i in 1..=OS {
                let x = self.prev + step * i as f32;
                let bright_x = x + boost * self.bright.high(x, bright);
                let first = (bright_x * drive).tanh();
                // Asymmetric cold stage and AC coupling ahead of the master.
                let cold = (self.interstage.high(first, low) * 3.3 + 0.42).tanh() - 0.42_f32.tanh();
                let pre =
                    (self.coupling.high(cold, coupling) * 1.85 - 0.12).tanh() + 0.12_f32.tanh();
                self.sag += follow * (pre.abs() - self.sag);
                let power = (pre * master / (1. + 0.25 * self.sag)).tanh();
                let filtered = self.aa[0].tick(self.dc.high(power, dc));
                y = self.aa[1].tick(filtered);
            }
            self.prev = input;
            for band in &mut self.eq {
                y = band.tick(y);
            }
            *frame = [y * 0.21; 2];
        }
    }
}

// Build an original short FIR at the host rate. Model a closed 4x12's
// low resonance, cone breakup and short path differences at a center mic.
// This is a synthesized response, not a recording of a particular cabinet.
pub(super) fn v30(rate: u32) -> Vec<f32> {
    let fs = rate as f32;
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
    ir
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
