//! Public monitor controls and value snapshots. A frontend never needs to
//! hold an audio stream or modify shared atomics.
use super::{monitor_gain, Selection, Session, MASTER_LIMIT_DB};
use crate::{
    audio::{self, calibration::Report, Monitor, Performance},
    dsp::{db, locks::Locks},
    practice::{looper, Note},
    Diagnostic, Result,
};
use std::sync::atomic::Ordering::Relaxed;

#[derive(Clone, Copy)]
pub struct MonitorStatus {
    pub xruns: u32,
    pub recording: bool,
    pub playing: bool,
    pub beat: u8,
    pub position: f32,
    pub tape: looper::Status,
}

#[derive(Clone, Copy, Debug)]
pub struct Levels {
    pub input: f32,
    pub output: f32,
    pub protected: f32,
    pub reduction_db: f32,
    pub limiting: bool,
}

impl Levels {
    /// Raw input, master output before protection, then the protected output.
    pub fn peaks(self) -> [f32; 3] {
        [self.input, self.output, self.protected]
    }
}

impl Session {
    /// Monotonic callback counters let an interactive client detect suspended
    /// streams even when the driver delivered no error notification.
    pub fn stream_progress(&self) -> Option<(usize, usize)> {
        if let Some(m) = &self.monitor {
            return m.progress();
        }
        self.preview.as_ref()?.progress()
    }

    /// Reclaim retired graphs and complete delayed route changes. Only the
    /// control thread can wait for device handoff or finalize a recording.
    pub fn poll(&mut self) -> Result<()> {
        if self.monitor.as_ref().is_some_and(Monitor::failed) {
            self.stop()?;
            return Err(Diagnostic::MonitorStopped.into());
        }
        if let Some(preview) = &mut self.preview {
            let finished = preview.finished();
            if !matches!(finished, Ok(false)) {
                if finished.is_err() {
                    // A pending handoff never owned the failed stream.
                    let (index, channel) = self.output.committed();
                    self.output = Selection::new(index, channel);
                }
                self.stop_preview();
                finished?;
            }
        }
        if let Some(m) = &mut self.monitor {
            m.controller.collect();
            m.practice.collect();
            if m.practice.take_read_error() {
                return Err(Diagnostic::TrackRead.into());
            }
            if m.practice.recorder.failed() {
                m.practice.recorder.stop()?;
            }
            self.input
                .apply(|i, ch| {
                    m.switch_input(self.inputs.get(i).ok_or(Diagnostic::InvalidInput)?, ch)
                })
                .map_err(Diagnostic::SwitchInput)?;
        }
        self.output
            .apply(|i, pair| {
                let device = self.outputs.get(i).ok_or(Diagnostic::InvalidOutput)?;
                if let Some(m) = &mut self.monitor {
                    m.switch_output(device, pair * 2)?;
                } else if let Some(p) = &mut self.preview {
                    p.switch_output(device, pair * 2)?;
                }
                Ok(())
            })
            .map_err(Diagnostic::SwitchOutput)?;
        Ok(())
    }
    fn update(&self, controls: &audio::Controls) {
        let gain = if self.muted { 0. } else { db(self.db as f32) };
        controls.update(gain, self.bypass);
    }

    pub fn stop(&mut self) -> Result<()> {
        for route in [&mut self.input, &mut self.output] {
            let (index, channel) = route.committed();
            *route = Selection::new(index, channel);
        }
        self.stop_preview();
        if let Some(mut monitor) = self.monitor.take() {
            self.transport.cue = monitor.practice.position();
            if monitor.practice.recorder.running() {
                monitor.practice.recorder.stop()?;
            }
        }
        Ok(())
    }

    #[cfg(any(test, feature = "offline-monitor"))]
    /// Start the regular monitor callbacks without opening any devices.
    /// The caller supplies the clock and input. Stop with `Session::stop`.
    pub fn start_offline(&mut self) -> Result<audio::OfflineDriver> {
        if self.is_monitoring() {
            return Err("Monitoring is already active".into());
        }
        self.stop_preview();
        let (monitor, driver) =
            audio::offline::open(self.format(), self.board(), self.initial_controls())?;
        self.attach(monitor)?;
        Ok(driver)
    }

    pub fn locks(&self) -> Locks {
        self.locks
    }

    /// Global performance settings live outside the preset's undo and save timeline.
    pub fn set_locks(&mut self, locks: Locks) -> Result<()> {
        if self.locks == locks {
            return Ok(());
        }
        locks.validate()?;
        self.comparison.reset_source();
        if let Some(m) = &mut self.monitor {
            m.controller.set_locks(locks);
        }
        self.locks = locks;
        Ok(())
    }

