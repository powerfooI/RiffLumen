//! Non-uniform partitioned convolution. All FFT plans and buffers are created before playback.
use rustfft::{num_complex::Complex32 as C, Fft, FftPlanner};
use std::sync::Arc;

use crate::{wav, Frame, Result};
use std::path::Path;

// Design synthetic cabinets once at the voicing rate. Re-rounding each
// reflection and redesigning the EQ at the host rate moves comb notches.
pub(crate) const MODEL_RATE: u32 = 48_000;

pub(crate) fn model_impulse(ir: Vec<f32>, rate: u32) -> Vec<f32> {
    resample(ir, MODEL_RATE, rate, Boundary::ZeroPad)
}

enum Boundary {
    PreserveTaps,
    ZeroPad,
}

/// Resample imported coefficients, preserving the summed gain of each tap.
/// Windowed sinc interpolation is confined to the control thread.
fn convert(ir: Vec<f32>, source: u32, target: u32) -> Vec<f32> {
    resample(ir, source, target, Boundary::PreserveTaps)
}

fn resample(ir: Vec<f32>, source: u32, target: u32, boundary: Boundary) -> Vec<f32> {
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
        // Synthetic responses begin at a known acoustic origin and decay
        // to silence. Use the full kernel area even at the boundary, as if
        // padded with zeros. Renormalizing only the surviving taps creates
        // a high-frequency shelf on the direct arrival.
        if let Boundary::ZeroPad = boundary {
            sum = width;
        }
        if sum.abs() > 1e-8 {
            for (dst, w) in result[start..end].iter_mut().zip(weights.iter()) {
                *dst += s * (*w / sum) as f32;
            }
        }
    }
    result
}

fn read(path: &Path) -> Result<(IrInfo, Vec<Vec<f32>>)> {
    let mut wav = hound::WavReader::open(path).map_err(|e| format!("{}: {e}", path.display()))?;
    let spec = wav.spec();
    if !matches!(spec.channels, 1 | 2)
        || !(32_000..=192_000).contains(&spec.sample_rate)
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
    let frames = wav.duration() as usize;
    // A 32-bit PCM sample can lose its low bits when converted to f32.
    // Compare at the original precision before normalizing the coefficients.
    if spec.sample_format == hound::SampleFormat::Int && spec.bits_per_sample > 24 {
        let raw = deinterleave(wav.samples::<i32>(), channels, frames)?;
        let info = IrInfo::measure(spec.sample_rate, &raw);
        let scale = 2_f32.powi(1 - i32::from(spec.bits_per_sample));
        let data = raw
            .into_iter()
            .map(|ch| ch.into_iter().map(|v| v as f32 * scale).collect())
            .collect();
        return Ok((info, data));
    }
    let data = deinterleave(wav::samples(&mut wav), channels, frames)?;
    if data.iter().flatten().any(|s| !s.is_finite()) {
        return Err("Non-finite IR".into());
    }
    Ok((IrInfo::measure(spec.sample_rate, &data), data))
}

fn deinterleave<T>(
    samples: impl Iterator<Item = hound::Result<T>>,
    channels: usize,
    frames: usize,
) -> Result<Vec<Vec<T>>> {
    let mut data: Vec<_> = (0..channels).map(|_| Vec::with_capacity(frames)).collect();
    for (i, s) in samples.enumerate() {
        data[i % channels].push(s?);
    }
    if data.iter().any(|ch| ch.len() != frames) {
        return Err("Incomplete IR".into());
    }
    Ok(data)
}

// Only complete, sample-identical periods in every channel qualify. Do this
// before resampling, which changes the samples at the period boundaries.
fn period<T: PartialEq>(data: &[Vec<T>]) -> usize {
    let len = data[0].len();
    (1..=len / 2)
        .find(|&n| len.is_multiple_of(n) && data.iter().all(|ch| ch[n..] == ch[..len - n]))
        .unwrap_or(len)
}

/// Source measurements, before resampling, length limits or deduplication.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct IrInfo {
    pub rate: u32,
    pub taps: usize,
    /// Shortest exact period shared by all channels, in samples.
    pub period: usize,
}

