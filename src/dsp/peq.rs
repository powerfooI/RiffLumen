//! Four selectable EQ sections followed by independent Butterworth cuts.
//! The GPUI plot evaluates the same normalized biquads as the stereo processor.
use super::Frame;
use crate::preset::{Kind, Pedal};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

pub const BANDS: usize = 4;
use serde::{Deserialize, Serialize};
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Bell,
    LowShelf,
    HighShelf,
    Notch,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Slope {
    Six,
    #[default]
    Twelve,
    TwentyFour,
}
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Voicing {
    pub bands: [Shape; BANDS],
    pub cuts: [Slope; 2],
}
impl Voicing {
    pub fn is_default(&self) -> bool {
        *self == Self::default()
    }
}
const SECTIONS: usize = BANDS + 4;
const CUT_OFFSET: usize = BANDS * 3;
const CONTROLS: usize = CUT_OFFSET + 2;

#[derive(Clone, Copy, PartialEq)]
struct Coefficients {
    b: [f64; 3],
    a: [f64; 2],
}

impl Coefficients {
    fn new(b: [f64; 3], a0: f64, a1: f64, a2: f64) -> Self {
        Self {
            b: b.map(|v| v / a0),
            a: [a1 / a0, a2 / a0],
        }
    }

    fn magnitude_db(self, sin: f64, cos: f64) -> f64 {
        // Multiply numerator and denominator by exp(jw) before taking norms.
        let norm = |[x, y, z]: [f64; 3]| ((x + z) * cos + y).powi(2) + ((x - z) * sin).powi(2);
        10. * (norm(self.b) / norm([1., self.a[0], self.a[1]]))
            .max(1e-15)
            .log10()
    }
}

pub struct Response {
    rate: f64,
    stages: [Option<Coefficients>; SECTIONS],
}

impl Response {
    pub fn from_pedal(pedal: &Pedal, rate: u32) -> Option<Self> {
        if pedal.kind != Kind::Peq || pedal.values.len() != CONTROLS || rate == 0 {
            return None;
        }
        let params = std::array::from_fn(|i| f32::from(pedal.values[i]));
        Some(Self::design(rate.into(), &params, pedal.voicing))
    }

    pub fn gain_db(&self, hz: f32) -> f32 {
        let (sin, cos) = (TAU * f64::from(hz) / self.rate).sin_cos();
        self.stages
            .iter()
            .flatten()
            .map(|c| c.magnitude_db(sin, cos))
            .sum::<f64>() as f32
    }

    fn design(rate: f64, p: &[f32; CONTROLS], voicing: Voicing) -> Self {
        let trig = |hz: f32| (TAU * f64::from(hz).min(rate * 0.48) / rate).sin_cos();
        let stages = std::array::from_fn(|i| {
            if i < BANDS {
                let j = 3 * i;
                if p[j + 1] == 0. && voicing.bands[i] != Shape::Notch {
                    return None;
                }
                let (s, c) = trig(p[j]);
                let alpha = s * 5. / f64::from(p[j + 2]);
                let a = 10f64.powf(f64::from(p[j + 1]) / 40.);
                match voicing.bands[i] {
                    Shape::Notch => {
                        return Some(Coefficients::new(
                            [1., -2. * c, 1.],
                            1. + alpha,
                            -2. * c,
                            1. - alpha,
                        ))
                    }
                    Shape::LowShelf | Shape::HighShelf => {
                        let sign = if voicing.bands[i] == Shape::LowShelf {
                            1.
                        } else {
                            -1.
                        };
                        let m = a + 1.;
                        let n = a - 1.;
                        let w = 2. * a.sqrt() * alpha;
                        let num = m - sign * n * c;
                        let den = m + sign * n * c;
                        return Some(Coefficients::new(
                            [a * (num + w), 2. * a * (sign * n - m * c), a * (num - w)],
                            den + w,
                            -2. * (sign * n + m * c),
                            den - w,
                        ));
                    }
                    Shape::Bell => (),
                }
                Some(Coefficients::new(
                    [1. + alpha * a, -2. * c, 1. - alpha * a],
                    1. + alpha / a,
                    -2. * c,
                    1. - alpha / a,
                ))
            } else {
                let cut = (i - BANDS) / 2;
                let low_cut = cut == 0;
                let hz = p[CUT_OFFSET + cut];
                let slope = voicing.cuts[cut];
                if i % 2 == 1 && slope != Slope::TwentyFour {
                    return None;
                }
                if (low_cut && hz <= 19.) || (!low_cut && hz >= 20001.) {
                    return None;
                }
                let (s, c) = trig(hz);
                let sign = if low_cut { -1. } else { 1. };
                let alpha = s * match slope {
                    Slope::Six => {
                        let k = s / (1. + c);
                        let b = if low_cut { 1. } else { k };
                        return Some(Coefficients::new([b, sign * b, 0.], 1. + k, k - 1., 0.));
                    }
                    Slope::Twelve => FRAC_1_SQRT_2,
                    Slope::TwentyFour => {
                        if i % 2 == 0 {
                            0.9238795325
                        } else {
                            0.3826834324
                        }
                    }
                };
                let b = (1. - sign * c) * 0.5;
                Some(Coefficients::new(
                    [b, sign * 2. * b, b],
                    1. + alpha,
                    -2. * c,
                    1. - alpha,
                ))
            }
        });
        Self { rate, stages }
    }
}

