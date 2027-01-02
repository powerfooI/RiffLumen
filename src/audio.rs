#[cfg(windows)]
mod asio;
#[cfg(windows)]
use asio::Stream;
#[cfg(windows)]
pub use asio::{devices, Endpoint};
pub mod calibration;
pub mod latency;
pub mod listening;
mod metrics;
mod preview;
pub use preview::check_output;
pub mod reamp;
pub mod reference;
pub(crate) use preview::Preview;
#[cfg(any(test, feature = "offline-monitor"))]
pub use preview::PreviewDriver;
#[cfg(any(test, feature = "offline-monitor"))]
pub(crate) mod offline;
use crate::{
    live::{self, Controller, Live},
    practice::{self, Player, Practice},
    preset::Preset,
    Format, Frame, Result,
};
#[cfg(not(windows))]
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, Device, Stream, StreamConfig,
};
use crossbeam_utils::atomic::AtomicCell;
pub use metrics::CallbackTime;
#[cfg(any(test, feature = "offline-monitor"))]
pub use offline::Driver as OfflineDriver;
use rtrb::{Producer, RingBuffer};
use std::{
    sync::{
        atomic::{
            AtomicBool, AtomicU32, AtomicUsize,
            Ordering::{Acquire, Relaxed, Release},
        },
        Arc,
    },
    time::{Duration, Instant},
};

#[cfg(not(windows))]
#[derive(Clone)]
pub struct Endpoint {
    stable_id: Option<String>,
    pub name: String,
    pub channels: usize,
    pub discovered_rate: u32,
    device: Device,
    formats: Vec<cpal::SupportedStreamConfigRange>,
}

#[cfg(not(windows))]
impl Endpoint {
    /// Read the ranges advertised at discovery without opening a stream.
    /// Unknown buffer limits must be verified when the device actually starts.
    pub fn supports(&self, format: Format) -> Option<bool> {
        let mut verdict = None;
        for range in &self.formats {
            if usize::from(range.channels()) != self.channels
                || range.sample_format() != cpal::SampleFormat::F32
            {
                continue;
            }
            verdict.get_or_insert(false);
            if !(range.min_sample_rate()..=range.max_sample_rate()).contains(&format.rate) {
                continue;
            }
            match *range.buffer_size() {
                cpal::SupportedBufferSize::Range { min, max }
                    if (min..=max).contains(&(format.size as u32)) =>
                {
                    return Some(true)
                }
                cpal::SupportedBufferSize::Unknown => return None,
                _ => {}
            }
        }
        verdict
    }

    pub fn nominal_rate(&self, input: bool) -> Option<u32> {
        let config = if input {
            self.device.default_input_config()
        } else {
            self.device.default_output_config()
        };
        config.ok().map(|c| c.sample_rate())
    }
    pub fn hardware_id(&self) -> Option<&str> {
        self.stable_id.as_deref()
    }

    pub fn id(&self) -> String {
        self.stable_id.clone().unwrap_or_else(|| self.name.clone())
    }
}

#[cfg(not(windows))]
pub fn devices() -> Result<(Vec<Endpoint>, Vec<Endpoint>)> {
    let host = cpal::default_host();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for device in host.devices()? {
        let endpoint = |channels: u16, discovered_rate: u32, formats| Endpoint {
            discovered_rate,
            stable_id: device.id().ok().map(|v| v.to_string()),
            formats,
            name: device
                .to_string()
                .chars()
                .filter(|c| !c.is_control())
                .collect(),
            channels: channels as usize,
            device: device.clone(),
        };
        if device.supports_input() {
            if let Ok(c) = device.default_input_config() {
                inputs.push(endpoint(
                    c.channels(),
                    c.sample_rate(),
                    device
                        .supported_input_configs()
                        .map(Iterator::collect)
                        .unwrap_or_default(),
                ));
            }
        }
        if device.supports_output() {
            if let Ok(c) = device.default_output_config() {
                outputs.push(endpoint(
                    c.channels(),
                    c.sample_rate(),
                    device
                        .supported_output_configs()
                        .map(Iterator::collect)
                        .unwrap_or_default(),
                ));
            }
        }
    }
    Ok((inputs, outputs))
}

#[derive(Default)]
pub struct Controls {
    gain: AtomicU32,
    initial_listen: Option<f32>,
    pub(crate) locks: crate::dsp::locks::Locks,
    input_times: metrics::Timings,
    output_times: metrics::Timings,
    overflows: AtomicU32,
    underflows: AtomicU32,
    device_xruns: AtomicU32,
    post_peak: AtomicU32,
    attenuation: AtomicU32,
    limited_frames: AtomicU32,
    dsp_ns: AtomicU32,
    worst_ns: AtomicU32,
    queued: AtomicUsize,
    capacity: AtomicUsize,
    bypass: AtomicBool,
    pub calibration: calibration::Calibration,
    probe: Option<TestOutput>,
    pub input: AtomicU32,
    pub output: AtomicU32,
    pub xruns: AtomicU32,
    pub failed: AtomicBool,
}

