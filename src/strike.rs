//! British-style 4x oversampled asymmetric preamp and closed cabinet.
use crate::{
    crunch::Biquad,
    dsp::oversampling::{self, FACTOR as OS},
};
use std::f32::consts::TAU;

#[derive(Clone)]
struct Pole {
    coeff: f32,
    z: f32,
}
impl Pole {
    pub(crate) fn new(fs: f32, hz: f32) -> Self {
        Self {
            coeff: 1. - (-TAU * hz / fs).exp(),
            z: 0.,
        }
    }
    fn low(&mut self, x: f32) -> f32 {
        self.z += self.coeff * (x - self.z);
        self.z
    }
    fn high(&mut self, x: f32) -> f32 {
        x - self.low(x)
    }
}

// Peaking EQ used for the cabinet's bass resonance and the midrange contour.
#[derive(Clone)]
pub(crate) struct Peak {
    b0: f32,
    b1: f32,
    b2: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}
impl Peak {
    pub(crate) fn new(fs: f32, hz: f32, q: f32, db: f32) -> Self {
        let (sin, cos) = (TAU * hz / fs).sin_cos();
        let a = 10_f32.powf(db / 40.);
        let alpha = sin / (2. * q);
        let den = 1. + alpha / a;
        Self {
            b0: (1. + alpha * a) / den,
            b1: -2. * cos / den,
            b2: (1. - alpha * a) / den,
            a2: (1. - alpha / a) / den,
            z1: 0.,
            z2: 0.,
        }
    }

    pub(crate) fn retune(&mut self, filter: &Self) {
        *self = Self {
            z1: self.z1,
            z2: self.z2,
            ..filter.clone()
        };
    }

    pub(crate) fn tick(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * (x - y) + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        y
    }
}

#[derive(Clone)]
pub(crate) struct Amp {
    idle: [f32; 2],
    // Band-limit each stage before driving the next nonlinearity.
    plate: [Pole; 2],
    env: f32,
    release: f32,
    previous: f32,
    input: Pole,
    focus: Pole,
    bright: Pole,
    coupling: Pole,
    bias: Pole,
    speaker: Biquad,
    rolloff: Biquad,
    bass: Peak,
    mids: Peak,
    bite: Peak,
}

impl Amp {
    const PRE_BIAS: f32 = 0.14;
    const POWER_BIAS: f32 = -0.08;

    pub(crate) fn new(rate: u32) -> Self {
        let fs = rate as f32;
        let high = fs * OS as f32;
        Self {
            idle: [Self::PRE_BIAS, Self::POWER_BIAS].map(oversampling::idle),
            plate: std::array::from_fn(|_| Pole::new(high, 30000.)),
            env: 0.,
            release: (-1. / (fs * 0.055)).exp(),
            previous: 0.,
            input: Pole::new(fs, 70.),
            focus: Pole::new(fs, 650.),
            bright: Pole::new(high, 1350.),
            coupling: Pole::new(high, 83.),
            bias: Pole::new(high, 42.),
            speaker: Biquad::lowpass(high, 4800., 0.85),
            rolloff: Biquad::lowpass(high, 5650., 0.85),
            bass: Peak::new(fs, 137., 0.98, 8.0),
            mids: Peak::new(fs, 540., 0.85, -6.0),
            bite: Peak::new(fs, 3180., 0.95, 5.9),
        }
    }

    pub(crate) fn process(&mut self, block: &mut [f32]) {
        oversampling::batches(block, |frames, phases| {
            for (out, &x) in phases.iter_mut().zip(frames.iter()) {
                // Soft downward expansion before the gain stages.
                let hp = self.input.high(x);
                self.env = hp.abs().max(self.env * self.release);
                let gate = self.env / (self.env + 0.00045);
                let input = (hp - 0.5 * self.focus.low(hp)) * gate * gate;
                let step = (input - self.previous) / OS as f32;
                for (i, v) in out.iter_mut().enumerate() {
                    *v = (self.previous + step * (i + 1) as f32) * 11.7;
                }
                self.previous = input;
            }
            let buf = phases.as_flattened_mut();
            oversampling::tanh(buf);
            for v in buf.iter_mut() {
                *v = self.plate[0].low(*v) * 3.8 + Self::PRE_BIAS;
            }
            oversampling::tanh(buf);
            for v in buf.iter_mut() {
                let ac = self.coupling.high(self.plate[1].low(*v - self.idle[0]));
                *v = ac * 1.9 + self.bright.high(ac) * 0.77 + Self::POWER_BIAS;
            }
            oversampling::tanh(buf);
            for (samples, x) in phases.iter().zip(frames) {
                let mut y = 0.;
                for &sample in samples {
                    y = self
                        .rolloff
                        .tick(self.speaker.tick(self.bias.high(sample - self.idle[1])));
                }
                *x = self.bite.tick(self.mids.tick(self.bass.tick(y))) * 0.185;
            }
        });
    }
}
