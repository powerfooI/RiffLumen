use rifflumen::{practice::loudness, Frame};
use rustfft::{num_complex::Complex32, FftPlanner};
use serde::{Deserialize, Serialize};
use std::f32::consts::TAU;

pub const BANDS: [usize; 10] = [31, 63, 125, 250, 500, 1000, 2000, 4000, 8000, 16000];
#[derive(Serialize, Deserialize, Debug)]
pub struct Metrics {
    pub peak_dbfs: f32,
    pub rms_dbfs: f32,
    pub lufs: Option<f32>,
    pub crest_db: f32,
    pub bands_db: [f32; 10],
    pub rise_ms: Option<u32>,
    pub decay_ms: Option<u32>,
    pub thd_percent: Option<f32>,
    pub envelope_db: Vec<f32>,
}

fn power_db(p: f64) -> f32 {
    (10. * p.max(1e-12).log10()) as f32
}
fn power(x: Frame) -> f64 {
    x.into_iter().map(|v| f64::from(v).powi(2)).sum::<f64>() * 0.5
}

// Analyze the most energetic two seconds. Sum correlations between like
// channels so an out-of-phase stereo recording cannot cancel in a mono sum.
pub fn align(a: &[Frame], b: &[Frame], rate: usize) -> (isize, f32) {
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

pub(crate) fn bands(data: &[Frame], rate: usize) -> [f32; 10] {
    const N: usize = 4096;
    let fft = FftPlanner::new().plan_fft_forward(N);
    let mut bins = vec![Complex32::default(); N];
    let mut scratch = vec![Complex32::default(); fft.get_inplace_scratch_len()];
    let window: Vec<_> = (0..N)
        .map(|i| 0.5 - 0.5 * (TAU * i as f32 / N as f32).cos())
        .collect();
    let mut energies = [0f64; 10];
    let indices: Vec<_> = (0..=N / 2)
        .map(|k| {
            let hz = k as f32 * rate as f32 / N as f32;
            BANDS
                .partition_point(|&f| hz > f as f32 * std::f32::consts::SQRT_2)
                .min(9)
        })
        .collect();
    for pos in (0..data.len() + N / 2).step_by(N / 2) {
        for c in 0..2 {
            for (i, v) in bins.iter_mut().enumerate() {
                let j = (pos + i).wrapping_sub(N / 2);
                *v = Complex32::new(data.get(j).map_or(0., |x| x[c]) * window[i], 0.);
            }
            fft.process_with_scratch(&mut bins, &mut scratch);
            for (v, &k) in bins.iter().zip(&indices).skip(1) {
                energies[k] += v.norm_sqr() as f64;
            }
        }
    }
    let total = energies.iter().sum::<f64>().max(1e-24);
    energies.map(|p| power_db(p / total))
}

// The caller supplies the frequency of a sustained sine. Estimate harmonic
// amplitudes by projecting the center second onto each harmonic, per channel.
pub(crate) fn distortion(data: &[Frame], rate: usize, hz: f32) -> Option<f32> {
    if data.len() < rate {
        return None;
    }
    let start = (data.len() - rate) / 2;
    let energy = |k: usize| {
        let mut sum = [Complex32::default(); 2];
        for (i, x) in data[start..start + rate].iter().enumerate() {
            let phase = std::f64::consts::TAU * i as f64 / rate as f64;
            let (s, c) = (phase * k as f64 * hz as f64).sin_cos();
            let v = Complex32::new(c as f32, s as f32) * (1. - phase.cos()) as f32;
            for ch in 0..2 {
                sum[ch] += v * x[ch]
            }
        }
        sum.iter().map(|v| v.norm_sqr()).sum::<f32>()
    };
    let base = energy(1);
    if base < (rate as f32 * 1e-6).powi(2) {
        return None;
    }
    let harmonics = (2..=10)
        .take_while(|&i| i as f32 * hz < rate as f32 / 2.)
        .map(energy)
        .sum::<f32>();
    Some(100. * (harmonics / base).sqrt())
}

pub fn measure(data: &[Frame], rate: u32, tone: Option<f32>) -> Metrics {
    let peak = data.as_flattened().iter().fold(0f32, |p, x| p.max(x.abs()));
    let peak_dbfs = power_db(f64::from(peak).powi(2));
    let rms_dbfs = power_db(data.iter().copied().map(power).sum::<f64>() / data.len() as f64);
    // A 1 ms RMS envelope, sampled at most 300 times for the graph.
    let env: Vec<_> = data
        .chunks(rate as usize / 1000)
        .map(|chunk| power_db(chunk.iter().copied().map(power).sum::<f64>() / chunk.len() as f64))
        .collect();
    let top = env.iter().copied().fold(-120., f32::max);
    let first = |below: f32| env.iter().position(|&v| v >= top - below);
    let last = |below: f32| env.iter().rposition(|&v| v >= top - below);
    let ms = |n: usize| ((n * (rate as usize / 1000)) as f64 * 1000. / rate as f64).round() as u32;
    let rise_ms = (top > -80.).then(|| ms(first(1.).unwrap() - first(20.).unwrap()));
    let decay_ms = (top > -80. && last(40.).unwrap() + 1 < env.len())
        .then(|| ms(last(40.).unwrap() - last(6.).unwrap()));
    let envelope_db = env
        .chunks(env.len().div_ceil(300))
        .map(|chunk| chunk.iter().copied().fold(-120., f32::max))
        .collect();
    Metrics {
        peak_dbfs,
        rms_dbfs,
        lufs: loudness::integrated(data, rate),
        crest_db: peak_dbfs - rms_dbfs,
        bands_db: bands(data, rate as usize),
        rise_ms,
        decay_ms,
        thd_percent: tone.and_then(|hz| distortion(data, rate as usize, hz)),
        envelope_db,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn alignment_handles_polarity_both_directions_and_opposite_channels() {
        let mut a = vec![[0.; 2]; 48000];
        a[500] = [0.3, -0.3];
        let mut b = vec![[0.; 2]; 48000];
        b[1013] = [-0.12, 0.12];
        for (x, y, lag) in [(&a, &b, 513), (&b, &a, -513)] {
            let (actual, score) = align(x, y, 48000);
            assert_eq!(actual, lag);
            assert!((score + 1.).abs() < 1e-4);
        }
    }

    #[test]
    fn known_sine_and_second_harmonic() {
        let wave: Vec<_> = (0..48000)
            .map(|i| {
                let t = TAU * (i % 48) as f32 / 48.;
                [0.1 * t.sin() + 0.005 * (2. * t).sin(); 2]
            })
            .collect();
        assert_eq!(align(&wave, &wave, 48000).0, 0);
        let m = measure(&wave, 48000, Some(1000.));
        assert!((m.thd_percent.unwrap() - 5.).abs() < 0.01);
        assert!(m.bands_db[5] > -0.1);
        assert!((m.bands_db[6] + 26.).abs() < 0.1);
        assert_eq!(m.decay_ms, None);
    }
}