#[derive(Clone, Copy, Default)]
struct Section {
    coeff: Option<Coefficients>,
    state: [[f64; 2]; 2],
}

impl Section {
    #[inline]
    fn tick(&mut self, mut frame: Frame) -> Frame {
        if let Some(Coefficients { b, a }) = self.coeff {
            for (v, z) in frame.iter_mut().zip(&mut self.state) {
                let x = f64::from(*v);
                let y = b[0] * x + z[0];
                z[0] = b[1] * x - a[0] * y + z[1];
                z[1] = b[2] * x - a[1] * y;
                *v = y as f32;
            }
        }
        frame
    }
}

#[derive(Default)]
pub(super) struct Processor {
    pub(super) voicing: Voicing,
    last: Option<([f32; CONTROLS], Voicing)>,
    sections: [Section; SECTIONS],
}

impl Processor {
    pub fn reset(&mut self) {
        self.last = None;
        self.sections.fill(Section::default());
    }
    pub fn run(&mut self, block: &mut [Frame], rate: f32, values: &[f32]) {
        let params: &[f32; CONTROLS] = values.first_chunk().unwrap();
        let initial = self.last.is_none();
        let key = (*params, self.voicing);
        let update =
            (self.last != Some(key)).then(|| Response::design(rate.into(), params, self.voicing));
        self.last = Some(key);
        for (i, section) in self.sections.iter_mut().enumerate() {
            if let Some(response) = &update {
                let coeff = response.stages[i];
                if coeff != section.coeff {
                    // Crossfade only the changed section. Large automation jumps
                    // never reuse state from a different set of poles.
                    let mut old = *section;
                    *section = Section {
                        coeff,
                        ..Default::default()
                    };
                    if !initial {
                        let step = 1. / block.len() as f32;
                        for (j, x) in block.iter_mut().enumerate() {
                            let a = old.tick(*x);
                            let b = section.tick(*x);
                            let mix = (j + 1) as f32 * step;
                            *x = std::array::from_fn(|k| a[k] * (1. - mix) + b[k] * mix);
                        }
                        continue;
                    }
                }
            }
            if section.coeff.is_some() {
                for x in &mut *block {
                    *x = section.tick(*x);
                }
            }
        }
    }
}

/// Monitor-only band pass. Apply after the wet recording tap and before backing.
#[derive(Default)]
pub(crate) struct ListenBand {
    pub active: bool,
    section: Section,
    last: Option<(f32, f32)>,
    mix: f32,
}
impl ListenBand {
    pub fn tune(&mut self, hz: f32, q: f32, rate: f32) {
        self.active = true;
        if self.last == Some((hz, q)) {
            return;
        }
        let (s, c) = (TAU * f64::from((hz / rate).min(0.48))).sin_cos();
        let a = s * 5. / f64::from(q);
        self.section.coeff = Some(Coefficients::new([a, 0., -a], 1. + a, -2. * c, 1. - a));
        self.last = Some((hz, q));
    }
    pub fn apply(&mut self, block: &mut [Frame]) {
        if !self.active && self.mix == 0. {
            return;
        }
        let target = if self.active { 1. } else { 0. };
        let step = (target - self.mix) / block.len() as f32;
        for (i, v) in block.iter_mut().enumerate() {
            let wet = self.section.tick(*v);
            let mix = self.mix + (i + 1) as f32 * step;
            for ch in 0..2 {
                v[ch] += mix * (wet[ch] - v[ch]);
            }
        }
        self.mix = target;
        if !self.active {
            *self = Self::default();
        }
    }
}
