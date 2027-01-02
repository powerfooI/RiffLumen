//! Practice transport. Re-amping replaces the instrument before the graph;
//! a backing track and metronome are mixed after the recording tap.
pub mod looper;
pub mod loudness;
#[cfg(feature = "media")]
mod media;
#[cfg(feature = "media")]
pub use media::TrackInfo;
pub mod mixdown;
pub mod record;
mod stream;
mod stretch;
mod tuner;
const MAX_FRAMES: usize = 48_000 * 60 * 20;
use crate::{wav, Frame, Result};
use crossbeam_utils::atomic::AtomicCell;
use rtrb::{Consumer, Producer, RingBuffer};
use std::{
    path::Path,
    sync::{
        atomic::{
            AtomicBool, AtomicI8, AtomicU32, AtomicU8,
            Ordering::{Acquire, Relaxed, Release},
        },
        Arc,
    },
};
pub use tuner::{Note, Tuner};

#[derive(Clone, Copy, Debug)]
#[repr(C, align(8))]
pub struct Mix {
    pub bpm: u16,
    pub beats: u8,
    pub click: u8,
    pub track: u8,
    pub speed: u8,
    pub repeat: bool,
    pub tuner: bool,
}
impl Default for Mix {
    fn default() -> Self {
        Self {
            bpm: 100,
            beats: 4,
            click: 0,
            track: 55,
            speed: 100,
            repeat: false,
            tuner: false,
        }
    }
}
const _: () = assert!(AtomicCell::<Mix>::is_lock_free());

#[derive(Clone)]
pub struct Track {
    samples: Arc<stream::Samples>,
    len: usize,
    peaks: Arc<[f32]>,
    rate: u32,
    reamp: bool,
}
impl Track {
    #[cfg(feature = "audio-devices")]
    pub(crate) fn channel_check(rate: u32, stereo: bool) -> Result<Self> {
        let mut decoder = stream::Decoder::default();
        // Hann-shaped bursts separated by silence, with a short lead-in for startup.
        let span = rate / 2;
        for i in 0..span * if stereo { 2 } else { 1 } {
            let phase = (i % span) as f32 / span as f32;
            let window = ((phase - 0.15) / 0.65).clamp(0., 1.);
            let value = 0.015
                * (std::f32::consts::PI * window).sin().powi(2)
                * (std::f32::consts::TAU * 220. * phase).sin();
            decoder.push(if !stereo {
                [value; 2]
            } else if i < span {
                [value, 0.]
            } else {
                [0., value]
            })?;
        }
        decoder.finish(rate, false)
    }

    pub fn load(path: &Path, reamp: bool) -> Result<Self> {
        #[cfg(feature = "media")]
        if !path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            return media::decode(path, reamp);
        }
        let mut wav = hound::WavReader::open(path)?;
        let spec = wav.spec();
        if !matches!(spec.channels, 1 | 2)
            || !(8000..=192000).contains(&spec.sample_rate)
            || wav.duration() == 0
            || wav.duration() as usize > MAX_FRAMES
        {
            return Err("Expected mono/stereo WAV, up to 57.6 million frames".into());
        }
        let mut samples = stream::Decoder::default();
        let mut src = wav::samples(&mut wav);
        while let Some(v) = src.next() {
            let l = v?;
            let r = if spec.channels == 2 {
                src.next().ok_or("Truncated WAV")??
            } else {
                l
            };
            if !(l.is_finite() && r.is_finite()) {
                return Err("Invalid WAV".into());
            }
            samples.push([l, r])?;
        }
        samples.finish(spec.sample_rate, reamp)
    }

    #[cfg(test)]
    fn from_samples(samples: Vec<Frame>, rate: u32, reamp: bool) -> Self {
        let mut decoder = stream::Decoder::default();
        for frame in samples {
            decoder.push(frame).unwrap();
        }
        decoder.finish(rate, reamp).unwrap()
    }

    /// Peak amplitude of consecutive time slices, combining both channels.
    pub fn waveform(&self) -> &[f32] {
        &self.peaks
    }
    /// Share the decoded envelope with a renderer without copying it per frame.
    pub fn shared_waveform(&self) -> Arc<[f32]> {
        self.peaks.clone()
    }
    pub fn duration(&self) -> f32 {
        self.len as f32 / self.rate as f32
    }
}