impl IrInfo {
    fn measure<T: PartialEq>(rate: u32, data: &[Vec<T>]) -> Self {
        Self {
            rate,
            taps: data[0].len(),
            period: period(data),
        }
    }
}

pub fn inspect_ir(path: &Path) -> Result<IrInfo> {
    Ok(read(path)?.0)
}

pub(crate) fn impulse(path: &Path, rate: u32, length: i16, dedup: bool) -> Result<Vec<Vec<f32>>> {
    if !(32_000..=192_000).contains(&rate) {
        return Err("Invalid IR target rate".into());
    }
    let (info, mut data) = read(path)?;
    if dedup {
        for ch in &mut data {
            ch.truncate(info.period);
        }
    }
    let cap = [usize::MAX, 8192, 2048, 512][length as usize];
    Ok(data
        .into_iter()
        .map(|ch| {
            let mut ir = convert(ch, info.rate, rate);
            if ir.len() > cap {
                ir.truncate(cap);
                let fade = (rate as usize / 1000).min(cap / 4);
                for (i, v) in ir[cap - fade..].iter_mut().rev().enumerate() {
                    *v *= i as f32 / fade as f32;
                }
            }
            ir
        })
        .collect())
}

/// Conservative starting level for newly loaded cabinets. Compute the
/// strongest frequency response across both channels. Never boost quiet IRs.
pub(crate) fn trim(path: &Path, rate: u32) -> Result<(i16, IrInfo)> {
    if !(32_000..=192_000).contains(&rate) {
        return Err("Invalid IR target rate".into());
    }
    let (info, data) = read(path)?;
    let taps = (info.taps as f64 * (rate as f64 / info.rate as f64)).ceil() as usize;
    let n = (taps * 2).next_power_of_two();
    let fft = FftPlanner::<f32>::new().plan_fft_forward(n);
    let mut bins = vec![C::ZERO; n];
    let mut max_power = 1_f32;
    for channel in data {
        bins.fill(C::ZERO);
        for (bin, v) in bins.iter_mut().zip(convert(channel, info.rate, rate)) {
            bin.re = v;
        }
        fft.process(&mut bins);
        for x in &bins {
            max_power = max_power.max(x.norm_sqr());
        }
    }
    Ok(((-10. * max_power.log10()).floor().max(-48.) as i16, info))
}

struct Stage {
    forward: Arc<dyn Fft<f32>>,
    inverse: Arc<dyn Fft<f32>>,
    filters: Vec<Vec<C>>,
    history: Vec<Vec<C>>,
    cursor: usize,
    filled: usize,
    scratch: Vec<C>,
    sum: Vec<C>,
    overlap: Vec<C>,
    ready: Vec<C>,
    phase: usize,
    pending: bool,
}

impl Stage {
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
            overlap: vec![C::ZERO; block],
            ready: vec![C::ZERO; block],
            phase: 0,
            pending: false,
        }
    }

    fn reset(&mut self) {
        self.phase = 0;
        self.filled = 0;
        self.pending = false;
        self.cursor = 0;
        self.overlap.fill(C::ZERO);
        self.ready.fill(C::ZERO);
    }

    #[inline]
    fn accumulate(&mut self, delay: usize) {
        let count = self.history.len();
        let past = &self.history[(self.cursor + count - delay) % count];
        for ((out, x), h) in self.sum.iter_mut().zip(past).zip(&self.filters[delay]) {
            *out += x * h;
        }
    }

    fn push(&mut self, input: &[C]) {
        let len = self.ready.len();
        let next = self.phase + input.len();
        if self.phase == 0 {
            self.sum.fill(C::ZERO);
        }
        self.history[self.cursor][self.phase..next].copy_from_slice(input);

        // Prior spectra can be accumulated before the forward FFT.
        // Leave the first and last callbacks free for the two transforms
        // when there are enough intermediate callbacks to carry the work.
        let margin = if len >= 8 * input.len() {
            input.len()
        } else {
            0
        };
        let span = len - 2 * margin;
        let work = |phase: usize| phase.saturating_sub(margin).min(span) * self.filled / span;
        for j in work(self.phase)..work(next) {
            self.accumulate(j + 1);
        }
        self.phase = next;
        if next != len {
            return;
        }
        self.phase = 0;
        let now = &mut self.history[self.cursor];
        now[len..].fill(C::ZERO);
        self.forward.process_with_scratch(now, &mut self.scratch);
        self.accumulate(0);
        self.pending = true;
        self.filled = (self.filled + 1).min(self.filters.len() - 1);
        self.cursor = (self.cursor + 1) % self.history.len();
    }
    fn finish(&mut self) {
        self.pending = false;
        let len = self.ready.len();
        self.inverse
            .process_with_scratch(&mut self.sum, &mut self.scratch);
        let (head, tail) = self.sum.split_at(len);
        for ((out, &x), &prev) in self.ready.iter_mut().zip(head).zip(&self.overlap) {
            *out = x + prev;
        }
        self.overlap.copy_from_slice(tail);
    }
}

