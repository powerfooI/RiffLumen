pub mod calibration;
use crate::{
    live::{self, Controller, Live},
    practice::{self, Player, Practice},
    preset::Preset,
    Format, Frame, Result,
};
use cpal::{
    traits::{DeviceTrait, HostTrait, StreamTrait},
    BufferSize, Device, Stream, StreamConfig,
};
use crossbeam_utils::atomic::AtomicCell;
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

pub struct Endpoint {
    pub name: String,
    pub channels: usize,
    device: Device,
}

impl Endpoint {
    pub fn id(&self) -> String {
        self.device
            .id()
            .map(|id| id.to_string())
            .unwrap_or_else(|_| self.name.clone())
    }
}

pub fn devices() -> Result<(Vec<Endpoint>, Vec<Endpoint>)> {
    let host = cpal::default_host();
    let mut inputs = Vec::new();
    let mut outputs = Vec::new();
    for device in host.devices()? {
        let endpoint = |channels: u16| Endpoint {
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
                inputs.push(endpoint(c.channels()));
            }
        }
        if device.supports_output() {
            if let Ok(c) = device.default_output_config() {
                outputs.push(endpoint(c.channels()));
            }
        }
    }
    Ok((inputs, outputs))
}

#[derive(Default)]
pub struct Controls {
    gain: AtomicU32,
    initial_listen: Option<f32>,
    dsp_ns: AtomicU32,
    worst_ns: AtomicU32,
    queued: AtomicUsize,
    capacity: AtomicUsize,
    bypass: AtomicBool,
    pub calibration: calibration::Calibration,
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
}

impl Controls {
    pub fn performance(&self) -> Performance {
        Performance {
            micros: self.dsp_ns.load(Relaxed) as f32 * 0.001,
            max_micros: self.worst_ns.load(Relaxed) as f32 * 0.001,
            queued: self.queued.load(Relaxed),
            capacity: self.capacity.load(Relaxed),
            xruns: self.xruns.load(Relaxed),
        }
    }

    pub(crate) fn with_listen_gain(gain: f32) -> Self {
        Self {
            initial_listen: Some(gain),
            ..Self::default()
        }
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
        let frames = samples.chunks_exact(channels);
        let len = frames.len() as f32;
        for (i, frame) in frames.enumerate() {
            self.block[self.filled] = [route.read(frame, (i + 1) as f32 / len); 2];
            self.filled += 1;
            if self.filled == self.block.len() {
                self.filled = 0;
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
                    .after_with_trim(&mut self.block, self.listen, listen);
                self.listen = listen;
                crate::dsp::ramp(&mut self.block, self.master, gain);
                self.master = gain;
                meter(&ctl.output, self.block.as_flattened());
                self.engine.protect(&mut self.block);
                if self.tx.push_entire_slice(&self.block).is_err() {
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
}

impl Output {
    fn play(&mut self, data: &mut [f32], channels: usize, route: Route, ctl: &Controls) {
        data.fill(0.);
        if self.rx.slots() < data.len() / channels {
            if self.running {
                ctl.xruns.fetch_add(1, Relaxed);
            }
            self.running = false;
            return;
        }
        self.running = true;
        let frames = data.chunks_exact_mut(channels);
        let len = frames.len() as f32;
        for (i, frame) in frames.enumerate() {
            let sample = self.rx.pop().unwrap_or_default();
            route.write(frame, sample, (i + 1) as f32 / len);
        }
    }
}

struct Status {
    channel: AtomicUsize,
    failed: AtomicBool,
}

impl Status {
    fn new(channel: usize) -> Self {
        Self {
            channel: AtomicUsize::new(channel),
            failed: AtomicBool::new(false),
        }
    }

    fn errors(self: &Arc<Self>, ctl: &Arc<Controls>) -> impl FnMut(cpal::Error) + Send + 'static {
        let status = self.clone();
        let ctl = ctl.clone();
        move |e| match e.kind() {
            cpal::ErrorKind::Xrun => {
                ctl.xruns.fetch_add(1, Relaxed);
            }
            cpal::ErrorKind::RealtimeDenied => {}
            _ => status.failed.store(true, Relaxed),
        }
    }

    // Only the control thread waits. Audio callbacks never block.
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

struct LiveStream {
    _stream: Stream,
    status: Arc<Status>,
}

struct Setup {
    rate: u32,
    size: usize,
    input: Slot<Input>,
    output: Slot<Output>,
    controls: Arc<Controls>,
}

impl Setup {
    fn config(&self, channels: usize) -> StreamConfig {
        StreamConfig {
            channels: channels as u16,
            sample_rate: self.rate,
            buffer_size: BufferSize::Fixed(self.size as u32),
        }
    }

    fn open_input(&self, device: &Endpoint, channel: usize) -> Result<LiveStream> {
        let channels = device.channels;
        let mut cb = Callback::new(&self.input, channel);
        let status = cb.status.clone();
        let ctl = self.controls.clone();
        let stream = device.device.build_input_stream(
            self.config(channels),
            move |data: &[f32], _| {
                cb.run(|source, route| source.feed(data, channels, route, &ctl));
            },
            status.errors(&self.controls),
            None,
        )?;
        stream.play()?;
        Ok(LiveStream {
            _stream: stream,
            status,
        })
    }

    fn open_output(&self, device: &Endpoint, first: usize) -> Result<LiveStream> {
        let channels = device.channels;
        let mut cb = Callback::new(&self.output, first);
        let status = cb.status.clone();
        let ctl = self.controls.clone();
        let stream = device.device.build_output_stream(
            self.config(channels),
            move |data: &mut [f32], _| {
                if !cb.run(|sink, route| sink.play(data, channels, route, &ctl)) {
                    data.fill(0.);
                }
            },
            status.errors(&self.controls),
            None,
        )?;
        stream.play()?;
        Ok(LiveStream {
            _stream: stream,
            status,
        })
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
    pub fn controls(&self) -> &Controls {
        &self.setup.controls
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

    pub fn switch_input(&mut self, device: &Endpoint, channel: usize) -> Result<()> {
        let next = self.setup.open_input(device, PARK)?;
        self.input.status.handoff(&next.status, channel)?;
        self.input = next;
        Ok(())
    }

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
    let Format { size, rate } = format;
    let listen = controls.initial_listen.unwrap_or(1.);
    let (controller, engine) = live::prepare_with_trim(preset, format, 1., listen)?;
    let (practice, player) = practice::pair(rate, size);
    let (tx, rx) = RingBuffer::new(size * 4);
    let setup = Setup {
        rate,
        size,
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
        })))),
    };
    let output = setup.open_output(output, first)?;
    let input = setup.open_input(input, channel)?;
    Ok(Monitor {
        input,
        output,
        setup,
        controller,
        practice,
    })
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
            Output { rx, running: false },
        )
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
        assert!(data.iter().all(|&x| x == 0.));
    }
}