#[repr(align(8))]
#[derive(Default, Copy, Clone)]
struct Region([u32; 2]);

#[derive(Default)]
struct Shared {
    mix: AtomicCell<Mix>,
    semitones: AtomicI8,
    new_track: AtomicCell<Option<Box<Playback>>>,
    playing: AtomicBool,
    read_failed: AtomicBool,
    cursor: AtomicU32,
    passes: AtomicU32,
    beat: AtomicU8,
    drums: AtomicU8,
    seek: AtomicU32,
    region: AtomicCell<Region>,
}
const _: () = assert!(AtomicCell::<Region>::is_lock_free());

enum Playback {
    File {
        track: Track,
        stream: Option<stream::Stream>,
    },
    Take(mixdown::LiveMix),
    Empty,
}

pub struct Practice {
    state: Arc<Shared>,
    old: Consumer<Box<Playback>>,
    reader: Option<std::thread::Thread>,
    pub tuner: Tuner,
    pub recorder: record::Recorder,
    pub looper: looper::Looper,
}
pub struct Player {
    state: Arc<Shared>,
    retired: Producer<Box<Playback>>,
    track: Option<Box<Playback>>,
    pos: f64,
    region_origin: usize,
    tap: tuner::Tap,
    capture: record::Capture,
    clock: Click,
    looper: looper::Transport,
    bars: Vec<bool>,
    stretch: stretch::Stretch,
    dry: Vec<Frame>,
    backing: Vec<Frame>,
    rhythm: Vec<Frame>,
    rate: u32,
}
pub fn pair(rate: u32, size: usize) -> (Practice, Player) {
    let state = Arc::new(Shared::default());
    let (retired, old) = RingBuffer::new(2);
    let (recorder, capture) = record::pair(rate);
    let (looper, transport) = looper::pair(rate);
    let (tuner, tap) = tuner::pair(rate);
    (
        Practice {
            state: state.clone(),
            old,
            reader: None,
            tuner,
            recorder,
            looper,
        },
        Player {
            state,
            retired,
            track: None,
            pos: 0.,
            region_origin: 0,
            tap,
            capture,
            clock: Click::default(),
            looper: transport,
            bars: vec![false; size],
            stretch: stretch::Stretch::new(rate),
            rate,
            dry: vec![[0.; 2]; size],
            backing: vec![[0.; 2]; size],
            rhythm: vec![[0.; 2]; size],
        },
    )
}
impl Practice {
    /// Zero disables accompaniment. Patterns share the metronome clock.
    pub fn drums(&self, pattern: u8) {
        self.state.drums.store(pattern.min(3), Relaxed);
    }
    pub fn transpose(&self, semitones: i8) {
        self.state
            .semitones
            .store(semitones.clamp(-12, 12), Relaxed);
    }
    pub fn update(&self, mix: Mix) {
        self.state.mix.store(mix);
    }
    /// Completed repeats on this player. Seeking and cueing never count.
    pub fn loop_passes(&self) -> u32 {
        self.state.passes.load(Relaxed)
    }
    pub fn playing(&self) -> bool {
        self.state.playing.load(Acquire)
    }
    pub fn play(&self, value: bool) {
        self.state.playing.store(value, Release);
        if let Some(reader) = &self.reader {
            reader.unpark();
        }
    }
    /// One-based beat within the bar. Zero means the click is stopped.
    pub fn beat(&self) -> u8 {
        self.state.beat.load(Relaxed)
    }
    pub fn position(&self) -> f32 {
        // Accumulate successive seek commands even between audio callbacks.
        match self.state.seek.load(Acquire) {
            0 => f32::from_bits(self.state.cursor.load(Relaxed)),
            request => f32::from_bits(request - 1),
        }
    }
    pub fn seek(&self, seconds: f32) {
        self.state
            .seek
            .store(seconds.max(0.).to_bits() + 1, Release);
    }
    pub fn region(&self, start: f32, end: f32) {
        self.state
            .region
            .store(Region([start.max(0.).to_bits(), end.max(0.).to_bits()]));
    }
    /// Prepare read-ahead before disturbing the currently loaded track.
    pub fn load(&mut self, track: Track) -> Result<()> {
        let (stream, reader) = match track.samples.as_ref() {
            stream::Samples::Memory(_) => (None, None),
            stream::Samples::Disk(_) => {
                let (stream, reader) =
                    stream::Stream::new(track.samples.clone(), track.len, &self.state)?;
                (Some(stream), Some(reader))
            }
        };
        self.collect();
        self.play(false);
        self.reader = reader;
        self.region(0., 0.);
        self.seek(0.);
        self.state
            .new_track
            .store(Some(Box::new(Playback::File { track, stream })));
        Ok(())
    }
    pub fn load_mix(&mut self, source: Option<mixdown::LiveMix>) {
        self.collect();
        self.play(false);
        self.reader = None;
        self.state.seek.store(0, Release);
        self.state.new_track.store(Some(Box::new(
            source.map_or(Playback::Empty, Playback::Take),
        )));
    }
    pub fn take_read_error(&self) -> bool {
        self.state.read_failed.swap(false, Acquire)
    }
    pub fn collect(&mut self) {
        while self.old.pop().is_ok() {}
    }
}
impl Player {
    pub fn before(&mut self, block: &mut [Frame]) {
        let mix = self.state.mix.load();
        if mix.tuner {
            self.tap.feed(block);
        }
        self.render_track(block, mix);
        let sync = self.looper.begin();
        self.rhythm.fill([0.; 2]);
        self.clock.add(
            &mut self.rhythm,
            self.rate,
            mix,
            self.state.drums.load(Relaxed),
            sync,
            &mut self.bars,
        );
        self.dry.copy_from_slice(block);
        self.looper.mix(block, &self.bars, false);
    }

