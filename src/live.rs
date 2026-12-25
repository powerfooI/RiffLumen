//! One control producer, one audio consumer. A single atomic slot coalesces
//! rapid edits. Replaced graphs travel back through a bounded SPSC queue so
//! their destructors never run inside `process`.
use crate::dsp::locks::{GlobalFx, Locks};
use crate::{
    dsp::{crossfade, ramp, OutputLimiter, Parameters},
    preset::Preset,
    Format, Frame, Rack, Result,
};
use crossbeam_utils::atomic::AtomicCell;
use rtrb::{Consumer, Producer, RingBuffer};
use std::sync::Arc;

struct Edit {
    rack: Option<Rack>,
    spill: bool,
    parameters: Parameters,
    listen_gain: f32,
    locks: Locks,
}
type Mailbox = Arc<AtomicCell<Option<Box<Edit>>>>;
const _: () = assert!(AtomicCell::<Option<Box<Edit>>>::is_lock_free());

pub struct Controller {
    spectrum: crate::spectrum::Reader,
    preset: Preset,
    format: Format,
    next: Mailbox,
    retired: Consumer<Box<Edit>>,
    listen_gain: f32,
    locks: Locks,
}

pub struct Live {
    tap: crate::spectrum::Tap,
    active: Rack,
    globals: GlobalFx,
    next: Mailbox,
    retired: Producer<Box<Edit>>,
    dry: Vec<Frame>,
    previous: Vec<Frame>,
    trail: Option<Box<Edit>>,
    trail_data: Vec<Frame>,
    remaining: usize,
    gain: f32,
    pub(crate) listen_gain: f32,
    mix: f32,
    limiter: OutputLimiter,
}

pub fn prepare(preset: &Preset, format: Format, initial_gain: f32) -> Result<(Controller, Live)> {
    prepare_with_trim(preset, format, initial_gain, 1., Locks::default())
}

pub(crate) fn prepare_with_trim(
    preset: &Preset,
    format: Format,
    initial_gain: f32,
    listen_gain: f32,
    locks: Locks,
) -> Result<(Controller, Live)> {
    locks.validate()?;
    let mut active = Rack::prepare(preset, format)?;
    active.initialize_locks(&locks.parameters(preset));
    let next = Arc::new(AtomicCell::new(None));
    let (tx, rx) = RingBuffer::new(4);
    let (tap, spectrum) = crate::spectrum::connect(format.size);
    Ok((
        Controller {
            spectrum,
            preset: preset.clone(),
            format,
            next: next.clone(),
            retired: rx,
            locks,
            listen_gain,
        },
        Live {
            tap,
            active,
            globals: GlobalFx::new(format, locks)?,
            next,
            retired: tx,
            dry: vec![[0.; 2]; format.size],
            previous: vec![[0.; 2]; format.size],
            trail: None,
            trail_data: vec![[0.; 2]; format.size],
            remaining: 0,
            gain: initial_gain,
            listen_gain,
            mix: 1.,
            limiter: OutputLimiter::new(format.rate),
        },
    ))
}
impl Controller {
    /// Select a pedal by flattened A, B, POST index. None stops analysis.
    pub fn spectrum(
        &mut self,
        target: Option<(usize, Option<usize>)>,
    ) -> Option<crate::spectrum::Trace> {
        self.spectrum.poll(
            self.format.rate,
            target.filter(|(i, _)| *i < crate::preset::MAX_PEDALS),
        )
    }
    pub fn preset(&self) -> &Preset {
        &self.preset
    }
    // A successful Save As only changes the control snapshot. Leave any
    // pending edit, the running processors and their delay lines intact.
    #[cfg(feature = "audio-devices")]
    pub(crate) fn rename(&mut self, name: &str) {
        name.clone_into(&mut self.preset.name);
    }

    pub fn collect(&mut self) {
        while self.retired.pop().is_ok() {}
    }
    /// Prepare structural changes before publication. Invalid files leave the
    /// old sound, including any already queued edits, untouched.
    pub fn submit(&mut self, preset: &Preset) -> Result<()> {
        self.submit_with_trim(preset, self.listen_gain)
    }

    /// Recall a complete tone with one outgoing delay/reverb tail. Normal
    /// parameter edits and isolated comparisons continue to use submit.
    pub fn recall(&mut self, preset: &Preset) -> Result<()> {
        self.publish(preset, self.listen_gain, true)
    }

    // A matched switch must deliver the graph and its monitor gain in one edit.
    pub(crate) fn submit_with_trim(&mut self, preset: &Preset, listen_gain: f32) -> Result<()> {
        self.publish(preset, listen_gain, false)
    }
    fn publish(&mut self, preset: &Preset, listen_gain: f32, spill: bool) -> Result<()> {
        self.collect();
        if *preset == self.preset {
            self.set_listen_gain(listen_gain);
            return Ok(());
        }
        preset.validate()?;
        let rebuild = spill
            || !preset.same_topology(&self.preset)
            || preset.name != self.preset.name
            || listen_gain != self.listen_gain;
        let prepared = if rebuild {
            Some(Rack::prepare(preset, self.format)?)
        } else {
            None
        };
        self.preset.clone_from(preset);
        self.queue(prepared, listen_gain, spill);
        Ok(())
    }

