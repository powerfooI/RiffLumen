//! Explicit mono send/return for device characterization. Uses the monitoring
//! FIFO, but the input can never feed the output. No device selection defaults.
use super::*;

pub(super) struct Capture {
    send: Box<[f32]>,
    received: Box<[AtomicU32]>,
    index: AtomicUsize,
    overloaded: AtomicBool,
    last_channel: bool,
}

impl Capture {
    fn new(signal: Vec<f32>, last_channel: bool) -> Result<Self> {
        if signal.is_empty()
            || signal.len() > 48000 * 30
            || signal.iter().any(|v| !v.is_finite() || v.abs() > 0.025)
        {
            return Err("Expected a bounded line test signal (max 30 s, peak 0.025)".into());
        }
        Ok(Self {
            received: (0..signal.len()).map(|_| AtomicU32::new(0)).collect(),
            send: signal.into_boxed_slice(),
            index: AtomicUsize::new(0),
            overloaded: AtomicBool::new(false),
            last_channel,
        })
    }
    pub(super) fn process(&self, block: &mut [Frame]) {
        let mut i = self.index.load(Relaxed);
        for frame in block {
            let x = frame[0];
            *frame = [0.; 2];
            if i == self.send.len() || self.overloaded.load(Relaxed) {
                continue;
            }
            if !x.is_finite() || x.abs() >= 0.98 {
                self.overloaded.store(true, Release);
                continue;
            }
            self.received[i].store(x.to_bits(), Relaxed);
            let value = self.send[i];
            // Route::write averages both channels for a mono/last output.
            *frame = if self.last_channel {
                [value; 2]
            } else {
                [value, 0.]
            };
            i += 1;
        }
        self.index.store(i, Release);
    }
}

/// Run on a worker, with an explicitly configured, isolated reamp route.
/// Channel indices are zero-based. Never changes hardware rate or gain.
/// The caller supplies silence on both ends for noise and latency checks.
pub fn exchange(
    input: &Endpoint,
    output: &Endpoint,
    route: (usize, usize),
    send: Vec<f32>,
    cancel: &AtomicBool,
) -> Result<Vec<f32>> {
    if input.hardware_id().is_none()
        || input.hardware_id() != output.hardware_id()
        || input.nominal_rate(true) != Some(48000)
        || output.nominal_rate(false) != Some(48000)
        || route.0 >= input.channels
        || route.1 >= output.channels
    {
        return Err("Choose input and output on one 48 kHz interface with valid channels".into());
    }
    if cancel.load(Acquire) {
        return Err("Cancelled".into());
    }
    let controls = Controls {
        probe: Some(TestOutput::Reamp(Capture::new(
            send,
            route.1 + 1 == output.channels,
        )?)),
        ..Default::default()
    };
    let stream = start(
        input,
        output,
        route,
        Format {
            rate: 48000,
            size: 128,
        },
        &Preset::empty("Reamp"),
        controls,
    )?;
    let Some(TestOutput::Reamp(capture)) = &stream.controls().probe else {
        unreachable!()
    };
    let deadline = Instant::now() + Duration::from_secs(4 + capture.send.len() as u64 / 48000);
    loop {
        if cancel.load(Acquire)
            || stream.failed()
            || stream.controls().xruns.load(Acquire) > 0
            || Instant::now() >= deadline
        {
            return Err("Reamp interrupted, cancelled or timed out".into());
        }
        if capture.overloaded.load(Acquire) {
            return Err("Return overload. Reduce hardware gain".into());
        }
        if capture.index.load(Acquire) == capture.received.len() {
            return Ok(capture
                .received
                .iter()
                .map(|v| f32::from_bits(v.load(Relaxed)))
                .collect());
        }
        std::thread::sleep(Duration::from_millis(10))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn isolated_send_and_overload_stop() -> Result<()> {
        let probe = Capture::new(vec![0.012; 512], false)?;
        let mut block = [[0.3; 2], [0.95; 2], [1.; 2], [0.2; 2]];
        probe.process(&mut block);
        assert_eq!(block, [[0.012, 0.], [0.012, 0.], [0.; 2], [0.; 2]]);
        assert!(probe.overloaded.load(Acquire));
        assert!(Capture::new(vec![0.026], false).is_err());
        assert!(Capture::new(vec![f32::NAN], false).is_err());
        Ok(())
    }
    #[test]
    fn simulated_cable_uses_real_fifo_without_feedback() -> Result<()> {
        let signal: Vec<f32> = (0..48000)
            .map(|i| if i % 431 == 0 { 0.02 } else { 0. })
            .collect();
        let controls = Controls {
            probe: Some(TestOutput::Reamp(Capture::new(signal.clone(), false)?)),
            ..Default::default()
        };
        let (monitor, mut driver) = offline::open(
            Format {
                rate: 48000,
                size: 128,
            },
            &Preset::empty("Test"),
            controls,
        )?;
        let mut cable = vec![0.; 128];
        for input in signal.as_chunks::<128>().0 {
            let block = driver.block(&cable);
            for ((x, frame), source) in cable.iter_mut().zip(block).zip(input) {
                assert_eq!(*frame, [*source, 0.]);
                *x = -0.5 * frame[0];
            }
        }
        let Some(TestOutput::Reamp(probe)) = &monitor.controls().probe else {
            unreachable!()
        };
        for (sample, x) in probe.received[128..].iter().zip(signal) {
            assert_eq!(f32::from_bits(sample.load(Acquire)), -0.5 * x);
        }
        Ok(())
    }
}