/// Last completed processing block, and worst time since monitoring started.
/// Queue occupancy is sampled at the producer, just after a block is sent.
#[derive(Debug, Copy, Clone)]
pub struct Performance {
    pub micros: f32,
    pub max_micros: f32,
    pub queued: usize,
    pub capacity: usize,
    pub xruns: u32,
    pub overflows: u32,
    pub underflows: u32,
    pub device_xruns: u32,
    pub input_callback: Option<CallbackTime>,
    pub output_callback: Option<CallbackTime>,
}

impl Controls {
    pub fn performance(&self) -> Performance {
        Performance {
            micros: self.dsp_ns.load(Relaxed) as f32 * 0.001,
            max_micros: self.worst_ns.load(Relaxed) as f32 * 0.001,
            queued: self.queued.load(Relaxed),
            capacity: self.capacity.load(Relaxed),
            xruns: self.xruns.load(Relaxed),
            overflows: self.overflows.load(Relaxed),
            underflows: self.underflows.load(Relaxed),
            device_xruns: self.device_xruns.load(Relaxed),
            input_callback: self.input_times.read(),
            output_callback: self.output_times.read(),
        }
    }

    /// Peak after protection and maximum gain reduction since the last read.
    /// Sustained limiting means at least 1 dB in every block for half a second.
    pub fn take_limiter(&self, rate: u32) -> (f32, f32, bool) {
        let peak = f32::from_bits(self.post_peak.swap(0, Relaxed));
        let factor = f32::from_bits(self.attenuation.swap(0, Relaxed));
        let reduction_db = 20. * factor.max(1.).log10();
        (
            peak,
            reduction_db.max(0.),
            self.limited_frames.load(Relaxed) >= rate / 2,
        )
    }

    pub(crate) fn with_listen_gain(gain: f32) -> Self {
        Self {
            initial_listen: Some(gain),
            ..Self::default()
        }
    }

    fn protect(&self, block: &mut [Frame], limit: impl FnOnce(&mut [Frame]) -> f32) {
        meter(&self.output, block.as_flattened());
        let gain = limit(block);
        meter(&self.post_peak, block.as_flattened());
        self.attenuation.fetch_max(gain.recip().to_bits(), Relaxed);
        let limited = if gain <= 0.891_250_9 {
            self.limited_frames
                .load(Relaxed)
                .saturating_add(block.len() as u32)
        } else {
            0
        };
        self.limited_frames.store(limited, Relaxed);
    }

    pub fn update(&self, gain: f32, bypass: bool) {
        self.gain.store(gain.to_bits(), Relaxed);
        self.bypass.store(bypass, Relaxed);
    }
}

// None of the hardware channels have these indices. A parked stream runs
// silent callbacks until it is selected. Only its callback can acknowledge PARK.
const PARK: usize = usize::MAX - 1;
const SILENT: usize = usize::MAX;

#[derive(Clone, Copy)]
struct Route {
    from: usize,
    to: usize,
}

impl Route {
    fn read(self, frame: &[f32], mix: f32) -> f32 {
        let sample = |i: usize| {
            frame
                .get(i)
                .copied()
                .filter(|v| v.is_finite())
                .unwrap_or(0.)
        };
        let next = sample(self.to);
        if self.from == self.to {
            next
        } else {
            sample(self.from) * (1. - mix) + next * mix
        }
    }

    fn write(self, frame: &mut [f32], sample: Frame, mix: f32) {
        let mut send = |first: usize, weight: f32| {
            if first >= frame.len() {
                return;
            }
            if first + 1 == frame.len() {
                frame[first] += weight * (sample[0] + sample[1]) * 0.5;
            } else {
                frame[first] += weight * sample[0];
                frame[first + 1] += weight * sample[1];
            }
        };
        if self.from == self.to {
            send(self.to, 1.);
        } else {
            send(self.from, 1. - mix);
            send(self.to, mix);
        }
    }
}

enum TestOutput {
    Latency(Box<latency::Probe>),
    Reamp(reamp::Capture),
}
impl TestOutput {
    fn process(&self, block: &mut [Frame]) {
        match self {
            Self::Latency(p) => p.process(block),
            Self::Reamp(p) => p.process(block),
        }
    }
}

struct Input {
    block: Vec<Frame>,
    filled: usize,
    engine: Live,
    practice: Player,
    window: calibration::Window,
    master: f32,
    listen: f32,
    tx: Producer<Frame>,
}