    /// Direct playback has no instrument, click, looper or recording tap.
    #[cfg(feature = "audio-devices")]
    pub(crate) fn preview(&mut self, block: &mut [Frame]) {
        self.render_track(block, self.state.mix.load());
        block.copy_from_slice(&self.backing[..block.len()]);
    }

    fn render_track(&mut self, block: &mut [Frame], mix: Mix) {
        self.backing.fill([0.; 2]);
        if self.retired.slots() > 0 {
            if let Some(track) = self.state.new_track.take() {
                if let Some(old) = self.track.replace(track) {
                    let _ = self.retired.push(old);
                }
                self.pos = 0.;
                self.stretch.reset();
            }
        }
        if let Some(Playback::Take(source)) = self.track.as_deref_mut() {
            if self.state.playing.load(Acquire) {
                let result = source.render(&mut self.backing[..block.len()], self.rate);
                self.state.cursor.store(source.seconds().to_bits(), Relaxed);
                if result.is_err() {
                    self.state.read_failed.store(true, Release);
                }
                if result != Ok(true) {
                    self.state.playing.store(false, Release);
                }
            }
            return;
        }
        if let Some(Playback::File { track, stream }) = self.track.as_deref_mut() {
            let fs = track.rate as f64;
            let len = track.len;
            // The public f32 duration can round down to just before the last
            // frame. Seeking to the right edge must still land exactly at EOF.
            let frame_at = |bits| {
                let seconds = f32::from_bits(bits);
                if seconds >= track.duration() {
                    len as f64
                } else {
                    seconds as f64 * fs
                }
            };
            let request = self.state.seek.swap(0, Acquire);
            if request != 0 {
                self.stretch.reset();
                self.pos = frame_at(request - 1);
            }
            let [a, b] = self.state.region.load().0.map(frame_at);
            let start = if a < b { a } else { 0. };
            let end = if b > a { b } else { len as f64 };
            let lo = start as usize;
            let hi = end.ceil() as usize;
            if self.region_origin != lo {
                // Grain positions are relative to the region, not the file.
                self.stretch.reset();
                self.region_origin = lo;
            }
            if self.state.playing.load(Acquire) {
                let speed = fs / self.rate as f64 * mix.speed.clamp(25, 200) as f64 * 0.01;
                let shift = self.state.semitones.load(Relaxed);
                let pitch = fs / self.rate as f64 * 2_f64.powf(shift as f64 / 12.);
                let direct = shift == 0 && mix.speed == 100;
                if self.pos >= end || self.pos < start {
                    self.stretch.reset();
                    self.pos = start;
                }
                let mut i = 0;
                while i < block.len() {
                    if self.pos >= end {
                        if !mix.repeat {
                            break;
                        }
                        self.pos = start + (self.pos - start) % (end - start);
                        self.stretch.reset();
                    }
                    let (region, limit) = if let Some(stream) = stream {
                        let pos = self.pos as usize;
                        let Some(window) = stream.window(pos, lo, hi, mix.repeat) else {
                            // A cold seek may need a disk read. Hold source time
                            // and never leak live input into the dry take.
                            if track.reamp {
                                block[i..].fill([0.; 2]);
                            }
                            if stream.failed() {
                                self.state.playing.store(false, Release);
                                self.state.read_failed.store(true, Release);
                            }
                            break;
                        };
                        (window, end.min(stream::next_boundary(pos) as f64))
                    } else {
                        let stream::Samples::Memory(data) = track.samples.as_ref() else {
                            unreachable!()
                        };
                        (
                            stream::Window {
                                data,
                                base: 0,
                                start: lo,
                                len: hi - lo,
                            },
                            end,
                        )
                    };
                    while i < block.len() && self.pos < limit {
                        let pair =
                            self.stretch
                                .next(&region, self.pos - start.floor(), pitch, direct);
                        if track.reamp {
                            block[i] = pair;
                        } else {
                            self.backing[i] = pair.map(|v| v * mix.track as f32 * 0.01);
                        }
                        self.pos += speed;
                        i += 1;
                    }
                    // Count here so a pass ending exactly on the block boundary
                    // is observed even if the next callback starts with a seek.
                    if mix.repeat && self.pos >= end {
                        self.state.passes.fetch_add(1, Relaxed);
                    }
                }
                if !mix.repeat && self.pos >= end {
                    self.state.playing.store(false, Release);
                    self.stretch.reset();
                    self.pos = start;
                }
            }
            self.state
                .cursor
                .store(((self.pos / fs) as f32).to_bits(), Relaxed);
        }
    }
    pub fn dry(&self) -> &[Frame] {
        &self.dry
    }
    pub fn after(&mut self, block: &mut [Frame]) {
        self.after_with_trim(block, 1., 1.);
    }

