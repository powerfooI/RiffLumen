//! Uniform partitioned convolution. All FFT plans and buffers are created before playback.
use rustfft::{num_complex::Complex32 as C, Fft, FftPlanner};
use std::sync::Arc;

use crate::{wav, Result};
use std::path::Path;

/// Resample *coefficients*, preserving the summed gain of each tap.
/// Windowed sinc interpolation is confined to the control thread.
fn convert(ir: Vec<f32>, source: u32, target: u32) -> Vec<f32> {
    if source == target {
        return ir;
    }
    let ratio = target as f64 / source as f64;
    let mut result = vec![0.; (ir.len() as f64 * ratio).ceil() as usize];
    let width = ratio.max(1.);
    let radius = 16. * width;
    let mut weights = vec![0.; 2 * radius.ceil() as usize + 1];
    for (i, s) in ir.into_iter().enumerate() {
        if s == 0. {
            continue;
        }
        let center = i as f64 * ratio;
        let start = (center - radius).ceil().max(0.) as usize;
        let end = (1 + (center + radius) as usize).min(result.len());
        let mut sum = 0.;
        for (k, w) in weights[..end - start].iter_mut().enumerate() {
            let t = (start as f64 + k as f64 - center) * std::f64::consts::PI / width;
            *w = if t.abs() < 1e-9 {
                1.
            } else {
                t.sin() / t * (0.5 + 0.5 * (t / 16.).cos())
            };
            sum += *w;
        }
        if sum.abs() > 1e-8 {
            for (dst, w) in result[start..end].iter_mut().zip(weights.iter()) {
                *dst += s * (*w / sum) as f32;
            }
        }
    }
    result
}

pub(crate) fn impulse(path: &Path, rate: u32) -> Result<Vec<Vec<f32>>> {
    let mut wav = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = wav.spec();
    if !matches!(spec.channels, 1 | 2)
        || !(32_000..=192_000).contains(&spec.sample_rate)
        || !(32_000..=192_000).contains(&rate)
        || wav.duration() == 0
        || wav.duration() > spec.sample_rate * 2
    {
        return Err(format!(
            "{}: expected a mono/stereo 32–192 kHz IR, maximum 2 seconds",
            path.display()
        )
        .into());
    }
    let channels = spec.channels as usize;
    let mut data: Vec<Vec<f32>> = (0..channels)
        .map(|_| Vec::with_capacity(wav.duration() as usize))
        .collect();
    for (i, s) in wav::samples(&mut wav).enumerate() {
        let s = s?;
        if !s.is_finite() {
            return Err("Non-finite IR".into());
        }
        data[i % channels].push(s);
    }
    Ok(data
        .into_iter()
        .map(|ch| convert(ch, spec.sample_rate, rate))
        .collect())
}

/// Conservative starting level for newly loaded cabinets. Compute the
/// strongest frequency response across both channels. Never boost quiet IRs.
pub(crate) fn trim(path: &Path, rate: u32) -> Result<i16> {
    let ir = impulse(path, rate)?;
    let n = (ir[0].len() * 2).next_power_of_two();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let mut bins = vec![C::ZERO; n];
    let mut max_power = 1_f32;
    for channel in ir {
        bins.fill(C::ZERO);
        for (bin, v) in bins.iter_mut().zip(channel) {
            bin.re = v;
        }
        fft.process(&mut bins);
        for x in &bins {
            max_power = max_power.max(x.norm_sqr());
        }
    }
    Ok((-10. * max_power.log10()).floor().max(-48.) as i16)
}

pub(crate) struct Cabinet {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    filters: Vec<Vec<C>>,
    history: Vec<Vec<C>>,
    cursor: usize,
    filled: usize,
    scratch: Vec<C>,
    sum: Vec<C>,
    overlap: Vec<f32>,
}

impl Cabinet {
    pub fn new(ir: &[f32], block: usize) -> Self {
        let n = 2 * block;
        let mut planner = FftPlanner::new();
        let forward = planner.plan_fft_forward(n);
        let inverse = planner.plan_fft_inverse(n);
        let mut scratch = vec![
            C::ZERO;
            forward
                .get_inplace_scratch_len()
                .max(inverse.get_inplace_scratch_len())
        ];
        let filters: Vec<_> = ir
            .chunks(block)
            .map(|part| {
                let mut filter = vec![C::ZERO; n];
                for (bin, sample) in filter.iter_mut().zip(part) {
                    // RustFFT's inverse is unscaled. Fold the normalization into the IR once.
                    bin.re = sample / n as f32;
                }
                forward.process_with_scratch(&mut filter, &mut scratch);
                filter
            })
            .collect();
        Self {
            forward,
            inverse,
            history: vec![vec![C::ZERO; n]; filters.len()],
            filters,
            cursor: 0,
            filled: 0,
            scratch,
            sum: vec![C::ZERO; n],
            overlap: vec![0.; block],
        }
    }

    pub fn reset(&mut self) {
        self.filled = 0;
        self.overlap.fill(0.);
    }

    pub fn process(&mut self, block: &mut [f32]) {
        let now = &mut self.history[self.cursor];
        now.fill(C::ZERO);
        for (bin, &sample) in now.iter_mut().zip(block.iter()) {
            bin.re = sample;
        }
        self.forward.process_with_scratch(now, &mut self.scratch);

        self.sum.fill(C::ZERO);
        let count = self.history.len();
        self.filled = (self.filled + 1).min(count);
        for (delay, filter) in self.filters[..self.filled].iter().enumerate() {
            let past = &self.history[(self.cursor + count - delay) % count];
            for ((out, x), h) in self.sum.iter_mut().zip(past).zip(filter) {
                *out += x * h;
            }
        }
        self.cursor = (self.cursor + 1) % count;
        self.inverse
            .process_with_scratch(&mut self.sum, &mut self.scratch);
        let (head, tail) = self.sum.split_at(block.len());
        for i in 0..block.len() {
            block[i] = head[i].re + self.overlap[i];
            self.overlap[i] = tail[i].re;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn matches_direct_convolution_across_partitions_and_wraparound() {
        let ir: Vec<f32> = (0..37).map(|i| (i as f32).cos() * 0.1).collect();
        let mut x: Vec<f32> = (0..85).map(|i| (i as f32).sin()).collect();
        x.resize(128, 0.);
        for size in [8, 16, 64] {
            let mut actual = x.clone();
            let mut cab = Cabinet::new(&ir, size);
            for block in actual.chunks_mut(size) {
                cab.process(block);
            }
            for (n, y) in actual.iter().enumerate() {
                let expected: f32 = ir
                    .iter()
                    .take(n + 1)
                    .enumerate()
                    .map(|(k, h)| h * x[n - k])
                    .sum();
                assert!((y - expected).abs() < 1e-5, "sample {n}, block {size}");
            }
        }
    }
}