    #[cfg(feature = "audio-devices")]
    pub(crate) fn install(
        &mut self,
        preset: &Preset,
        rack: Rack,
        gain: f32,
        spill: bool,
        locks: Locks,
    ) {
        self.locks = locks;
        self.collect();
        self.preset.clone_from(preset);
        self.queue(Some(rack), gain, spill);
    }

    pub(crate) fn set_listen_gain(&mut self, gain: f32) {
        if self.listen_gain != gain {
            self.collect();
            self.queue(None, gain, false);
        }
    }

    #[cfg(feature = "audio-devices")]
    pub(crate) fn set_locks(&mut self, locks: Locks) {
        if self.locks != locks {
            self.collect();
            self.locks = locks;
            self.queue(None, self.listen_gain, false);
        }
    }

    fn queue(&mut self, prepared: Option<Rack>, listen_gain: f32, spill: bool) {
        let pending = self.next.take();
        let spill = if prepared.is_some() {
            spill
        } else {
            pending.as_ref().is_some_and(|e| e.spill)
        };
        let mut rack = prepared.or_else(|| pending.and_then(|e| e.rack));
        let parameters = self.locks.parameters(&self.preset);
        if let Some(rack) = &mut rack {
            rack.initialize_locks(&parameters);
        }
        self.listen_gain = listen_gain;
        self.next.store(Some(Box::new(Edit {
            rack,
            spill,
            parameters,
            locks: self.locks,
            listen_gain,
        })));
    }
}
impl Live {
    /// Run after recording and before mixing in backing tracks.
    pub fn listen_band(&mut self, block: &mut [Frame]) {
        self.tap.band.apply(block);
    }
    pub fn format(&self) -> Format {
        self.active.format()
    }
    /// Gain is linear. The host applies the safety ceiling after mixing any
    /// backing track and click, by calling `protect` on its final output.
    pub fn process(&mut self, data: &mut [Frame], gain: f32, bypass: bool) {
        self.dry.copy_from_slice(data);
        // Reserve room for both a finishing tail and today's edit. If the
        // control thread stalls, the last silent rack waits here for collection.
        let slots = self.retired.slots();
        let pending = if slots > usize::from(self.trail.is_some()) {
            self.next.take()
        } else {
            None
        };
        if let Some(edit) = &pending {
            self.globals
                .update(edit.locks, self.active.format().rate, false);
        }
        self.globals.before(&mut self.active, data);
        let replaced = pending.as_ref().is_some_and(|e| e.rack.is_some());
        let mixing = self.remaining > 0;
        if mixing {
            let rack = self.trail.as_mut().unwrap().rack.as_mut().unwrap();
            rack.trail(&mut self.trail_data, false);
            let fade = (rack.format().rate / 50) as f32;
            let start = (self.remaining as f32 / fade).min(1.);
            self.remaining = if replaced {
                0
            } else {
                self.remaining.saturating_sub(data.len())
            };
            ramp(
                &mut self.trail_data,
                start,
                (self.remaining as f32 / fade).min(1.),
            );
        }
        if self.remaining == 0 && slots > 0 {
            if let Some(old) = self.trail.take() {
                self.retire(old);
            }
        }
        let mut spill = false;
        if let Some(mut edit) = pending {
            if let Some(new) = &mut edit.rack {
                self.previous.copy_from_slice(data);
                let frames = if edit.spill && !bypass {
                    self.active.trail_frames()
                } else {
                    0
                };
                if frames > 0 {
                    self.active.trail(&mut self.previous, true);
                    self.remaining = frames;
                    spill = true;
                } else {
                    self.active.process(&mut self.previous);
                }
                std::mem::swap(&mut self.active, new);
            }
            self.active.apply(&edit.parameters);
            self.listen_gain = edit.listen_gain;
            if spill {
                self.trail = Some(edit);
            } else {
                self.retire(edit);
            }
        }
        if self.tap.begin(bypass) {
            self.active
                .process_tapped(data, data.len(), Some(&mut self.tap));
        } else {
            self.active.process(data);
        }
        if spill {
            ramp(data, 0., 1.);
            add(data, &self.previous);
        } else if replaced {
            crossfade(&self.previous, data, 0., 1.);
        }
        if mixing {
            add(data, &self.trail_data);
        }
        self.globals.after(&mut self.active, data);
        let wet = if bypass { 0. } else { 1. };
        if wet != 1. || self.mix != 1. {
            crossfade(&self.dry, data, self.mix, wet);
        }
        self.mix = wet;
        ramp(data, self.gain, gain);
        self.gain = gain;
    }
    fn retire(&mut self, edit: Box<Edit>) {
        if self.retired.push(edit).is_err() {
            unreachable!("retirement slot lost")
        }
    }
    pub fn protect(&mut self, data: &mut [Frame]) {
        self.protect_with_gain(data, self.gain);
    }

    /// Minimum linked gain actually applied, including limiter release.
    pub(crate) fn protect_with_gain(&mut self, data: &mut [Frame], master: f32) -> f32 {
        self.limiter.protect(data, master)
    }
}

fn add(data: &mut [Frame], other: &[Frame]) {
    for (dst, src) in data.iter_mut().zip(other) {
        dst[0] += src[0];
        dst[1] += src[1];
    }
}
