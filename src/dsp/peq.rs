//! Four independent peaking filters followed by Butterworth low and high cuts.
//! The GPUI plot evaluates the same normalized biquads as the stereo processor.
use super::Frame;
use crate::preset::{Kind, Pedal};
use std::f64::consts::{FRAC_1_SQRT_2, TAU};

pub const BANDS: usize = 4;
const SECTIONS: usize = BANDS + 2;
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
        Some(Self::design(rate.into(), &params))
    }

    pub fn gain_db(&self, hz: f32) -> f32 {
        let (sin, cos) = (TAU * f64::from(hz) / self.rate).sin_cos();
        self.stages
            .iter()
            .flatten()
            .map(|c| c.magnitude_db(sin, cos))
            .sum::<f64>() as f32
    }

    fn design(rate: f64, p: &[f32; CONTROLS]) -> Self {
        let trig = |hz: f32| (TAU * f64::from(hz).min(rate * 0.48) / rate).sin_cos();
        let stages = std::array::from_fn(|i| {
            if i < BANDS {
                let j = 3 * i;
                if p[j + 1] == 0. {
                    return None;
                }
                let (s, c) = trig(p[j]);
                let alpha = s * 5. / f64::from(p[j + 2]);
                let a = 10f64.powf(f64::from(p[j + 1]) / 40.);
                Some(Coefficients::new(
                    [1. + alpha * a, -2. * c, 1. - alpha * a],
                    1. + alpha / a,
                    -2. * c,
                    1. - alpha / a,
                ))
            } else {
                let low_cut = i == BANDS;
                let hz = p[CUT_OFFSET + (i - BANDS)];
                if (low_cut && hz <= 19.) || (!low_cut && hz >= 20001.) {
                    return None;
                }
                let (s, c) = trig(hz);
                let alpha = s * FRAC_1_SQRT_2;
                let sign = if low_cut { -1. } else { 1. };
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
    last: Option<[f32; CONTROLS]>,
    sections: [Section; SECTIONS],
}

impl Processor {
    pub fn run(&mut self, block: &mut [Frame], rate: f32, values: &[f32]) {
        let params: &[f32; CONTROLS] = values.first_chunk().unwrap();
        let initial = self.last.is_none();
        let update =
            (self.last.as_ref() != Some(params)).then(|| Response::design(rate.into(), params));
        self.last = Some(*params);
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