impl Input {
    fn feed(&mut self, samples: &[f32], channels: usize, route: Route, ctl: &Controls) {
        self.window.inspect(&ctl.calibration, samples, channels);
        let frames = samples.chunks_exact(channels);
        let len = frames.len() as f32;
        let reamp = matches!(&ctl.probe, Some(TestOutput::Reamp(_)));
        for (i, frame) in frames.enumerate() {
            // Reamp uses a fixed route. Preserve invalid returns for the
            // capture's overload stop instead of concealing them as silence.
            let sample = if reamp {
                frame.get(route.to).copied().unwrap_or(f32::NAN)
            } else {
                route.read(frame, (i + 1) as f32 / len)
            };
            self.block[self.filled] = [sample; 2];
            self.filled += 1;
            if self.filled == self.block.len() {
                self.filled = 0;
                if let Some(probe) = &ctl.probe {
                    // A dedicated loopback stream never echoes the incoming signal.
                    probe.process(&mut self.block);
                    if self.tx.push_entire_slice(&self.block).is_err() {
                        ctl.failed.store(true, Relaxed);
                    }
                    continue;
                }
                meter(&ctl.input, self.block.as_flattened());
                let gain = f32::from_bits(ctl.gain.load(Relaxed));
                self.practice.before(&mut self.block);
                let bypass = ctl.bypass.load(Relaxed);
                let start = Instant::now();
                self.engine.process(&mut self.block, 1., bypass);
                let elapsed = start.elapsed().as_nanos().min(u32::MAX as u128) as u32;
                ctl.dsp_ns.store(elapsed, Relaxed);
                ctl.worst_ns.fetch_max(elapsed, Relaxed);
                if !self.block.as_flattened().iter().all(|x| x.is_finite()) {
                    self.block.fill([0.; 2]);
                    ctl.failed.store(true, Relaxed);
                }
                self.window.feed(
                    &ctl.calibration,
                    self.practice.dry(),
                    &self.block,
                    self.engine.format().rate,
                );
                let listen = if bypass { 1. } else { self.engine.listen_gain };
                self.practice
                    .after_monitored(&mut self.block, self.listen, listen, |x| {
                        self.engine.listen_band(x)
                    });
                self.listen = listen;
                crate::dsp::ramp(&mut self.block, self.master, gain);
                self.master = gain;
                ctl.protect(&mut self.block, |block| {
                    self.engine.protect_with_gain(block, gain)
                });
                if self.tx.push_entire_slice(&self.block).is_err() {
                    ctl.overflows.fetch_add(1, Relaxed);
                    ctl.xruns.fetch_add(1, Relaxed);
                }
                let capacity = self.tx.buffer().capacity();
                ctl.queued.store(capacity - self.tx.slots(), Relaxed);
                ctl.capacity.store(capacity, Relaxed);
            }
        }
    }
}

// Peak values are nonnegative, so their float bits sort in numeric order.
fn meter(dest: &AtomicU32, samples: &[f32]) {
    let peak = samples.iter().fold(0_f32, |p, x| p.max(x.abs()));
    dest.fetch_max(peak.to_bits(), Relaxed);
}

struct Output {
    rx: rtrb::Consumer<Frame>,
    running: bool,
    // Last routed pair before an underrun. Never replay a probe or move
    // residual audio to another channel during a handoff.
    last: Option<(usize, Frame)>,
    restarting: bool,
}

trait Sink: Send + 'static {
    fn play(&mut self, data: &mut [f32], channels: usize, route: Route, ctl: &Controls);
}

impl Sink for Output {
    fn play(&mut self, data: &mut [f32], channels: usize, route: Route, ctl: &Controls) {
        data.fill(0.);
        // A stopped reamp must also silence any sends already in the FIFO.
        if let Some(TestOutput::Reamp(p)) = &ctl.probe {
            if p.stopped() || ctl.failed.load(Relaxed) || ctl.xruns.load(Relaxed) > 0 {
                p.stop();
                return;
            }
        }
        let Ok(block) = self.rx.read_chunk(data.len() / channels) else {
            if self.running {
                if ctl.probe.is_none() {
                    self.restarting = true;
                    if let Some((pair, tail)) = self.last.take().filter(|(p, _)| {
                        *p == route.to
                            && route.from == route.to
                            && ctl.gain.load(Relaxed) != 0
                            && !ctl.failed.load(Relaxed)
                    }) {
                        let n = (data.len() / channels).min(64);
                        for (i, frame) in data.chunks_exact_mut(channels).take(n).enumerate() {
                            let gain = 1. - (i + 1) as f32 / n as f32;
                            for (v, x) in frame.iter_mut().skip(pair).zip(tail) {
                                *v = gain * x;
                            }
                        }
                    }
                }
                ctl.underflows.fetch_add(1, Relaxed);
                ctl.xruns.fetch_add(1, Relaxed);
            }
            self.running = false;
            return;
        };
        self.running = true;
        // Publish the consumer cursor once per device buffer, including
        // when a channel handoff spans the end of the ring.
        let (first, second) = block.as_slices();
        if channels == 2 && route.from == 0 && route.to == 0 {
            let (a, b) = data.as_chunks_mut::<2>().0.split_at_mut(first.len());
            a.copy_from_slice(first);
            b.copy_from_slice(second);
        } else {
            let frames = data.chunks_exact_mut(channels);
            let len = frames.len() as f32;
            for (i, (frame, &sample)) in frames.zip(first.iter().chain(second)).enumerate() {
                route.write(frame, sample, (i + 1) as f32 / len);
            }
        }
        block.commit_all();
        if self.restarting {
            let n = (data.len() / channels).min(64);
            for (i, frame) in data.chunks_exact_mut(channels).take(n).enumerate() {
                let gain = (i + 1) as f32 / n as f32;
                for x in frame {
                    *x *= gain;
                }
            }
            self.restarting = false;
        }
        self.last = data.chunks_exact(channels).next_back().and_then(|f| {
            Some((
                route.to,
                [
                    *f.get(route.to)?,
                    f.get(route.to + 1).copied().unwrap_or(0.),
                ],
            ))
        });
    }
}

