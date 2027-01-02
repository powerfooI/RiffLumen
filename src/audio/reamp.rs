//! Explicit mono send/return for device characterization. Uses the monitoring
//! FIFO, but the input can never feed the output. No device selection defaults.
use super::*;

const FORMAT: Format = Format {
    rate: 48_000,
    size: 128,
};

struct Take {
    send: Vec<f32>,
    received: Vec<f32>,
    index: usize,
}

impl Take {
    fn new(send: Vec<f32>) -> Result<Box<Self>> {
        if send.is_empty()
            || send.len() > FORMAT.rate as usize * 30
            || send.iter().any(|v| !v.is_finite() || v.abs() > 0.025)
        {
            return Err("Expected a bounded line test signal (max 30 s, peak 0.025)".into());
        }
        Ok(Box::new(Self {
            received: vec![0.; send.len()],
            send,
            index: 0,
        }))
    }
}

// Exactly one take can be outstanding. Only the worker creates and
// destroys buffers. During a pause the callback discards input and keeps
// the same FIFO clock running with silence.
pub(super) struct Capture {
    pending: AtomicCell<Option<Box<Take>>>,
    ready: AtomicCell<Option<Box<Take>>>,
    stopped: AtomicBool,
    last_channel: bool,
}

impl Capture {
    fn new(last_channel: bool) -> Self {
        const { assert!(AtomicCell::<Option<Box<Take>>>::is_lock_free()) };
        Self {
            pending: AtomicCell::new(None),
            ready: AtomicCell::new(None),
            stopped: AtomicBool::new(false),
            last_channel,
        }
    }

    pub(super) fn stopped(&self) -> bool {
        self.stopped.load(Acquire)
    }

    pub(super) fn stop(&self) {
        self.stopped.store(true, Release);
    }

    pub(super) fn process(&self, block: &mut [Frame]) {
        let Some(mut take) = self.pending.take() else {
            block.fill([0.; 2]);
            return;
        };
        for frame in block {
            let x = frame[0];
            *frame = [0.; 2];
            if take.index == take.send.len() || self.stopped() {
                continue;
            }
            if !x.is_finite() || x.abs() >= 0.98 {
                self.stop();
                continue;
            }
            take.received[take.index] = x;
            let value = take.send[take.index];
            // Route::write averages both channels for a mono/last output.
            *frame = if self.last_channel {
                [value; 2]
            } else {
                [value, 0.]
            };
            take.index += 1;
        }
        if take.index == take.send.len() || self.stopped() {
            self.ready.store(Some(take));
        } else {
            self.pending.store(Some(take));
        }
    }
}

#[cfg(not(windows))]
fn check_endpoint(
    expected_id: &str,
    current_id: &str,
    channels: usize,
    selected: usize,
    config: cpal::SupportedStreamConfig,
) -> Result<()> {
    if current_id != expected_id || usize::from(config.channels()) != channels {
        return Err("Reamp device or channel layout changed. Select the route again".into());
    }
    if selected >= channels {
        return Err("Reamp channel unavailable".into());
    }
    if config.sample_rate() != FORMAT.rate || config.sample_format() != cpal::SampleFormat::F32 {
        return Err("Reamp requires a 48 kHz float interface".into());
    }
    if let cpal::SupportedBufferSize::Range { min, max } = *config.buffer_size() {
        if !(min..=max).contains(&(FORMAT.size as u32)) {
            return Err("Reamp requires support for 128-frame buffers".into());
        }
    }
    Ok(())
}

/// Check the current device identity and format without opening streams.
/// The route is (return input, isolated send output), both zero-based.
pub fn validate_route(input: &Endpoint, output: &Endpoint, route: (usize, usize)) -> Result<()> {
    #[cfg(windows)]
    return asio::validate_reamp(input, output, route, FORMAT);
    #[cfg(not(windows))]
    {
        let id = input
            .hardware_id()
            .filter(|id| !id.is_empty() && output.hardware_id() == Some(*id))
            .ok_or("Choose input and output on one identifiable interface")?;
        check_endpoint(
            id,
            &input.device.id()?.to_string(),
            input.channels,
            route.0,
            input.device.default_input_config()?,
        )?;
        check_endpoint(
            id,
            &output.device.id()?.to_string(),
            output.channels,
            route.1,
            output.device.default_output_config()?,
        )
    }
}

/// Keep one fixed clock and route across a sequence of isolated probes.
/// Opening never sends a signal. Drop the session before changing devices.
pub struct Session<'a> {
    input: &'a Endpoint,
    output: &'a Endpoint,
    route: (usize, usize),
    stream: Option<Monitor>,
}

