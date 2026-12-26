//! Band-limit the excitation, never the recorded response. A 48 kHz path
//! may suppress the top of the Nyquist band even in a clean bypass.
use crate::excite::{stimulus, sweep, RATE};
use rifflumen::Frame;
use std::f64::consts::PI;

const R: usize = 48;
const LEN: usize = 2 * R + 1;
pub(super) const CUTOFF: usize = 19_000;

// Hann-windowed sinc. At Nyquist this is a fractional time shift only.
fn kernel(cutoff: f64, delay: f64) -> [f64; LEN] {
    let mut h = std::array::from_fn(|i| {
        let k = i as f64 - R as f64;
        let x = PI * (k - delay);
        let sinc = if x == 0. {
            cutoff
        } else {
            (cutoff * x).sin() / x
        };
        sinc * (0.5 + 0.5 * (PI * k / R as f64).cos())
    });
    let sum = h.iter().sum::<f64>();
    h.iter_mut().for_each(|v| *v /= sum);
    h
}

pub(super) fn probe(seed: u32, seconds: usize, role: usize, dynamic: bool) -> Vec<Frame> {
    let mut data = stimulus(seed, seconds, role);
    if dynamic {
        sweep(&mut data, role == 2);
        // Bracket the sweep with a half second of aperiodic excitation.
        // A high-energy sine can align a whole cycle away after distortion.
        data.rotate_left(RATE / 2);
    }
    let h = kernel(2. * CUTOFF as f64 / RATE as f64, 0.);
    let mut padded = vec![0.; data.len() + R * 2];
    for (v, x) in padded[R..].iter_mut().zip(&data) {
        *v = x[0];
    }
    for (x, w) in data.iter_mut().zip(padded.windows(LEN)) {
        *x = [dot(w, &h).clamp(-0.025, 0.025); 2];
    }
    data
}

fn dot(w: &[f32], h: &[f64; LEN]) -> f32 {
    w.iter().zip(h).map(|(&x, k)| f64::from(x) * k).sum::<f64>() as f32
}

// Fit a single sub-sample transport delay on the first half of probe 1.
// No EQ or per-take refitting. Probe 2 and all later stages use it as-is.
pub(super) fn estimate(dry: &[Frame], wet: &[Frame]) -> f32 {
    let half = dry.len() / 2;
    let mut cross = [0.; LEN];
    for (x, w) in dry[R..].iter().zip(wet[..half].windows(LEN)) {
        for (sum, y) in cross.iter_mut().zip(w) {
            *sum += f64::from(x[0]) * f64::from(y[0]);
        }
    }
    let mut best = (0., 0.);
    for step in -500..=500 {
        let delay = f64::from(step) / 1000.;
        let score = kernel(1., delay)
            .iter()
            .zip(&cross)
            .map(|(a, b)| a * b)
            .sum::<f64>()
            .abs();
        if score > best.0 {
            best = (score, delay);
        }
    }
    best.1 as f32
}

// Only called after validating the original padded return for clipping,
// missing samples and drift. Use the real margins around the captured take.
pub(super) fn shift(raw: &[f32], delay: f32) -> Vec<f32> {
    let h = kernel(1., delay as f64);
    let mut shifted = raw.to_vec();
    for (v, w) in shifted[R..].iter_mut().zip(raw.windows(LEN)) {
        *v = dot(w, &h);
    }
    shifted
}