    pub(crate) fn after_with_trim(&mut self, block: &mut [Frame], from: f32, to: f32) {
        self.after_monitored(block, from, to, |_| {});
    }
    pub(crate) fn after_monitored(
        &mut self,
        block: &mut [Frame],
        from: f32,
        to: f32,
        filter: impl FnOnce(&mut [Frame]),
    ) {
        self.looper.mix(block, &self.bars, true);
        self.looper.publish();
        self.capture
            .send(&self.dry, block, &self.backing, &self.rhythm);
        filter(block);
        if from == to {
            crate::dsp::ramp(block, from, to);
        } else {
            // The raw racks crossfade linearly. Interpolate inverse gains so
            // matched copies stay level instead of peaking midway through.
            // Both endpoints are strictly positive (monitor trim is -60..0 dB).
            let step = 1. / block.len() as f32;
            for (i, frame) in block.iter_mut().enumerate() {
                let t = (i + 1) as f32 * step;
                let gain = (from * to) / (to * (1. - t) + from * t);
                frame[0] *= gain;
                frame[1] *= gain;
            }
        }
        self.state.beat.store(
            if self.clock.running {
                self.clock.beat + 1
            } else {
                0
            },
            Relaxed,
        );
        for ((x, y), beat) in block.iter_mut().zip(&self.backing).zip(&self.rhythm) {
            x[0] += y[0] + beat[0];
            x[1] += y[1] + beat[1];
        }
    }
}