struct Convolver(Vec<Stage>);

impl Convolver {
    fn new(ir: &[f32], block: usize) -> Self {
        let mut stages = Vec::new();
        let (mut offset, mut size) = (0, block);
        loop {
            let next = (size * 4).min(1024);
            let end = if next == size || ir.len() <= 12 * size {
                ir.len()
            } else {
                next
            };
            stages.push(Stage::new(&ir[offset..end], size));
            if end == ir.len() {
                break;
            }
            offset = end;
            size = next;
        }
        Self(stages)
    }

    fn run(&mut self, input: &[C], output: &mut [C]) {
        let (head, tails) = self.0.split_first_mut().unwrap();
        head.push(input);
        head.finish();
        output.copy_from_slice(&head.ready);
        // Each tail starts at tap L, exactly its FFT partition length.
        // Defer its inverse FFT to the first callback that consumes it.
        // This keeps the same partition boundaries, tap order and latency.
        for stage in tails {
            if stage.pending {
                stage.finish();
            }
            for (v, x) in output.iter_mut().zip(&stage.ready[stage.phase..]) {
                *v += x;
            }
            stage.push(input);
        }
    }
}

pub(crate) struct Cabinet {
    left: Convolver,
    right: Option<Convolver>,
    input: Vec<C>,
    output: Vec<C>,
    tail_blocks: usize,
    remaining: [usize; 2],
}

impl Cabinet {
    pub fn new(ir: &[Vec<f32>], block: usize) -> Self {
        Self {
            left: Convolver::new(&ir[0], block),
            right: ir
                .get(1)
                .filter(|ch| **ch != ir[0])
                .map(|ch| Convolver::new(ch, block)),
            input: vec![C::ZERO; block],
            output: vec![C::ZERO; block],
            tail_blocks: (ir[0].len() - 1).div_ceil(block),
            remaining: [0; 2],
        }
    }

    pub fn reset(&mut self) {
        self.remaining = [0; 2];
        for stage in self
            .left
            .0
            .iter_mut()
            .chain(self.right.iter_mut().flat_map(|r| &mut r.0))
        {
            stage.reset();
        }
    }

