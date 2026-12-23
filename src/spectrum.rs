//! The callback only copies pairs of frames to a bounded SPSC queue. A slow
//! analyzer loses display frames and can never delay the monitor.
use crate::{dsp::peq::ListenBand, Frame};
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::{
    atomic::{AtomicUsize, Ordering::Relaxed},
    mpsc::{sync_channel, Receiver, SyncSender},
    Arc,
};

type Sample = [Frame; 2];
const N: usize = 4096;
const BINS: usize = 241;
pub struct Trace {
    pub before: Vec<f32>,
    pub after: Vec<f32>,
}

pub(crate) struct Tap {
    request: Arc<AtomicUsize>,
    queue: Producer<Sample>,
    prior: Vec<Frame>,
    pub band: ListenBand,
    pub solo: Option<usize>,
    pub target: Option<usize>,
}
pub(crate) struct Reader {
    request: Arc<AtomicUsize>,
    queue: Consumer<Sample>,
    analysis: Option<Analysis>,
}

pub(crate) fn connect(size: usize) -> (Tap, Reader) {
    let request = Arc::new(AtomicUsize::new(0));
    let (tx, rx) = RingBuffer::new(N * 2);
    (
        Tap {
            request: request.clone(),
            queue: tx,
            prior: vec![[0.; 2]; size],
            band: Default::default(),
            target: None,
            solo: None,
        },
        Reader {
            request,
            queue: rx,
            analysis: None,
        },
    )
}

impl Tap {
    pub fn begin(&mut self, bypass: bool) -> bool {
        let cmd = self.request.load(Relaxed);
        self.solo = None;
        self.target = (cmd >> 4).checked_sub(1).filter(|_| !bypass);
        self.band.active = false;
        if self.target.is_some() {
            self.solo = (cmd & 15).checked_sub(1);
        }
        self.target.is_some()
    }
    pub fn before(&mut self, block: &[Frame]) {
        self.prior.copy_from_slice(block);
    }
    pub fn after(&mut self, block: &[Frame], p: &[f32], rate: f32) {
        if let Some(i) = self.solo {
            self.band.tune(p[i * 3], p[i * 3 + 2], rate);
        }
        if self.queue.slots() >= block.len() {
            for (&a, &b) in self.prior.iter().zip(block) {
                let _ = self.queue.push([a, b]);
            }
        }
    }
}

struct Analysis {
    input: SyncSender<Vec<Sample>>,
    output: Receiver<Trace>,
    history: std::collections::VecDeque<Sample>,
}

impl Analysis {
    fn start(rate: u32) -> Option<Self> {
        let (tx, rx) = sync_channel::<Vec<Sample>>(1);
        let (out, output) = sync_channel(1);
        std::thread::Builder::new()
            .name("eq-spectrum".into())
            .spawn(move || {
                let mut fft = Analyzer::new(rate);
                while let Ok(data) = rx.recv() {
                    let _ = out.try_send(Trace {
                        before: fft.run(&data, 0),
                        after: fft.run(&data, 1),
                    });
                }
            })
            .ok()?;
        Some(Self {
            input: tx,
            output,
            history: std::collections::VecDeque::with_capacity(N),
        })
    }
}

impl Reader {
    pub fn poll(&mut self, rate: u32, selected: Option<(usize, Option<usize>)>) -> Option<Trace> {
        let cmd = selected.map_or(0, |(slot, solo)| {
            ((slot + 1) << 4) | solo.filter(|i| *i < 4).map_or(0, |i| i + 1)
        });
        if cmd >> 4 != self.request.load(Relaxed) >> 4 {
            self.request.store(0, Relaxed);
            self.analysis = None;
            while self.queue.pop().is_ok() {}
            if cmd != 0 {
                self.analysis = Analysis::start(rate);
            }
        }
        self.request.store(cmd, Relaxed);
        let a = self.analysis.as_mut()?;
        let n = self.queue.slots();
        for _ in 0..n {
            if let Ok(s) = self.queue.pop() {
                if a.history.len() == N {
                    a.history.pop_front();
                }
                a.history.push_back(s);
            }
        }
        if n > 0 && a.history.len() == N {
            let _ = a.input.try_send(a.history.iter().copied().collect());
        }
        a.output.try_recv().ok()
    }
}

use rustfft::{num_complex::Complex32, Fft, FftPlanner};
struct Analyzer {
    fft: Arc<dyn Fft<f32>>,
    bins: Vec<Complex32>,
    weights: Vec<f32>,
    rate: u32,
}
impl Analyzer {
    fn new(rate: u32) -> Self {
        Self {
            fft: FftPlanner::new().plan_fft_forward(N),
            bins: vec![Complex32::default(); N],
            rate,
            weights: (0..N)
                .map(|i| 0.5 - 0.5 * (std::f32::consts::TAU * i as f32 / N as f32).cos())
                .collect(),
        }
    }
    fn run(&mut self, data: &[Sample], stream: usize) -> Vec<f32> {
        // Pack stereo as real + imaginary. Summing mirrored bin powers
        // keeps an inverted or hard-panned channel in the display.
        for ((b, s), &w) in self.bins.iter_mut().zip(data).zip(&self.weights) {
            let [l, r] = s[stream];
            *b = Complex32::new(l * w, r * w);
        }
        self.fft.process(&mut self.bins);
        let bin = |i: f32| {
            (20. * 1000f32.powf(i / (BINS - 1) as f32) * N as f32 / self.rate as f32)
                .round()
                .clamp(1., (N / 2) as f32) as usize
        };
        (0..BINS)
            .map(|i| {
                let peak = (bin(i as f32 - 0.5)..=bin(i as f32 + 0.5))
                    .map(|k| self.bins[k].norm_sqr() + self.bins[N - k].norm_sqr())
                    .fold(0., f32::max);
                10. * (4. * peak / (N * N) as f32).max(1e-12).log10()
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn anti_phase_stereo_and_level_difference() {
        let data: Vec<_> = (0..N)
            .map(|i| {
                let v = (i as f32 * std::f32::consts::TAU * 80. / N as f32).sin();
                [[v, -v], [v * 0.5, -v * 0.5]]
            })
            .collect();
        let mut fft = Analyzer::new(48000);
        for (side, db) in [(0, 0.), (1, -6.0206)] {
            let peak = fft.run(&data, side).into_iter().fold(-120., f32::max);
            assert!((peak - db).abs() < 0.01);
        }
    }
}
