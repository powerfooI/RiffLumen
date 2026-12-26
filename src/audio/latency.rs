//! A short, explicitly requested line-loopback test. Use the same FIFO and
//! callbacks as monitoring, with no path from input to output.
use super::*;
const LENGTH: usize = 127;
pub(super) struct Probe {
    reference: [f32; LENGTH],
    period: usize,
    captured: Box<[AtomicU32]>,
    cursor: AtomicUsize,
}

impl Probe {
    fn new(rate: u32) -> Self {
        let period = rate as usize / 3;
        let mut seed = 73_u32;
        let reference = std::array::from_fn(|_| {
            seed ^= seed << 13;
            seed ^= seed >> 17;
            seed ^= seed << 5;
            if seed & 1 == 0 {
                0.025
            } else {
                -0.025
            }
        });
        Self {
            reference,
            period,
            captured: (0..period * 4).map(|_| AtomicU32::new(0)).collect(),
            cursor: AtomicUsize::new(0),
        }
    }
    pub(super) fn process(&self, block: &mut [Frame]) {
        let mut i = self.cursor.load(Relaxed);
        for frame in block {
            if let Some(value) = self.captured.get(i) {
                value.store(frame[0].to_bits(), Relaxed);
                let pos = i % self.period;
                *frame = [
                    if i >= self.period && pos < LENGTH {
                        self.reference[pos]
                    } else {
                        0.
                    },
                    0.,
                ];
                i += 1;
            } else {
                *frame = [0.; 2];
            }
        }
        self.cursor.store(i, Release);
    }
    // Normalized correlation accepts either cable polarity. Reject unrelated
    // signals and inconsistent peaks instead of publishing a guess.
    fn estimate(&self) -> Option<usize> {
        let samples: Vec<_> = self
            .captured
            .iter()
            .map(|x| f32::from_bits(x.load(Relaxed)))
            .collect();
        let energy = self.reference.iter().map(|x| x * x).sum::<f32>();
        let mut hits = Vec::new();
        for burst in samples[self.period..].chunks_exact(self.period) {
            let mut best = (0.0, 0);
            for (lag, window) in burst.windows(LENGTH).enumerate() {
                let power = window.iter().map(|x| x * x).sum::<f32>();
                if power < 1e-6 {
                    continue;
                }
                let dot = window
                    .iter()
                    .zip(self.reference)
                    .map(|(a, b)| a * b)
                    .sum::<f32>();
                let score = dot.abs() / (energy * power).sqrt();
                if score > best.0 {
                    best = (score, lag);
                }
            }
            if best.0 > 0.48 && best.1 > 0 {
                hits.push(best.1);
            }
        }
        hits.sort_unstable();
        (hits.len() == 3 && hits[2] - hits[0] <= 8).then(|| hits[1])
    }
}

/// Run on a worker with the physical output connected to a line input and
/// direct monitoring disabled. No signal is retained after the measurement.
pub fn measure(
    input: &Endpoint,
    output: &Endpoint,
    route: (usize, usize),
    format: Format,
) -> Result<f32> {
    format.validate()?;
    let controls = Controls {
        probe: Some(TestOutput::Latency(Box::new(Probe::new(format.rate)))),
        ..Default::default()
    };
    let stream = start(
        input,
        output,
        route,
        format,
        &Preset::empty("Loopback"),
        controls,
    )?;
    let Some(TestOutput::Latency(probe)) = &stream.controls().probe else {
        unreachable!()
    };
    let deadline = Instant::now() + Duration::from_secs(4);
    while probe.cursor.load(Acquire) < probe.captured.len() {
        if Instant::now() > deadline || stream.failed() {
            return Err("Loopback stream interrupted".into());
        }
        std::thread::sleep(Duration::from_millis(20));
    }
    if stream.controls().xruns.load(Relaxed) > 0 {
        return Err("Unstable audio clock".into());
    }
    let lag = probe.estimate().ok_or("No consistent loopback signal")?;
    Ok(lag as f32 * 1000. / format.rate as f32)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn simulated_physical_return_recovers_the_delay_through_the_actual_fifo() -> Result<()> {
        for (rate, size) in [(44100, 64), (48000, 128), (96000, 512)] {
            let controls = Controls {
                probe: Some(TestOutput::Latency(Box::new(Probe::new(rate)))),
                ..Default::default()
            };
            let (monitor, mut driver) =
                offline::open(Format { rate, size }, &Preset::empty("Probe"), controls)?;
            let mut cable = vec![0.; size];
            let mut pulses = 0;
            for _ in 0..(rate as usize * 4 / 3).div_ceil(size) {
                let out = driver.block(&cable);
                for (sample, frame) in cable.iter_mut().zip(out) {
                    assert_eq!(frame[1], 0.);
                    assert!(frame[0].abs() <= 0.025);
                    if frame[0] != 0. {
                        pulses += 1;
                    }
                    *sample = frame[0] * -0.8;
                }
            }
            assert_eq!(pulses, 3 * LENGTH);
            assert_eq!(
                match &monitor.controls().probe {
                    Some(TestOutput::Latency(p)) => p.estimate(),
                    _ => unreachable!(),
                },
                Some(size)
            );
        }
        Ok(())
    }

    #[test]
    fn requires_three_consistent_returns_and_rejects_silence() {
        let p = Probe::new(48000);
        assert_eq!(p.estimate(), None);
        for i in 1..4 {
            for (j, s) in p.reference.iter().enumerate() {
                p.captured[p.period * i + 481 + j].store((-0.4 * s).to_bits(), Relaxed);
            }
        }
        assert_eq!(p.estimate(), Some(481));
        p.captured[p.period..p.period * 2]
            .iter()
            .for_each(|v| v.store(0, Relaxed));
        assert_eq!(p.estimate(), None);
        let mut block = [[0.9; 2]; 1024];
        p.process(&mut block);
        assert!(block.iter().all(|s| *s == [0.; 2]));
    }
}