    pub fn process(&mut self, data: &mut [Frame], gain: f32) {
        // An unused channel should stay exactly silent despite roundoff
        // in the FFT. Let any preceding note finish its IR first.
        let gains = [0, 1].map(|ch| {
            if data.iter().any(|x| x[ch] != 0.) {
                self.remaining[ch] = self.tail_blocks;
            } else if self.remaining[ch] > 0 {
                self.remaining[ch] -= 1;
            } else {
                return 0.;
            }
            gain
        });
        if let Some(right) = &mut self.right {
            // Distinct filters already need two convolutions. Isolate their
            // inputs so even FFT roundoff cannot cross between channels.
            for (ch, kernel) in [&mut self.left, right].into_iter().enumerate() {
                for (x, frame) in self.input.iter_mut().zip(data.iter()) {
                    *x = C::new(frame[ch], 0.);
                }
                kernel.run(&self.input, &mut self.output);
                for (frame, x) in data.iter_mut().zip(&self.output) {
                    frame[ch] = x.re * gains[ch];
                }
            }
        } else {
            // A real mono impulse acts independently on the real and imaginary
            // components. Pack L+iR to share one FFT, delay line and multiply.
            for (x, &[l, r]) in self.input.iter_mut().zip(data.iter()) {
                *x = C::new(l, r);
            }
            self.left.run(&self.input, &mut self.output);
            for (frame, x) in data.iter_mut().zip(&self.output) {
                *frame = [x.re * gains[0], x.im * gains[1]];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exact_repeats_must_span_all_channels() {
        let a = [1., 2., 0.].repeat(4);
        let mut b = [0., 1.].repeat(6);
        assert_eq!(period(&[a.clone(), b.clone()]), 6);
        b[11] += 1e-6;
        assert_eq!(period(&[a, b]), 12);
    }

    #[test]
    fn silent_channels_stay_silent_without_cutting_off_their_tails() {
        let mut ir = vec![vec![0.; 1529]; 2];
        ir[0][23] = 0.9;
        ir[1][57] = 0.4;
        for channels in [1, 2] {
            for silent in 0..2 {
                ir[silent % channels][1528] = 0.5;
                let mut rack = Cabinet::new(&ir[..channels], 64);
                for block in 0..34 {
                    let mut input = [[0.; 2]; 64];
                    input[5][1 - silent] = 0.75;
                    if block == 1 {
                        input[63][silent] = 1.;
                    }
                    rack.process(&mut input, 1.);
                    if block == 25 {
                        assert!((input[55][silent] - 0.5).abs() < 1e-5);
                    }
                    if block == 0 || block > 25 {
                        assert!(input.iter().all(|x| x[silent] == 0.));
                    }
                }
            }
        }
    }

    #[test]
    fn reset_discards_pending_tail_transforms() {
        let mut ir = vec![0.; 48000];
        ir[256] = 0.75;
        ir[1024] = 0.5;
        let mut cab = Cabinet::new(&[ir], 64);
        // End right after both tail stages have completed a forward FFT.
        for _ in 0..16 {
            cab.process(&mut [[1.; 2]; 64], 1.);
        }
        cab.reset();
        // A non-silent input keeps the channel active. Only the new
        // impulse should appear at each exact partition boundary.
        for i in 0..17 {
            let mut data = [[0.; 2]; 64];
            if i == 0 {
                data[0] = [0.5; 2];
            }
            cab.process(&mut data, 1.);
            let expected = match i {
                4 => 0.375,
                16 => 0.25,
                _ => 0.,
            };
            assert!(data[0].iter().all(|v| (v - expected).abs() < 1e-6));
            assert!(data[1..].iter().flatten().all(|v| v.abs() < 1e-6));
        }
    }

    #[test]
    fn matches_direct_convolution_across_partitions_and_wraparound() {
        for (size, n) in [
            (8, 37),
            (16, 797),
            (64, 3377),
            (128, 14107),
            (256, 8192),
            (512, 9999),
        ] {
            let len = (3 * n + size * 2) / size * size;
            let mut x = vec![[0.; 2]; len];
            let mut y = x.clone();
            let mut ir = vec![vec![0.; n]; 2];
            // Sparse stereo filters, dense input. Include both sides of each boundary.
            for k in [
                0,
                1,
                size - 1,
                size,
                4 * size - 1,
                4 * size,
                1023,
                1024,
                2047,
                4096,
                n - 1,
            ] {
                if k < n {
                    ir[0][k] = 0.25;
                    ir[1][k] = -0.125;
                }
            }
            for (i, v) in x.iter_mut().enumerate() {
                *v = [(i as f32).sin(), (0.17 * i as f32).cos()];
            }
            for channels in [1, 2] {
                y.fill([0.; 2]);
                for ch in 0..2 {
                    for (k, &h) in ir[ch % channels]
                        .iter()
                        .enumerate()
                        .filter(|(_, h)| **h != 0.)
                    {
                        for (dst, sample) in y[k..].iter_mut().zip(&x) {
                            dst[ch] += h * sample[ch];
                        }
                    }
                }
                let mut cab = Cabinet::new(&ir[..channels], size);
                for _ in 0..2 {
                    let mut actual = x.clone();
                    for block in actual.chunks_mut(size) {
                        cab.process(block, 1.);
                    }
                    for (a, b) in actual.iter().flatten().zip(y.iter().flatten()) {
                        assert!((a - b).abs() < 1e-5, "{a} vs {b} block {size}");
                    }
                    cab.reset();
                }
            }
        }
    }
}