struct Status {
    channel: AtomicUsize,
    failed: AtomicBool,
    generation: AtomicUsize,
}

impl Status {
    fn new(channel: usize) -> Self {
        Self {
            channel: AtomicUsize::new(channel),
            failed: AtomicBool::new(false),
            generation: AtomicUsize::new(0),
        }
    }

    #[cfg(not(windows))]
    fn errors(self: &Arc<Self>, ctl: &Arc<Controls>) -> impl FnMut(cpal::Error) + Send + 'static {
        let status = self.clone();
        let ctl = ctl.clone();
        move |e| match e.kind() {
            cpal::ErrorKind::Xrun => {
                ctl.device_xruns.fetch_add(1, Relaxed);
                ctl.xruns.fetch_add(1, Relaxed);
            }
            cpal::ErrorKind::RealtimeDenied => {}
            _ => {
                if let Some(TestOutput::Reamp(p)) = &ctl.probe {
                    p.stop();
                }
                status.failed.store(true, Relaxed);
            }
        }
    }

    // Only the control thread waits. Audio callbacks never block.
    #[cfg(any(test, not(windows)))]
    fn wait_parked(&self, timeout: Duration) -> Result<()> {
        let start = Instant::now();
        loop {
            if self.failed.load(Relaxed) {
                return Err(crate::Diagnostic::StreamFailed.into());
            }
            if self.channel.load(Acquire) == SILENT {
                return Ok(());
            }
            if start.elapsed() >= timeout {
                return Err(crate::Diagnostic::CallbackTimeout.into());
            }
            std::thread::sleep(Duration::from_millis(1));
        }
    }

    #[cfg(any(test, not(windows)))]
    fn handoff(&self, next: &Status, channel: usize) -> Result<()> {
        // Require a real callback from the new stream before touching the old one.
        next.wait_parked(Duration::from_millis(500))?;
        let previous = self.channel.swap(PARK, Release);
        if let Err(err) = self
            .wait_parked(Duration::from_millis(100))
            .and_then(|()| next.wait_parked(Duration::ZERO))
        {
            self.channel.store(previous, Release);
            return Err(err);
        }
        next.channel.store(channel, Release);
        Ok(())
    }
}

// Only the active callback owns the DSP or the queue reader. Move the box
// through a single lock-free slot on device changes, never on channel changes.
type Slot<T> = Arc<AtomicCell<Option<Box<T>>>>;

struct Callback<T> {
    status: Arc<Status>,
    slot: Slot<T>,
    local: Option<Box<T>>,
    previous: usize,
}

impl<T> Callback<T> {
    fn new(slot: &Slot<T>, channel: usize) -> Self {
        const { assert!(AtomicCell::<Option<Box<T>>>::is_lock_free()) };
        Self {
            status: Arc::new(Status::new(channel)),
            slot: slot.clone(),
            local: None,
            previous: if channel == PARK { SILENT } else { channel },
        }
    }

    fn run(&mut self, process: impl FnOnce(&mut T, Route)) -> bool {
        let request = self.status.channel.load(Acquire);
        if request == SILENT {
            return false;
        }
        let to = if request == PARK { SILENT } else { request };
        if self.local.is_none() && request != PARK {
            self.local = self.slot.take();
        }
        let active = self.local.is_some();
        if let Some(state) = &mut self.local {
            process(
                state,
                Route {
                    from: self.previous,
                    to,
                },
            );
            self.previous = to;
        }
        if request == PARK {
            if let Some(state) = self.local.take() {
                self.slot.store(Some(state));
            }
            // A timeout may have cancelled the handoff during this callback.
            let _ = self
                .status
                .channel
                .compare_exchange(PARK, SILENT, Release, Relaxed);
        }
        active
    }
}

impl Callback<Input> {
    fn feed(&mut self, data: &[f32], channels: usize, ctl: &Controls) {
        let start = Instant::now();
        if self.run(|source, route| source.feed(data, channels, route, ctl)) {
            self.status.generation.fetch_add(1, Relaxed);
            ctl.input_times.record(start.elapsed());
        }
    }
}

