//! Fixed-block stereo DSP. Only preparation and file export perform I/O.
//! Distinct lanes own their history; no processor points back into an editor.
mod automation;
mod capture;
mod level;
pub mod locks;
mod neural;
pub(crate) mod oversampling;
pub mod peq;
pub(crate) mod rig;
mod router;
mod studio;
mod time;

use crate::{
    cabinet::impulse,
    cabinet::Cabinet,
    crunch::Crunch,
    preset::{Kind, Pedal, Preset, MAX_PARAMS, MAX_PEDALS},
    strike::Amp,
    Result,
};
use level::Dynamics;
pub(crate) use level::OutputLimiter;

pub type Frame = [f32; 2];
pub fn db(value: f32) -> f32 {
    10_f32.powf(value * 0.05)
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Format {
    pub rate: u32,
    pub size: usize,
}
impl Format {
    pub fn validate(self) -> Result<()> {
        if !matches!(self.size, 64 | 128 | 256 | 512) || !(32_000..=192_000).contains(&self.rate) {
            return Err("Use 64, 128, 256 or 512 frames and 32–192 kHz".into());
        }
        Ok(())
    }
}
// A mono guitar input remains bit-identical on both channels until a
// stereo effect or source separates them. While linked, only advance the
// left state. Fork it before the first differing block, then keep both
// histories independent even if subsequent blocks contain identical input.
struct DrivePair<T> {
    left: T,
    right: T,
    linked: bool,
}

impl<T: Clone> DrivePair<T> {
    fn new(left: T) -> Self {
        Self {
            right: left.clone(),
            left,
            linked: true,
        }
    }

    fn process(&mut self, data: &mut [Frame], tick: impl Fn(&mut T, f32) -> f32) {
        if self.linked {
            if data.iter().all(|[l, r]| l.to_bits() == r.to_bits()) {
                for x in data {
                    *x = [tick(&mut self.left, x[0]); 2];
                }
                return;
            }
            self.right.clone_from(&self.left);
            self.linked = false;
        }
        for [l, r] in data {
            *l = tick(&mut self.left, *l);
            *r = tick(&mut self.right, *r);
        }
    }
}

enum Processor {
    CustomGate(rig::Gate),
    Green(rig::Green),
    Head(Box<rig::Head>),
    Studio(Box<studio::Head>),
    Dual(time::Dual),
    Stereo(time::Stereo),
    Voices(time::Voices),
    Envelope(rig::Envelope),
    Concert(Box<time::Hall>),
    Classic(Crunch),
    British(Box<Amp>),
    Neural(neural::Engine, Option<Box<capture::Controls>>),
    Cabinet(Box<Cabinet>, rig::CabFilter),
    Drive(level::Drive),
    Filter(Box<level::Equalizer>),
    Peq(Box<peq::Processor>),
    Dynamics(Dynamics),
    Delay(time::Delay),
    Reverb(time::Room),
    Mod(time::Modulator),
    Level,
}
struct Unit {
    kind: Kind,
    processor: Processor,
    values: [f32; MAX_PARAMS],
    on: bool,
    mix: f32,
    motion: automation::Motion,
    pick_response: bool,
    ir_tail: usize,
}

fn values(p: &Pedal) -> [i16; MAX_PARAMS] {
    let mut out = [0; MAX_PARAMS];
    out[..p.values.len()].copy_from_slice(&p.values);
    out
}
impl Unit {
    fn prepare(p: &Pedal, format: Format) -> Result<Self> {
        let Format { rate, size } = format;
        use Kind::*;
        let mut ir_tail = 0;
        let processor = match p.kind {
            CustomGate => Processor::CustomGate(rig::Gate::default()),
            GreenDrive | Brit2204 if p.capture.is_some() => {
                let path = p.file.as_ref().ok_or("Missing measured stage")?;
                Processor::Neural(
                    neural::Engine::load(path, rate, 0)?,
                    Some(Box::new(capture::Controls::new(rate, p))),
                )
            }
            GreenDrive => Processor::Green(rig::Green::new(rate, p.pick_response)),
            Stack if p.values[6] == crate::preset::BRIT_STUDIO => {
                Processor::Studio(Box::new(studio::Head::new(rate, p.pick_response)))
            }
            Brit2204 | Stack => Processor::Head(Box::new(rig::Head::new(rate, p.pick_response))),
            StereoDelay => Processor::Stereo(time::Stereo::new(rate)),
            Voices => Processor::Voices(time::Voices::new(rate)),
            Swell | Sweep => Processor::Envelope(rig::Envelope::default()),
            DualDelay => Processor::Dual(time::Dual::new(rate)),
            Concert => Processor::Concert(Box::new(time::Hall::new(rate))),
            Crunch => Processor::Classic(crate::crunch::Crunch::new(rate)),
            Strike => Processor::British(Box::new(Amp::new(rate))),
            Nam => {
                let path = p.file.as_ref().ok_or("Missing NAM")?;
                Processor::Neural(neural::Engine::load(path, rate, p.values[2])?, None)
            }
            Ir | V30 | Speaker => {
                let ir = if p.capture.is_some() {
                    impulse(
                        p.file.as_ref().ok_or("Missing measured cabinet")?,
                        rate,
                        0,
                        false,
                    )?
                } else if p.kind == V30 {
                    vec![rig::v30(rate)]
                } else if p.kind == Speaker {
                    vec![rig::speaker(rate, &p.values)]
                } else {
                    impulse(
                        p.file.as_ref().ok_or("Missing IR")?,
                        rate,
                        p.values[1],
                        p.values[2] != 0,
                    )?
                };
                ir_tail = ir[0].len() - 1;
                Processor::Cabinet(Box::new(Cabinet::new(&ir, size)), rig::CabFilter::default())
            }
            Gain | Pan | Volume => Processor::Level,
            Overdrive | Distortion => Processor::Drive(level::Drive::new(rate)),
            Peq => {
                let mut eq = peq::Processor::default();
                eq.voicing = p.voicing;
                Processor::Peq(Box::new(eq))
            }
            Tilt | Eq | Peak | Wah | MagicWah => {
                Processor::Filter(Box::new(level::Equalizer::new(rate)))
            }
            Compressor | Gate | Limiter => Processor::Dynamics(Dynamics::new(rate)),
            Echo | Delay | Tape | Doubler => Processor::Delay(time::Delay::new(rate, p.kind)),
            Chorus | Flanger | Phaser | Tremolo | Pitch => {
                Processor::Mod(time::Modulator::new(rate))
            }
            Reverb => Processor::Reverb(time::Room::new(rate)),
        };
        let values = values(p).map(f32::from);
        Ok(Self {
            kind: p.kind,
            processor,
            values,
            on: p.enabled,
            mix: u8::from(p.enabled) as f32,
            motion: automation::Motion::new(values),
            pick_response: p.pick_response,
            ir_tail,
        })
    }
    fn has_trail(&self) -> bool {
        self.on && self.kind.has_trail()
    }
    fn tail(&self, rate: usize) -> usize {
        if !self.on {
            return 0;
        }
        let [time, feedback, ..] = self.values;
        match self.kind {
            Kind::DualDelay => time::Dual::tail(rate, &self.values),
            Kind::StereoDelay => time::Stereo::tail(rate, &self.values),
            Kind::Concert => time::Hall::tail(rate, &self.values),
            Kind::Echo => rate * 6 / 10,
            Kind::Delay | Kind::Tape => {
                let repeats = if feedback <= 0. {
                    1.
                } else {
                    1. + (0.001_f32.ln() / (feedback * 0.01).ln()).ceil()
                };
                (time * repeats * rate as f32 / 1000.) as usize
            }
            Kind::Reverb => {
                ((0.044 * 0.001_f32.ln() / (0.51 + 0.0045 * time).ln()).ceil() * rate as f32)
                    as usize
            }
            Kind::Chorus | Kind::Pitch | Kind::Voices | Kind::Flanger | Kind::Doubler => rate / 16,
            _ => self.ir_tail,
        }
    }
    fn reset(&mut self, rate: u32) {
        match &mut self.processor {
            Processor::CustomGate(f) => *f = rig::Gate::default(),
            Processor::Green(f) => *f = rig::Green::new(rate, self.pick_response),
            Processor::Head(f) => **f = rig::Head::new(rate, self.pick_response),
            Processor::Studio(f) => **f = studio::Head::new(rate, self.pick_response),
            Processor::Dual(f) => f.reset(),
            Processor::Stereo(f) => f.reset(),
            Processor::Voices(f) => f.reset(),
            Processor::Envelope(f) => *f = rig::Envelope::default(),
            Processor::Concert(f) => f.reset(),
            Processor::Classic(amp) => *amp = Crunch::new(rate),
            Processor::British(amp) => **amp = Amp::new(rate),
            Processor::Neural(amp, controls) => {
                amp.reset();
                if let Some(c) = controls {
                    c.reset(rate);
                }
            }
            Processor::Cabinet(cabs, filter) => {
                *filter = rig::CabFilter::default();
                cabs.reset();
            }
            Processor::Drive(f) => *f = level::Drive::new(rate),
            Processor::Peq(f) => f.reset(),
            Processor::Filter(f) => **f = level::Equalizer::new(rate),
            Processor::Dynamics(f) => *f = Dynamics::new(rate),
            Processor::Delay(f) => f.reset(),
            Processor::Reverb(f) => f.reset(),
            Processor::Mod(f) => f.reset(),
            Processor::Level => {}
        }
        self.motion = automation::Motion::new(self.values);
    }
    fn update(&mut self, values: automation::Values, rate: u32) {
        if self.values != values {
            self.values = values;
            self.motion.start(self.kind, &values, rate);
        }
    }
    fn run(&mut self, data: &mut [Frame], tmp: &mut Scratch, valid: usize, rate: f32) {
        if !self.on && self.mix == 0. {
            return;
        }
        let target = u8::from(self.on) as f32;
        if target != self.mix {
            tmp.dry.copy_from_slice(data);
        }
        // Convolvers and neural networks must always see a full block.
        // Only the gain and tone controls surrounding them are subdivided.
        match &mut self.processor {
            Processor::Classic(_) | Processor::British(_) | Processor::Neural(..) => {
                let n = self.motion.left.min(data.len());
                let from = self.motion.current;
                self.motion.advance(&self.values, n);
                let to = &self.motion.current;
                let gains = |v: &automation::Values| {
                    if let Processor::Neural(_, Some(c)) = &self.processor {
                        return c.gains(v);
                    }
                    let drive = db(v[0]);
                    let trim = db(v[1]);
                    let level = if self.kind == Kind::Nam {
                        trim
                    } else {
                        trim * drive.sqrt().recip().clamp(1., 5.)
                    };
                    (drive, level)
                };
                let (start, first) = gains(&from);
                let (drive, last) = gains(to);
                for (i, (out, x)) in tmp.mono.iter_mut().zip(data.iter()).enumerate() {
                    let gain = if i < n {
                        start + (drive - start) * ((i + 1) as f32 / n as f32)
                    } else {
                        drive
                    };
                    *out = (x[0] + x[1]) * 0.5 * gain;
                }
                match &mut self.processor {
                    Processor::Classic(amp) => amp.process(&mut tmp.mono),
                    Processor::British(amp) => amp.process(&mut tmp.mono),
                    Processor::Neural(amp, controls) => {
                        if let Some(c) = controls {
                            c.pick(&mut tmp.mono, data);
                        }
                        // A delay, reverb or IR may precede this model. Include
                        // upstream tails but avoid exciting a DC-biased model
                        // once the whole upstream path has fallen silent.
                        let end = if valid == tmp.mono.len() {
                            valid
                        } else {
                            tmp.mono[valid..]
                                .iter()
                                .rposition(|&v| v != 0.)
                                .map_or(valid, |i| valid + i + 1)
                        };
                        if end > 0 {
                            amp.process_buffer(&mut tmp.mono[..end]);
                        }
                        if let Some(c) = controls {
                            c.tone(&mut tmp.mono, rate, &from, to, n);
                        }
                    }
                    _ => unreachable!(),
                }
                for (i, (x, s)) in data.iter_mut().zip(&tmp.mono).enumerate() {
                    let gain = if i < n {
                        first + (last - first) * ((i + 1) as f32 / n as f32)
                    } else {
                        last
                    };
                    *x = [s * gain; 2];
                }
            }
            _ => {
                if let Processor::Cabinet(cabs, _) = &mut self.processor {
                    cabs.process(data, 1.);
                }
                let len = data.len();
                let mut rest = &mut *data;
                if self.motion.left > 0 {
                    // Retune nonlinear stages at control rate only during edits.
                    // Level and pan interpolate every sample between updates.
                    let step = (rate as usize / 12000).max(1);
                    while self.motion.left > 0 && !rest.is_empty() {
                        let n = step.min(rest.len()).min(self.motion.left);
                        let offset = len - rest.len();
                        let (part, next) = rest.split_at_mut(n);
                        let from = self.motion.current;
                        self.motion.advance(&self.values, n);
                        self.controls(part, rate, &from, time::Span { offset, len });
                        rest = next;
                    }
                }
                if !rest.is_empty() {
                    let from = self.motion.current;
                    self.controls(
                        rest,
                        rate,
                        &from,
                        time::Span {
                            offset: len - rest.len(),
                            len,
                        },
                    );
                }
            }
        }
        if target != self.mix {
            crossfade(&tmp.dry, data, self.mix, target);
            self.mix = target;
        }
    }
    fn controls(
        &mut self,
        data: &mut [Frame],
        rate: f32,
        from: &automation::Values,
        span: time::Span,
    ) {
        let values = &self.motion.current;
        let [a, b, c, ..] = *values;
        let p = [a, b, c];
        match &mut self.processor {
            Processor::CustomGate(f) => f.run(data, rate, p),
            Processor::Green(f) => f.run(data, rate, p),
            Processor::Head(f) => f.run(data, rate, values),
            Processor::Studio(f) => f.run(data, values),
            Processor::Dual(f) => f.run(data, rate, values, span),
            Processor::Stereo(f) => f.run(data, rate, values, span),
            Processor::Voices(f) => f.run(data, rate, values),
            Processor::Envelope(f) => f.run(data, rate, values, self.kind == Kind::Swell),
            Processor::Concert(f) => f.run(data, rate, values, span),
            Processor::Cabinet(_, filter) => {
                automation::stereo(
                    data,
                    automation::gains(self.kind, from),
                    automation::gains(self.kind, values),
                );
                if matches!(self.kind, Kind::V30 | Kind::Speaker) {
                    filter.run(data, rate, p);
                }
            }
            Processor::Level => automation::stereo(
                data,
                automation::gains(self.kind, from),
                automation::gains(self.kind, values),
            ),
            Processor::Classic(_) | Processor::British(_) | Processor::Neural(..) => unreachable!(),
            Processor::Drive(f) => f.run(self.kind, data, rate, p),
            Processor::Filter(f) if self.kind == Kind::MagicWah => {
                let position = 50. + (values[3] - 50.) * (0.5 + p[0] * 0.01);
                f.run(
                    Kind::Wah,
                    data,
                    rate,
                    [position.clamp(0., 100.), 8. + p[1] * 0.3, 100.],
                );
                let gain = p[2] * 0.02;
                ramp(data, gain, gain);
            }
            Processor::Peq(f) => f.run(data, rate, values),
            Processor::Filter(f) => f.run(self.kind, data, rate, p),
            Processor::Dynamics(f) => f.run(self.kind, data, p),
            Processor::Delay(f) => f.run(self.kind, data, rate, p, span),
            Processor::Reverb(f) => f.run(data, rate, p),
            Processor::Mod(f) => f.run(self.kind, data, rate, p),
        }
    }
}

pub(crate) fn crossfade(old: &[Frame], new: &mut [Frame], from: f32, to: f32) {
    let step = (to - from) / new.len() as f32;
    for (i, (a, b)) in old.iter().zip(new).enumerate() {
        let t = from + (i + 1) as f32 * step;
        for c in 0..2 {
            b[c] = a[c] * (1. - t) + b[c] * t;
        }
    }
}

struct Scratch {
    mono: Vec<f32>,
    dry: Vec<Frame>,
}

/// A compact, topology-independent snapshot. Only applied to the matching graph.
pub(crate) struct Parameters {
    input: f32,
    level: f32,
    blend: f32,
    voicings: [peq::Voicing; MAX_PEDALS],
    pedals: [(bool, [i16; MAX_PARAMS]); MAX_PEDALS],
}
impl Parameters {
    pub fn new(p: &Preset) -> Self {
        let mut voicings = [peq::Voicing::default(); MAX_PEDALS];
        let mut pedals = [(false, [0; MAX_PARAMS]); MAX_PEDALS];
        for (i, (dst, x)) in pedals.iter_mut().zip(p.pedals()).enumerate() {
            voicings[i] = x.voicing;
            *dst = (x.enabled, values(x));
        }
        Self {
            input: db(p.input_db as f32),
            level: db(p.level_db as f32),
            blend: p.blend as f32 * 0.01,
            pedals,
            voicings,
        }
    }
}

/// Prepared, stateful processor. Call `process` with exactly `format.size` frames.
pub struct Rack {
    format: Format,
    paths: [Vec<Unit>; 3],
    parallel: Vec<Frame>,
    router: Option<router::Router>,
    tmp: Scratch,
    input: f32,
    level: f32,
    blend: f32,
    targets: [f32; 3],
}
impl Rack {
    pub fn prepare(preset: &Preset, format: Format) -> Result<Self> {
        format.validate()?;
        preset.validate()?;
        let mut paths: [Vec<Unit>; 3] = Default::default();
        for (dst, src) in paths.iter_mut().zip(&preset.lanes) {
            for pedal in src {
                dst.push(Unit::prepare(pedal, format)?);
            }
        }
        let size = format.size;
        let params = Parameters::new(preset);
        Ok(Self {
            format,
            paths,
            router: (!preset.lanes[1].is_empty() && !preset.routing.inactive())
                .then(|| router::Router::new(preset.routing, format.rate)),
            parallel: vec![[0.; 2]; size],
            tmp: Scratch {
                mono: vec![0.; size],
                dry: vec![[0.; 2]; size],
            },
            input: params.input,
            level: params.level,
            blend: params.blend,
            targets: [params.input, params.level, params.blend],
        })
    }
    pub fn format(&self) -> Format {
        self.format
    }
    pub fn tail(&self) -> usize {
        let [a, b, post] = self.paths.each_ref().map(|path| {
            path.iter()
                .map(|unit| unit.tail(self.format.rate as usize))
                .sum::<usize>()
        });
        let rate = self.format.rate as usize;
        let total = if let Some(router) = &self.router {
            let prefix: usize = self.paths[0]
                .iter()
                .take(router.prefix)
                .map(|fx| fx.tail(rate))
                .sum();
            a.max(prefix + b) + router.tail(rate)
        } else {
            a.max(b)
        };
        (total + post).min(rate * 60)
    }
    pub(crate) fn trail_frames(&self) -> usize {
        if self.paths.iter().flatten().any(Unit::has_trail) {
            self.tail().min(self.format.rate as usize * 8)
        } else {
            0
        }
    }

    // Fade the outgoing instrument at the send, leaving existing repeats at
    // unity. Later blocks start at that send and skip all upstream processors.
    pub(crate) fn trail(&mut self, data: &mut [Frame], first: bool) {
        let rate = self.format.rate as f32;
        let valid = if first { data.len() } else { 0 };
        let [a, b, post] = &mut self.paths;
        let lanes = a.iter().chain(b.iter()).any(Unit::has_trail);
        let count = self.router.as_ref().map_or(0, |r| r.prefix.min(a.len()));
        let (pre, a) = a.split_at_mut(count);
        let shared_tail = pre.iter().any(Unit::has_trail);
        let mut path = |units: &mut [Unit], buf: &mut [Frame], fade: bool| {
            let send = if fade {
                units
                    .iter()
                    .position(Unit::has_trail)
                    .unwrap_or(units.len())
            } else {
                0
            };
            let (pre, rest) = units.split_at_mut(send);
            if first {
                for fx in pre {
                    fx.run(buf, &mut self.tmp, valid, rate);
                }
                if fade {
                    ramp(buf, 1., 0.);
                }
            } else if fade {
                buf.fill([0.; 2]);
            }
            for fx in rest {
                fx.run(buf, &mut self.tmp, valid, rate);
            }
        };
        if first {
            ramp(data, self.input, self.input);
        }
        if first || lanes {
            if first || shared_tail {
                path(pre, data, shared_tail);
            } else {
                data.fill([0.; 2]);
            }
            if let Some(r) = &mut self.router {
                r.split(data, &mut self.parallel);
            } else if !b.is_empty() {
                self.parallel.copy_from_slice(data);
            }
            path(a, data, lanes && !shared_tail);
            if !b.is_empty() {
                path(b, &mut self.parallel, lanes && !shared_tail);
                if let Some(r) = &mut self.router {
                    r.mix(data, &mut self.parallel);
                }
                crossfade(&self.parallel, data, 1. - self.blend, 1. - self.blend);
            }
        }
        path(post, data, !lanes);
        ramp(data, self.level, self.level);
    }

    /// Clear histories without reallocating delay lines, models or FFT plans.
    pub fn reset(&mut self) {
        if let Some(r) = &mut self.router {
            r.reset();
        }
        for fx in self.paths.iter_mut().flatten() {
            fx.reset(self.format.rate);
            fx.mix = u8::from(fx.on) as f32;
        }
        [self.input, self.level, self.blend] = self.targets;
    }

    /// Host automation. A missing target is ignored and values are clamped to
    /// the same published ranges used by editors. Structural choices (NAM
    /// engine, IR length and dedup) require a new Rack. No I/O or allocation.
    pub fn set_value(&mut self, lane: usize, slot: usize, param: usize, value: i16) {
        if let Some(fx) = self.paths.get_mut(lane).and_then(|path| path.get_mut(slot)) {
            if let Some(spec) = fx
                .kind
                .parameters()
                .get(param)
                .filter(|_| fx.kind.choices(param).is_empty())
            {
                let mut to = fx.values;
                to[param] = value.clamp(spec.min, spec.max) as f32;
                fx.update(to, self.format.rate);
            }
        }
    }

    pub(crate) fn apply(&mut self, state: &Parameters) {
        self.targets = [state.input, state.level, state.blend];
        for (i, (fx, (on, p))) in self
            .paths
            .iter_mut()
            .flatten()
            .zip(state.pedals)
            .enumerate()
        {
            if let Processor::Peq(eq) = &mut fx.processor {
                eq.voicing = state.voicings[i];
            }
            fx.update(p.map(f32::from), self.format.rate);
            if on && !fx.on {
                fx.reset(self.format.rate);
            }
            fx.on = on;
        }
    }
    pub fn process(&mut self, block: &mut [Frame]) {
        self.process_valid(block, block.len());
    }
    pub(crate) fn process_valid(&mut self, block: &mut [Frame], valid: usize) {
        self.process_tapped(block, valid, None);
    }
    pub(crate) fn process_tapped(
        &mut self,
        block: &mut [Frame],
        valid: usize,
        mut tap: Option<&mut crate::spectrum::Tap>,
    ) {
        assert_eq!(block.len(), self.format.size);
        let mut index = 0;
        let mut run =
            |unit: &mut Unit, data: &mut [Frame], tmp: &mut Scratch, valid: usize, rate: f32| {
                let selected = tap
                    .as_deref_mut()
                    .filter(|t| t.target == Some(index) && unit.kind == Kind::Peq);
                index += 1;
                if let Some(t) = selected {
                    t.before(data);
                    unit.run(data, tmp, valid, rate);
                    t.after(data, &unit.values, rate);
                } else {
                    unit.run(data, tmp, valid, rate);
                }
            };
        let rate = self.format.rate as f32;
        let [input, level, blend] = self.targets;
        ramp(block, self.input, input);
        self.input = input;
        let [a, b, post] = &mut self.paths;
        let count = self.router.as_ref().map_or(0, |r| r.prefix.min(a.len()));
        let (pre, a) = a.split_at_mut(count);
        for unit in pre {
            run(unit, block, &mut self.tmp, valid, rate);
        }
        if let Some(r) = &mut self.router {
            r.split(block, &mut self.parallel);
        } else if !b.is_empty() {
            self.parallel.copy_from_slice(block);
        }
        for unit in a {
            run(unit, block, &mut self.tmp, valid, rate);
        }
        if !b.is_empty() {
            for unit in b {
                run(unit, &mut self.parallel, &mut self.tmp, valid, rate);
            }
            if let Some(r) = &mut self.router {
                r.mix(block, &mut self.parallel);
            }
            crossfade(&self.parallel, block, 1. - self.blend, 1. - blend);
        }
        self.blend = blend;
        for unit in post {
            run(unit, block, &mut self.tmp, valid, rate);
        }
        ramp(block, self.level, level);
        self.level = level;
    }
}

pub(crate) fn ramp(data: &mut [Frame], from: f32, to: f32) {
    if from == to {
        if from != 1. {
            for sample in data.as_flattened_mut() {
                *sample *= from;
            }
        }
        return;
    }
    let step = (to - from) / data.len() as f32;
    for (i, frame) in data.iter_mut().enumerate() {
        let g = from + step * (i + 1) as f32;
        frame[0] *= g;
        frame[1] *= g;
    }
}
