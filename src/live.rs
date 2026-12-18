//! One control producer, one audio consumer. A single atomic slot coalesces
//! rapid edits. Replaced graphs travel back through a bounded SPSC queue so
//! their destructors never run inside `process`.
use crate::{
    dsp::{crossfade, ramp, Dynamics, Parameters},
    preset::Preset,
    Format, Frame, Rack, Result,
};
use crossbeam_utils::atomic::AtomicCell;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;

struct Edit {
    rack: Option<Rack>,
    parameters: Parameters,
    listen_gain: f32,
}
type Mailbox = Arc<AtomicCell<Option<Box<Edit>>>>;
const _: () = assert!(AtomicCell::<Option<Box<Edit>>>::is_lock_free());

pub struct Controller {
    preset: Preset,
    format: Format,
    next: Mailbox,
    retired: Consumer<Box<Edit>>,
    listen_gain: f32,
}

pub struct Live {
    active: Rack,
    next: Mailbox,
    retired: Producer<Box<Edit>>,
    dry: Vec<Frame>,
    previous: Vec<Frame>,
    gain: f32,
    pub(crate) listen_gain: f32,
    mix: f32,
    limiter: Dynamics,
}

pub fn prepare(preset: &Preset, format: Format, initial_gain: f32) -> Result<(Controller, Live)> {
    prepare_with_trim(preset, format, initial_gain, 1.)
}

pub(crate) fn prepare_with_trim(
    preset: &Preset,
    format: Format,
    initial_gain: f32,
    listen_gain: f32,
) -> Result<(Controller, Live)> {
    let active = Rack::prepare(preset, format)?;
    let next = Arc::new(AtomicCell::new(None));
    let (tx, rx) = RingBuffer::new(2);
    Ok((
        Controller {
            preset: preset.clone(),
            format,
            next: next.clone(),
            retired: rx,
            listen_gain,
        },
        Live {
            active,
            next,
            retired: tx,
            dry: vec![[0.; 2]; format.size],
            previous: vec![[0.; 2]; format.size],
            gain: initial_gain,
            listen_gain,
            mix: 1.,
            limiter: Dynamics::new(format.rate),
        },
    ))
}
impl Controller {
    pub fn preset(&self) -> &Preset {
        &self.preset
    }
    pub fn collect(&mut self) {
        while self.retired.pop().is_ok() {}
    }
    /// Prepare structural changes before publication. Invalid files leave the
    /// old sound, including any already queued edits, untouched.
    pub fn submit(&mut self, preset: &Preset) -> Result<()> {
        self.submit_with_trim(preset, self.listen_gain)
    }

    // A matched switch must deliver the graph and its monitor gain in one edit.
    pub(crate) fn submit_with_trim(&mut self, preset: &Preset, listen_gain: f32) -> Result<()> {
        self.collect();
        if *preset == self.preset {
            self.set_listen_gain(listen_gain);
            return Ok(());
        }
        preset.validate()?;
        let rebuild = !preset.same_topology(&self.preset)
            || preset.name != self.preset.name
            || listen_gain != self.listen_gain;
        let prepared = if rebuild {
            Some(Rack::prepare(preset, self.format)?)
        } else {
            None
        };
        self.preset.clone_from(preset);
        self.queue(prepared, listen_gain);
        Ok(())
    }

    pub(crate) fn set_listen_gain(&mut self, gain: f32) {
        if self.listen_gain != gain {
            self.collect();
            self.queue(None, gain);
        }
    }

    fn queue(&mut self, prepared: Option<Rack>, listen_gain: f32) {
        let pending = self.next.take();
        let rack = prepared.or_else(|| pending.and_then(|e| e.rack));
        self.listen_gain = listen_gain;
        self.next.store(Some(Box::new(Edit {
            rack,
            parameters: Parameters::new(&self.preset),
            listen_gain,
        })));
    }
}
impl Live {
    pub fn format(&self) -> Format {
        self.active.format()
    }
    /// Gain is linear. The host applies the safety ceiling after mixing any
    /// backing track and click, by calling `protect` on its final output.
    pub fn process(&mut self, data: &mut [Frame], gain: f32, bypass: bool) {
        self.dry.copy_from_slice(data);
        let mut replaced = false;
        if self.retired.slots() > 0 {
            if let Some(mut edit) = self.next.take() {
                if let Some(new) = &mut edit.rack {
                    self.previous.copy_from_slice(data);
                    self.active.process(&mut self.previous);
                    std::mem::swap(&mut self.active, new);
                    replaced = true;
                }
                self.active.apply(&edit.parameters);
                self.listen_gain = edit.listen_gain;
                // Only this producer can consume the slot reserved above.
                if self.retired.push(edit).is_err() {
                    unreachable!("retirement slot lost");
                }
            }
        }
        self.active.process(data);
        if replaced {
            crossfade(&self.previous, data, 0., 1.);
        }
        let wet = if bypass { 0. } else { 1. };
        if wet != 1. || self.mix != 1. {
            crossfade(&self.dry, data, self.mix, wet);
        }
        self.mix = wet;
        ramp(data, self.gain, gain);
        self.gain = gain;
    }
    pub fn protect(&mut self, data: &mut [Frame]) {
        self.limiter.limit(data, 0.891_250_9, 90.);
    }
}