impl<T: Sink> Callback<T> {
    #[cfg(not(windows))]
    fn open_output(
        self,
        device: &Endpoint,
        format: Format,
        controls: &Arc<Controls>,
    ) -> Result<LiveStream> {
        let channels = device.channels;
        let mut cb = self;
        let status = cb.status.clone();
        let ctl = controls.clone();
        let stream = device.device.build_output_stream(
            stream_config(format, channels),
            move |data: &mut [f32], _| cb.play(data, channels, &ctl),
            status.errors(controls),
            None,
        )?;
        stream.play()?;
        Ok(LiveStream {
            _stream: Some(stream),
            status,
        })
    }

    fn play(&mut self, data: &mut [f32], channels: usize, ctl: &Controls) {
        let start = Instant::now();
        if self.run(|sink, route| sink.play(data, channels, route, ctl)) {
            self.status.generation.fetch_add(1, Relaxed);
            ctl.output_times.record(start.elapsed());
        } else {
            data.fill(0.);
        }
    }
}

struct LiveStream {
    // The offline test driver invokes the callbacks without a device.
    _stream: Option<Stream>,
    status: Arc<Status>,
}

struct Setup {
    format: Format,
    input: Slot<Input>,
    output: Slot<Output>,
    controls: Arc<Controls>,
}

#[cfg(not(windows))]
fn stream_config(format: Format, channels: usize) -> StreamConfig {
    StreamConfig {
        channels: channels as u16,
        sample_rate: format.rate,
        buffer_size: BufferSize::Fixed(format.size as u32),
    }
}

#[cfg(not(windows))]
impl Setup {
    fn open_input(&self, device: &Endpoint, channel: usize) -> Result<LiveStream> {
        let channels = device.channels;
        let mut cb = Callback::new(&self.input, channel);
        let status = cb.status.clone();
        let ctl = self.controls.clone();
        let stream = device.device.build_input_stream(
            stream_config(self.format, channels),
            move |data: &[f32], _| cb.feed(data, channels, &ctl),
            status.errors(&self.controls),
            None,
        )?;
        stream.play()?;
        Ok(LiveStream {
            _stream: Some(stream),
            status,
        })
    }

    fn open_output(&self, device: &Endpoint, first: usize) -> Result<LiveStream> {
        Callback::new(&self.output, first).open_output(device, self.format, &self.controls)
    }
}

pub struct Monitor {
    output: LiveStream,
    input: LiveStream,
    setup: Setup,
    pub controller: Controller,
    pub practice: Practice,
}

impl Monitor {
    pub fn rate(&self) -> u32 {
        self.setup.format.rate
    }

    pub fn controls(&self) -> &Controls {
        &self.setup.controls
    }

    pub(crate) fn progress(&self) -> Option<(usize, usize)> {
        self.input._stream.as_ref()?;
        Some((
            self.input.status.generation.load(Relaxed),
            self.output.status.generation.load(Relaxed),
        ))
    }
    pub fn failed(&self) -> bool {
        self.input.status.failed.load(Relaxed)
            || self.output.status.failed.load(Relaxed)
            || self.controls().failed.load(Relaxed)
    }

    pub fn set_channels(&self, channel: usize, first: usize) {
        self.input.status.channel.store(channel, Release);
        self.output.status.channel.store(first, Release);
    }

    #[cfg(not(windows))]
    pub fn switch_input(&mut self, device: &Endpoint, channel: usize) -> Result<()> {
        let next = self.setup.open_input(device, PARK)?;
        self.input.status.handoff(&next.status, channel)?;
        self.input = next;
        Ok(())
    }

    #[cfg(not(windows))]
    pub fn switch_output(&mut self, device: &Endpoint, first: usize) -> Result<()> {
        let next = self.setup.open_output(device, PARK)?;
        self.output.status.handoff(&next.status, first)?;
        self.output = next;
        Ok(())
    }
}

pub fn start(
    input: &Endpoint,
    output: &Endpoint,
    route: (usize, usize),
    format: Format,
    preset: &Preset,
    controls: Controls,
) -> Result<Monitor> {
    let (channel, first) = route;
    if channel >= input.channels || first >= output.channels {
        return Err("Channel unavailable".into());
    }
    let (setup, controller, practice) = prepare(format, preset, controls)?;
    #[cfg(not(windows))]
    let (output, input) = (
        setup.open_output(output, first)?,
        setup.open_input(input, channel)?,
    );
    #[cfg(windows)]
    let (input, output) = asio::duplex(&setup, input, output, route)?;
    Ok(Monitor {
        input,
        output,
        setup,
        controller,
        practice,
    })
}