    pub fn start(&mut self) -> Result<()> {
        if self.monitor.is_some() {
            return Ok(());
        }
        self.stop_preview();
        let input = self
            .inputs
            .get(self.input.index)
            .ok_or(Diagnostic::NoInput)?;
        let output = self
            .outputs
            .get(self.output.index)
            .ok_or(Diagnostic::NoOutput)?;

        let monitor = audio::start(
            input,
            output,
            (self.input.channel, self.output.channel * 2),
            self.format,
            self.board(),
            self.initial_controls(),
        )?;
        self.attach(monitor)
    }
    pub(super) fn initial_controls(&self) -> audio::Controls {
        let mut controls = audio::Controls::with_listen_gain(monitor_gain(self.comparison.trim));
        controls.locks = self.locks;
        self.update(&controls);
        controls
    }
    pub(super) fn attach(&mut self, mut monitor: Monitor) -> Result<()> {
        self.transport.mount(&mut monitor.practice)?;
        self.transport.cue = 0.;
        self.monitor = Some(monitor);
        Ok(())
    }

    pub fn is_monitoring(&self) -> bool {
        self.monitor.is_some()
    }

    pub fn master_db(&self) -> i32 {
        self.db
    }

    pub fn set_master_db(&mut self, value: i32) {
        self.db = value.clamp(-MASTER_LIMIT_DB, MASTER_LIMIT_DB);
        self.publish_monitor();
    }

    pub fn muted(&self) -> bool {
        self.muted
    }

    pub fn set_muted(&mut self, muted: bool) {
        self.muted = muted;
        self.publish_monitor();
    }

    pub fn bypassed(&self) -> bool {
        self.bypass
    }

    pub fn set_bypassed(&mut self, bypassed: bool) {
        self.bypass = bypassed;
        self.publish_monitor();
    }

    fn output_controls(&self) -> Option<&audio::Controls> {
        self.monitor
            .as_ref()
            .map(Monitor::controls)
            .or_else(|| self.preview.as_ref().map(|p| p.controls.as_ref()))
    }

    fn publish_monitor(&self) {
        if let Some(controls) = self.output_controls() {
            self.update(controls);
        }
    }

    /// Cheap, non-consuming values for status indicators and redraw decisions.
    pub fn monitor_status(&self) -> Option<MonitorStatus> {
        let m = self.monitor.as_ref()?;
        let p = &m.practice;
        Some(MonitorStatus {
            xruns: m.controls().xruns.load(Relaxed),
            recording: p.recorder.running(),
            playing: p.playing(),
            position: p.position(),
            beat: p.beat(),
            tape: p.looper.status(),
        })
    }

    /// Drain each peak once per meter refresh. Values are linear amplitudes.
    pub fn take_levels(&self) -> Option<Levels> {
        let c = self.output_controls()?;
        let input = f32::from_bits(c.input.swap(0, Relaxed));
        let output = f32::from_bits(c.output.swap(0, Relaxed));
        let (protected, reduction_db, limiting) = c.take_limiter(self.format.rate);
        Some(Levels {
            input,
            output,
            protected,
            reduction_db,
            limiting,
        })
    }

    /// Compute callback percentiles only when requested.
    pub fn performance(&self) -> Option<Performance> {
        Some(self.monitor.as_ref()?.controls().performance())
    }

    pub fn tuner_note(&mut self) -> Option<Note> {
        if !self.transport.mix.tuner {
            return None;
        }
        self.monitor.as_mut()?.practice.tuner.read()
    }

    pub fn begin_calibration(&self) -> Result<()> {
        if self.bypass {
            return Err(Diagnostic::CalibrationBypassed.into());
        }
        let m = self
            .monitor
            .as_ref()
            .ok_or(Diagnostic::CalibrationMonitorRequired)?;
        m.controls().calibration.begin();
        Ok(())
    }

    pub fn calibration_report(&self) -> Option<Report> {
        self.monitor.as_ref()?.controls().calibration.report()
    }
}

impl Session {
    /// Poll only while the editor is visible. Pass None to disarm the tap.
    pub fn spectrum(
        &mut self,
        target: Option<(crate::editor::Slot, Option<usize>)>,
    ) -> Option<crate::spectrum::Trace> {
        let selected = target.and_then(|(slot, solo)| {
            let p = slot.pedal(self.board())?;
            if p.kind != crate::preset::Kind::Peq {
                return None;
            }
            let n = self.board().lanes[..slot.lane]
                .iter()
                .map(Vec::len)
                .sum::<usize>()
                + slot.index;
            Some((n, solo))
        });
        self.monitor.as_mut()?.controller.spectrum(selected)
    }
}