impl<'a> Session<'a> {
    pub fn open(input: &'a Endpoint, output: &'a Endpoint, route: (usize, usize)) -> Result<Self> {
        validate_route(input, output, route)?;
        let controls = Controls {
            probe: Some(TestOutput::Reamp(Capture::new(
                route.1 + 1 == output.channels,
            ))),
            ..Default::default()
        };
        let stream = start(
            input,
            output,
            route,
            FORMAT,
            &Preset::empty("Reamp"),
            controls,
        )?;
        validate_route(input, output, route)?;
        Ok(Self {
            input,
            output,
            route,
            stream: Some(stream),
        })
    }

    /// Run on a worker. Include silence on both ends of each signal.
    /// A transport failure closes both streams and cannot be retried in place.
    pub fn exchange(&mut self, send: Vec<f32>, cancel: &AtomicBool) -> Result<Vec<f32>> {
        self.run(Take::new(send)?, cancel)
    }

    fn run(&mut self, take: Box<Take>, cancel: &AtomicBool) -> Result<Vec<f32>> {
        let stream = self.stream.take().ok_or("Reamp session closed")?;
        let Some(TestOutput::Reamp(capture)) = &stream.controls().probe else {
            unreachable!()
        };
        let deadline = Instant::now()
            + Duration::from_secs(4 + take.send.len() as u64 / u64::from(FORMAT.rate));
        let check = || -> Result<()> {
            if cancel.load(Acquire)
                || stream.failed()
                || stream.controls().xruns.load(Acquire) > 0
                || Instant::now() >= deadline
            {
                capture.stop();
                return Err("Reamp interrupted, cancelled or timed out".into());
            }
            if capture.stopped() {
                return Err("Invalid or overloaded reamp return. Check the route and gain".into());
            }
            Ok(())
        };
        validate_route(self.input, self.output, self.route)?;
        check()?;
        capture.pending.store(Some(take));
        loop {
            check()?;
            if let Some(done) = capture.ready.take() {
                validate_route(self.input, self.output, self.route)?;
                check()?;
                self.stream = Some(stream);
                return Ok(done.received);
            }
            std::thread::sleep(Duration::from_millis(5))
        }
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
    if cancel.load(Acquire) {
        return Err("Cancelled".into());
    }
    let take = Take::new(send)?;
    Session::open(input, output, route)?.run(take, cancel)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(windows))]
    #[test]
    fn rechecks_live_identity_layout_and_stream_format() -> Result<()> {
        use cpal::{SampleFormat, SupportedBufferSize, SupportedStreamConfig};
        let config = |channels, rate, format| {
            SupportedStreamConfig::new(channels, rate, SupportedBufferSize::Unknown, format)
        };
        let valid = config(8, 48_000, SampleFormat::F32);
        check_endpoint("a", "a", 8, 7, valid)?;
        assert!(check_endpoint("a", "b", 8, 7, valid).is_err());
        assert!(check_endpoint("a", "a", 8, 8, valid).is_err());
        // A changed channel count can remap a send even if its index still fits.
        for changed in [
            config(6, 48_000, SampleFormat::F32),
            config(8, 44_100, SampleFormat::F32),
            config(8, 48_000, SampleFormat::I16),
            SupportedStreamConfig::new(
                8,
                48_000,
                SupportedBufferSize::Range { min: 256, max: 512 },
                SampleFormat::F32,
            ),
        ] {
            assert!(check_endpoint("a", "a", 8, 1, changed).is_err());
        }
        Ok(())
    }

    #[test]
    fn fixed_return_rejects_invalid_samples_and_mutes_queued_sends() -> Result<()> {
        for invalid in [f32::NAN, f32::INFINITY, f32::NEG_INFINITY] {
            let controls = Controls {
                probe: Some(TestOutput::Reamp(Capture::new(true))),
                ..Default::default()
            };
            let (setup, _, _) = prepare(FORMAT, &Preset::empty("Test"), controls)?;
            let ctl = &setup.controls;
            let Some(TestOutput::Reamp(probe)) = &ctl.probe else {
                unreachable!()
            };
            let mut input = Callback::new(&setup.input, 1);
            let mut output = Callback::new(&setup.output, 3);
            let mut signal = [invalid, 0.3].repeat(FORMAT.size);
            let mut out = vec![1.; FORMAT.size * 4];
            input.feed(&signal, 2, ctl);
            output.play(&mut out, 4, ctl);
            assert!(out.iter().all(|&x| x == 0.));
            assert!(probe.pending.take().is_none());

            probe.pending.store(Some(Take::new(vec![0.012; 512])?));
            input.feed(&signal, 2, ctl);
            output.play(&mut out, 4, ctl);
            assert_eq!(out, [0., 0., 0., 0.012].repeat(FORMAT.size));
            assert!(probe.ready.take().is_none());

            input.feed(&signal, 2, ctl);
            signal[1] = invalid;
            input.feed(&signal, 2, ctl);
            assert!(probe.stopped());
            let partial = probe.ready.take().unwrap();
            assert_eq!(partial.index, 2 * FORMAT.size);
            assert_eq!(partial.received[0], 0.3);
            output.play(&mut out, 4, ctl);
            assert!(out.iter().all(|&x| x == 0.));
            assert_eq!(Route { from: 1, to: 1 }.read(&signal[..2], 1.), 0.);
        }
        Ok(())
    }

    #[test]
    fn isolated_send_and_overload_stop() -> Result<()> {
        let probe = Capture::new(false);
        probe.pending.store(Some(Take::new(vec![0.012; 512])?));
        let mut block = [[0.3; 2], [0.95; 2], [1.; 2], [0.2; 2]];
        probe.process(&mut block);
        assert_eq!(block, [[0.012, 0.], [0.012, 0.], [0.; 2], [0.; 2]]);
        assert!(probe.stopped());
        assert!(Take::new(vec![0.026]).is_err());
        assert!(Take::new(vec![f32::NAN]).is_err());
        assert!(Take::new(vec![]).is_err());
        assert!(Take::new(vec![0.; FORMAT.rate as usize * 30 + 1]).is_err());
        Ok(())
    }

    #[test]
    fn same_clock_discards_idle_input_and_separates_takes() -> Result<()> {
        let controls = Controls {
            probe: Some(TestOutput::Reamp(Capture::new(false))),
            ..Default::default()
        };
        let (monitor, mut driver) = offline::open(FORMAT, &Preset::empty("Test"), controls)?;
        let Some(TestOutput::Reamp(probe)) = &monitor.controls().probe else {
            unreachable!()
        };
        for count in [1, 127, 128, 129, 301] {
            for _ in 0..4 {
                let out = driver.block(&[f32::NAN; 128]);
                assert!(out.iter().all(|&frame| frame == [0.; 2]));
                assert!(probe.ready.take().is_none());
            }
            let value = count as f32 / 20_000.;
            probe.pending.store(Some(Take::new(vec![value; count])?));
            for pos in (0..count).step_by(128) {
                let block = driver.block(&[-value; 128]);
                for (i, frame) in block.iter().enumerate() {
                    let send = if pos + i < count { value } else { 0. };
                    assert_eq!(*frame, [send, 0.]);
                }
            }
            let done = probe.ready.take().unwrap();
            assert_eq!(done.index, count);
            assert_eq!(done.received, vec![-value; count]);
            assert!(!probe.stopped());
        }
        Ok(())
    }

    #[test]
    fn stream_fault_silences_already_queued_probe() -> Result<()> {
        for xrun in [true, false] {
            let controls = Controls {
                probe: Some(TestOutput::Reamp(Capture::new(false))),
                ..Default::default()
            };
            let (setup, _, _) = prepare(FORMAT, &Preset::empty("Test"), controls)?;
            let ctl = &setup.controls;
            let Some(TestOutput::Reamp(probe)) = &ctl.probe else {
                unreachable!()
            };
            let mut input = Callback::new(&setup.input, 0);
            let mut output = Callback::new(&setup.output, 0);
            probe.pending.store(Some(Take::new(vec![0.02; 512])?));
            input.feed(&[0.1; 128], 1, ctl);
            if xrun {
                ctl.xruns.store(1, Release);
            } else {
                ctl.failed.store(true, Release);
            }
            let mut data = [1.; 256];
            output.play(&mut data, 2, ctl);
            assert_eq!(data, [0.; 256]);
            assert!(probe.stopped());
        }
        Ok(())
    }

    #[test]
    fn simulated_cable_uses_real_fifo_without_feedback() -> Result<()> {
        let signal: Vec<f32> = (0..48000)
            .map(|i| if i % 431 == 0 { 0.02 } else { 0. })
            .collect();
        let probe = Capture::new(false);
        probe.pending.store(Some(Take::new(signal.clone())?));
        let controls = Controls {
            probe: Some(TestOutput::Reamp(probe)),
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
        let done = probe.ready.take().unwrap();
        for (sample, x) in done.received[128..].iter().zip(signal) {
            assert_eq!(*sample, -0.5 * x);
        }
        Ok(())
    }
}