fn prepare(
    format: Format,
    preset: &Preset,
    controls: Controls,
) -> Result<(Setup, Controller, Practice)> {
    let Format { size, rate } = format;
    let listen = controls.initial_listen.unwrap_or(1.);
    let (controller, engine) = live::prepare_with_trim(preset, format, 1., listen, controls.locks)?;
    let (practice, player) = practice::pair(rate, size);
    let (tx, rx) = RingBuffer::new(size * 4);
    let setup = Setup {
        format,
        controls: Arc::new(controls),
        input: Arc::new(AtomicCell::new(Some(Box::new(Input {
            block: vec![[0.; 2]; size],
            practice: player,
            master: 0.,
            listen,
            window: Default::default(),
            filled: 0,
            engine,
            tx,
        })))),
        output: Arc::new(AtomicCell::new(Some(Box::new(Output {
            rx,
            running: false,
            last: None,
            restarting: false,
        })))),
    };
    Ok((setup, controller, practice))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn harness(size: usize, echo: bool) -> (Controls, Input, Output) {
        let ctl = Controls::default();
        ctl.update(1., false);
        let (tx, rx) = RingBuffer::new(size);
        let (_, engine) = live::prepare(
            &Preset::external(None, None, echo),
            Format { rate: 48000, size },
            1.,
        )
        .unwrap();
        let (_, practice) = practice::pair(48000, size);
        (
            ctl,
            Input {
                tx,
                engine,
                block: vec![[0.; 2]; size],
                filled: 0,
                practice,
                master: 1.,
                listen: 1.,
                window: Default::default(),
            },
            Output {
                rx,
                running: false,
                last: None,
                restarting: false,
            },
        )
    }
    #[test]
    fn limiter_reports_post_peak_reduction_and_sustained_activity() {
        let (ctl, mut input, mut output) = harness(128, false);
        let route = Route { from: 0, to: 0 };
        let mut stereo = [0.; 256];
        for i in 1..=188 {
            input.feed(&[2.; 128], 1, route, &ctl);
            output.play(&mut stereo, 2, route, &ctl);
            let (post, reduction, warning) = ctl.take_limiter(48000);
            assert!((post - 0.8912509).abs() < 1e-6);
            assert_eq!(stereo[0], post);
            assert!((reduction - 7.0206).abs() < 0.001);
            assert_eq!(warning, i == 188);
        }
        assert_eq!(f32::from_bits(ctl.output.load(Relaxed)), 2.);
        assert_eq!(ctl.take_limiter(48000), (0., 0., true));
        for _ in 0..50 {
            input.feed(&[0.; 128], 1, route, &ctl);
            output.play(&mut stereo, 2, route, &ctl);
        }
        assert!(!ctl.take_limiter(48000).2);
    }

    #[test]
    fn wrapped_output_keeps_stereo_order_and_one_continuous_route_fade() {
        let (mut tx, rx) = RingBuffer::new(5);
        let mut output = Output {
            rx,
            running: false,
            last: None,
            restarting: false,
        };
        let ctl = Controls::default();
        let stereo = Route { from: 0, to: 0 };
        tx.push_entire_slice(&[[0.; 2]; 4]).unwrap();
        output.play(&mut [0.; 8], 2, stereo, &ctl);
        let signal = [[1., 2.], [3., 4.], [5., 6.], [7., 8.]];
        tx.push_entire_slice(&signal).unwrap();
        let mut direct = [0.; 8];
        output.play(&mut direct, 2, stereo, &ctl);
        assert_eq!(direct, signal.as_flattened());
        tx.push_entire_slice(&signal).unwrap();
        let mut fade = [1.; 12];
        output.play(&mut fade, 3, Route { from: 0, to: 2 }, &ctl);
        assert_eq!(
            fade,
            [0.75, 1.5, 0.375, 1.5, 2., 1.75, 1.25, 1.5, 4.125, 0., 0., 7.5]
        );
        assert_eq!(tx.slots(), 5);
    }

    #[test]
    fn underrun_fades_both_edges_without_repeating_or_moving_the_tail() {
        let (mut tx, rx) = RingBuffer::new(128);
        let mut output = Output {
            rx,
            running: false,
            last: None,
            restarting: false,
        };
        let ctl = Controls::default();
        ctl.update(1., false);
        let route = Route { from: 2, to: 2 };
        let mut data = [0.; 512];
        tx.push_entire_slice(&[[0.5, -0.25]; 128]).unwrap();
        output.play(&mut data, 4, route, &ctl);
        output.play(&mut data, 4, route, &ctl);
        assert_eq!(&data[..4], &[0., 0., 0.5 * 63. / 64., -0.25 * 63. / 64.]);
        assert!(data[63 * 4..].iter().all(|&x| x == 0.));
        output.play(&mut data, 4, route, &ctl);
        assert_eq!(data, [0.; 512]);
        tx.push_entire_slice(&[[0.5, -0.25]; 128]).unwrap();
        output.play(&mut data, 4, route, &ctl);
        assert_eq!(data[2], 0.5 / 64.);
        assert_eq!(data[510], 0.5);
        output.play(&mut data, 4, Route { from: 0, to: 0 }, &ctl);
        assert_eq!(data, [0.; 512]);
        assert_eq!(ctl.performance().underflows, 2);
    }

    #[test]
    fn queue_faults_are_counted_separately_from_device_xruns() {
        let (ctl, mut input, mut output) = harness(128, false);
        let route = Route { from: 0, to: 0 };
        let mut stereo = [0.; 256];
        output.play(&mut stereo, 2, route, &ctl); // Startup silence.
        input.feed(&[0.1; 256], 1, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        let s = ctl.performance();
        assert_eq!(
            (s.xruns, s.overflows, s.underflows, s.device_xruns),
            (2, 1, 1, 0)
        );
    }

    #[test]
    fn matched_switches_keep_equal_signals_level_across_the_entire_block() {
        let (ctl, mut input, mut output) = harness(128, false);
        let quiet = Preset::empty("quiet");
        let mut loud = Preset::empty("loud");
        loud.level_db = 20;
        let (mut controller, engine) = live::prepare(&quiet, input.engine.format(), 1.).unwrap();
        input.engine = engine;
        let route = Route { from: 0, to: 0 };
        for (board, trim) in [(&loud, -20.), (&quiet, 0.)] {
            controller
                .submit_with_trim(board, crate::dsp::db(trim))
                .unwrap();
            let mut stereo = [0.; 256];
            input.feed(&[0.05; 128], 1, route, &ctl);
            output.play(&mut stereo, 2, route, &ctl);
            let peak = stereo.iter().copied().fold(0., f32::max);
            assert!(
                stereo.iter().all(|x| (*x - 0.05).abs() < 1e-6),
                "peak {peak}"
            );
        }
    }

    #[test]
    fn queued_trim_keeps_the_graph_and_survives_a_rejected_switch() {
        let (mut controller, mut engine) = live::prepare_with_trim(
            &Preset::empty("first"),
            Format {
                rate: 48000,
                size: 128,
            },
            1.,
            0.25,
            Default::default(),
        )
        .unwrap();
        assert_eq!(engine.listen_gain, 0.25);
        let mut next = Preset::empty("second");
        next.level_db = 20;
        controller.submit(&next).unwrap();
        controller.set_listen_gain(0.1);
        next.level_db = 2000;
        assert!(controller.submit_with_trim(&next, 1.).is_err());
        let mut raw = [[0.05; 2]; 128];
        engine.process(&mut raw, 1., false);
        assert!((raw[127][0] - 0.5).abs() < 1e-6);
        assert_eq!(engine.listen_gain, 0.1);
    }

    #[test]
    fn monitor_trim_ramps_after_recording_and_leaves_metering_and_bypass_intact() {
        let (ctl, mut input, mut output) = harness(128, false);
        let (mut practice, player) = practice::pair(48000, 128);
        input.practice = player;
        let folder = std::env::temp_dir().join(format!("rl-trim-{}", std::process::id()));
        let take = practice.recorder.start(&folder).unwrap();
        let route = Route { from: 0, to: 0 };
        let (mut controller, engine) =
            live::prepare(&Preset::empty("dry"), input.engine.format(), 1.).unwrap();
        input.engine = engine;
        controller.set_listen_gain(crate::dsp::db(-12.));
        let mut stereo = [0.; 256];
        let target = 0.5 * crate::dsp::db(-12.);
        input.feed(&[0.5; 128], 1, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        assert!(stereo[0] < 0.5 && stereo[0] > target);
        assert!((stereo[255] - target).abs() < 1e-6);
        ctl.output.store(0, Relaxed);
        input.feed(&[0.5; 128], 1, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        assert!(stereo.iter().all(|v| (*v - target).abs() < 1e-6));
        assert!((f32::from_bits(ctl.output.load(Relaxed)) - target).abs() < 1e-6);
        let stats = ctl.performance();
        assert_eq!((stats.queued, stats.capacity, stats.xruns), (128, 128, 0));
        assert!(stats.max_micros >= stats.micros);
        output.play(&mut stereo, 2, route, &ctl);
        assert_eq!(ctl.performance().xruns, 1);
        ctl.update(1., true);
        input.feed(&[0.5; 128], 1, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        assert!((stereo[255] - 0.5).abs() < 1e-6);
        assert_eq!(practice.recorder.stop().unwrap(), 384);
        for file in [take.dry, take.wet] {
            let mut wav = hound::WavReader::open(file).unwrap();
            assert!(wav.samples::<f32>().all(|sample| sample.unwrap() == 0.5));
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn live_channels_crossfade_one_callback_including_mono_output() {
        let (ctl, mut input, mut output) = harness(64, false);
        let frames = [0.25, 0.75].repeat(64);
        let mut data = [0.; 64 * 3];
        input.feed(&frames, 2, Route { from: 0, to: 1 }, &ctl);
        output.play(&mut data, 3, Route { from: 0, to: 2 }, &ctl);
        for (i, frame) in data.as_chunks::<3>().0.iter().enumerate() {
            let t = (i + 1) as f32 / 64.;
            let sample = 0.25 + 0.5 * t;
            assert_eq!(*frame, [sample * (1. - t), sample * (1. - t), sample * t]);
        }
        input.feed(&frames, 2, Route { from: 1, to: 1 }, &ctl);
        output.play(&mut data, 3, Route { from: 2, to: 2 }, &ctl);
        assert_eq!(data[..], [0., 0., 0.75].repeat(64));
        assert_eq!(ctl.xruns.load(Relaxed), 0);
    }

    #[test]
    fn standby_waits_then_inherits_the_running_processor() {
        let slot = Arc::new(AtomicCell::new(Some(Box::new(0))));
        let mut old = Callback::new(&slot, 6);
        let mut next = Callback::new(&slot, PARK);
        assert!(old.run(|value, _| *value = 41));
        assert!(!next.run(|_, _| panic!("standby ran early")));
        let status = old.status.clone();
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let start = Instant::now();
                while status.channel.load(Acquire) != PARK {
                    assert!(start.elapsed() < Duration::from_secs(1));
                    std::thread::yield_now();
                }
                assert!(old.run(|value, route| {
                    assert_eq!((route.from, route.to), (6, SILENT));
                    *value += 1;
                }));
            });
            status.handoff(&next.status, 0).unwrap();
        });
        assert!(!old.run(|_, _| panic!("retired stream still active")));
        assert!(next.run(|value, route| {
            assert_eq!(*value, 42);
            assert_eq!((route.from, route.to), (SILENT, 0));
        }));
    }

    #[test]
    fn failed_candidate_does_not_stop_the_current_stream() {
        let old = Status::new(6);
        let next = Status::new(PARK);
        next.failed.store(true, Relaxed);
        assert!(old.handoff(&next, 0).is_err());
        assert_eq!(old.channel.load(Relaxed), 6);
        assert!(!old.failed.load(Relaxed));
    }

    #[test]
    fn maximum_master_gain_respects_monitor_ceiling_and_mute() {
        use crate::{dsp::db, session::MASTER_LIMIT_DB};
        let (ctl, mut input, mut output) = harness(128, false);
        let route = Route { from: 0, to: 0 };
        let mut stereo = [0.; 256];
        ctl.update(db(MASTER_LIMIT_DB as f32), false);
        input.feed(&[0.5; 128], 1, route, &ctl);
        output.play(&mut stereo, 2, route, &ctl);
        assert!(stereo.iter().all(|s| (*s - db(-1.)).abs() < 1e-6));

        ctl.update(0., false);
        // Allow one block for the master ramp, then verify silence.
        for _ in 0..2 {
            input.feed(&[0.5; 128], 1, route, &ctl);
            output.play(&mut stereo, 2, route, &ctl);
        }
        assert_eq!(stereo, [0.; 256]);
    }

    #[test]
    fn stomp_route_echo_and_mute_across_callbacks() {
        let (ctl, mut input, mut output) = harness(128, true);
        let mut frames = [0.; 128 * 8];
        frames[0] = 0.95; // Device chain A must not leak into the dry input.
        frames[6] = 0.5;
        let mut phones = [0.; 128 * 8];
        for i in 0..=225 {
            input.feed(&frames, 8, Route { from: 6, to: 6 }, &ctl);
            output.play(&mut phones, 8, Route { from: 0, to: 0 }, &ctl);
            if i == 0 {
                assert_eq!(&phones[..8], &[0.5, 0.5, 0., 0., 0., 0., 0., 0.]);
                frames.fill(0.);
            }
            if i == 112 {
                // Sample 14400 is 300 ms after the impulse.
                assert_eq!(&phones[64 * 8..64 * 8 + 2], &[0.275, 0.275]);
                ctl.update(0., false);
            }
        }
        // The second tap landed in the last block while muted.
        assert!(phones.iter().all(|&x| x == 0.));
        assert_eq!(ctl.xruns.load(Relaxed), 0);
    }

    #[test]
    fn routes_selected_channel_across_callbacks_and_silences_extra_outputs() {
        let (ctl, mut input, mut output) = harness(64, false);
        let mut data = [7.; 64 * 4];
        input.feed(&[0.7, 0.25].repeat(30), 2, Route { from: 1, to: 1 }, &ctl);
        output.play(&mut data, 4, Route { from: 2, to: 2 }, &ctl);
        assert!(data.iter().all(|&x| x == 0.));
        input.feed(&[0.7, 0.25].repeat(34), 2, Route { from: 1, to: 1 }, &ctl);
        output.play(&mut data, 4, Route { from: 2, to: 2 }, &ctl);
        assert_eq!(data[..], [0., 0., 0.25, 0.25].repeat(64));
        output.play(&mut data, 4, Route { from: 2, to: 2 }, &ctl);
        assert_eq!(ctl.xruns.load(Relaxed), 1);
        for (i, frame) in data.as_chunks::<4>().0.iter().enumerate() {
            let tail = 0.25 * (63 - i) as f32 / 64.;
            assert_eq!(*frame, [0., 0., tail, tail]);
        }
        output.play(&mut data, 4, Route { from: 2, to: 2 }, &ctl);
        assert!(data.iter().all(|&x| x == 0.));
    }
}