#[derive(Default)]
struct Click {
    phase: u64,
    noise: u32,
    age: u32,
    beat: u8,
    running: bool,
}
/// Kick, snare and hi-hat eighth-note masks, least significant bit first.
/// The clock repeats this pattern until the start of the next bar.
pub fn drum_pattern(pattern: u8) -> [u8; 3] {
    match pattern {
        1 => [0x11, 0x44, 0xff],
        2 => [0x55, 0x44, 0xaa],
        3 => [0x29, 0x44, 0xb7],
        _ => [0; 3],
    }
}

impl Click {
    // Each mask is one bar of eighth notes, LSB first. Oscillators and
    // seeded noise keep the backing self-contained and repeatable.
    fn drums(&mut self, pattern: u8, eighth: u8, t: f32) -> f32 {
        let [kick, snare, hats] = drum_pattern(pattern);
        let hit = 1 << (eighth % 8);
        self.noise = self.noise.wrapping_mul(1664525).wrapping_add(1013904223);
        let noise = self.noise as i32 as f32 / 2147483648.;
        let mut out = 0.;
        if kick & hit != 0 {
            let phase = std::f32::consts::TAU * (54. * t + 2.5 * (1. - (-40. * t).exp()));
            out += 0.22 * phase.sin() * (-28. * t).exp();
        }
        if snare & hit != 0 {
            out +=
                (0.13 * noise + 0.06 * (std::f32::consts::TAU * 185. * t).sin()) * (-35. * t).exp()
        }
        if hats & hit != 0 {
            out += 0.055 * noise * (-120. * t).exp()
        }
        out
    }
    fn add(
        &mut self,
        block: &mut [Frame],
        rate: u32,
        mix: Mix,
        drums: u8,
        sync: bool,
        bars: &mut [bool],
    ) {
        bars.fill(false);
        if mix.click == 0 && drums == 0 && !sync {
            self.running = false;
            return;
        }
        if !self.running {
            self.phase = 0;
            self.age = 0;
            self.beat = 0;
            self.running = true;
        }
        self.beat %= mix.beats.clamp(1, 16);
        let step = u64::from(mix.bpm.clamp(30, 300));
        let period = 60 * u64::from(rate);
        for (x, bar) in block.iter_mut().zip(bars) {
            *bar = self.age == 0 && self.beat == 0;
            if drums > 0 {
                let half = period / 2;
                let eighth = self.beat * 2 + u8::from(self.phase >= half);
                let t = (self.phase % half) as f32 / (step as f32 * rate as f32);
                let level = self.drums(drums, eighth, t);
                x[0] += level;
                x[1] += level;
            }
            if mix.click > 0 && self.age < rate / 20 {
                let t = self.age as f32 / rate as f32;
                let freq = if self.beat == 0 { 1760. } else { 1174.66 };
                let v = (std::f32::consts::TAU * t * freq).sin()
                    * (-130. * t).exp()
                    * mix.click as f32
                    * 0.005;
                x[0] += v;
                x[1] += v;
            }
            self.phase += step;
            self.age += 1;
            if self.phase >= period {
                self.age = 0;
                self.phase -= period;
                self.beat = (self.beat + 1) % mix.beats.clamp(1, 16);
            }
        }
    }
}
