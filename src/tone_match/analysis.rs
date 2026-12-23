//! Shared alignment and spectral measurements for Lab and the desktop.
use crate::{dsp::peq::Response, Frame};
use rustfft::{num_complex::Complex32, FftPlanner};
use std::f32::consts::TAU;

pub const BANDS: [usize; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
pub fn power_db(p: f64) -> f32 {
    (10. * p.max(1e-12).log10()) as f32
}
pub fn power(x: Frame) -> f64 {
    x.into_iter().map(|v| f64::from(v).powi(2)).sum::<f64>() * 0.5
}

// Analyze the most energetic two seconds. Sum correlations between like
// channels so an out-of-phase stereo recording cannot cancel in a mono sum.
pub fn align(a: &[Frame], b: &[Frame], rate: usize) -> (isize, f32) {
    if a.is_empty() || b.is_empty() || rate == 0 || rate > 192_000 {
        return (0, 0.);
    }
    let span = (rate / 2).min(a.len().min(b.len()) / 2);
    let len = rate * 2;
    let index = a
        .chunks(len)
        .enumerate()
        .map(|(i, part)| (i, part.iter().copied().map(power).sum::<f64>()))
        .max_by(|x, y| x.1.total_cmp(&y.1))
        .unwrap()
        .0;
    let start = index * len;
    let a = &a[start..a.len().min(start + len)];
    let origin = start.saturating_sub(span);
    if origin >= b.len() {
        return (0, 0.);
    }
    let b = &b[origin..b.len().min(start + a.len() + span)];
    let n = (a.len() + b.len()).next_power_of_two();
    let mut planner = FftPlanner::<f32>::new();
    let fft = planner.plan_fft_forward(n);
    let mut spectrum = vec![Complex32::default(); n];
    let transform = |data: &[Frame], c: usize| {
        let mut values = vec![Complex32::default(); n];
        for (v, x) in values.iter_mut().zip(data) {
            v.re = x[c]
        }
        fft.process(&mut values);
        values
    };
    for c in 0..2 {
        let x = transform(a, c);
        let y = transform(b, c);
        for ((v, x), y) in spectrum.iter_mut().zip(x).zip(y) {
            *v += x.conj() * y;
        }
    }
    planner.plan_fft_inverse(n).process(&mut spectrum);
    let shift = (start - origin) as isize;
    let score = |lag: isize| spectrum[(lag + shift).rem_euclid(n as isize) as usize].re;
    let lag = (-(span as isize)..=span as isize)
        .max_by(|&x, &y| score(x).abs().total_cmp(&score(y).abs()))
        .unwrap();
    // A periodic probe can have many tied peaks. Prefer the nearest one
    // instead of discarding part of a take due to FFT rounding.
    let lag = (-(span as isize)..=span as isize)
        .filter(|&x| score(x).abs() >= score(lag).abs() * 0.99999)
        .min_by_key(|x| x.abs())
        .unwrap_or(lag);
    let norm = |data: &[Frame]| data.iter().copied().map(power).sum::<f64>().sqrt();
    let offset = lag + shift;
    let lo = (offset.max(0) as usize).min(b.len());
    let hi = ((offset + a.len() as isize).max(0) as usize).min(b.len());
    let denom = 2. * n as f64 * norm(a) * norm(&b[lo..hi]);
    if denom <= 1e-10 {
        return (0, 0.);
    }
    (lag, (f64::from(score(lag)) / denom).clamp(-1., 1.) as f32)
}

const N: usize = 4096;

/// Integrated stereo power, before grouping into octave bands.
pub(super) struct Spectrum {
    bins: Vec<f64>,
    rate: usize,
}
impl Spectrum {
    pub(super) fn measure(data: &[Frame], rate: usize) -> Self {
        let fft = FftPlanner::new().plan_fft_forward(N);
        let mut bins = vec![Complex32::default(); N];
        let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
        let window: Vec<_> = (0..N)
            .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
            .collect();
        let mut energy = vec![0f64; N / 2 + 1];
        for pos in (0..data.len() + N / 2).step_by(N / 2) {
            for c in 0..2 {
                for (i, v) in bins.iter_mut().enumerate() {
                    let j = (pos + i).wrapping_sub(N / 2);
                    *v = Complex32::new(data.get(j).map_or(0., |x| x[c]) * window[i], 0.);
                }
                fft.process_with_scratch(&mut bins, &mut scratch);
                for (v, sum) in bins.iter().zip(&mut energy).skip(1) {
                    *sum += v.norm_sqr() as f64;
                }
            }
        }
        Self { bins: energy, rate }
    }

    pub(super) fn bands(&self, eq: Option<&Response>) -> [f32; 10] {
        let mut energies = [0f64; 10];
        for (k, &p) in self.bins.iter().enumerate().skip(1) {
            let hz = k as f32 * self.rate as f32 / N as f32;
            let i = BANDS
                .partition_point(|&f| hz > f as f32 * std::f32::consts::SQRT_2)
                .min(9);
            let scale = eq.map_or(1., |r| 10_f64.powf(f64::from(r.gain_db(hz)) / 10.));
            energies[i] += p * scale;
        }
        let total = energies.iter().sum::<f64>().max(1e-24);
        energies.map(|p| power_db(p / total))
    }
}

pub fn bands(data: &[Frame], rate: usize) -> [f32; 10] {
    Spectrum::measure(data, rate).bands(None)
}

pub fn score(reference: &[f32; 10], actual: &[f32; 10]) -> f32 {
    let mut error = 0.;
    let mut total = 0.;
    for (&a, &b) in reference.iter().zip(actual) {
        // Keep quiet or absent bands from dominating the fit.
        let weight = ((a.max(b) + 60.) / 40.).clamp(0., 1.);
        error += weight * (a.max(-70.) - b.max(-70.)).powi(2);
        total += weight;
    }
    (error / total.max(1.)).sqrt()
}
