//! Three-second calibration window. The audio thread publishes a single
//! summary per request. Applying a suggestion is always a control-side action.
use crate::Frame;
use std::sync::atomic::{
    AtomicU32,
    Ordering::{Acquire, Relaxed, Release},
};

#[derive(Default)]
pub struct Calibration {
    request: AtomicU32,
    done: AtomicU32,
    input: AtomicU32,
    peak: AtomicU32,
    rms: AtomicU32,
}
#[derive(Default)]
pub(super) struct Window {
    token: u32,
    frames: usize,
    active: usize,
    input: f32,
    peak: f32,
    power: f64,
}
#[derive(Clone, Copy, Debug)]
pub struct Report {
    pub dry_peak: f32,
    pub wet_peak: f32,
    pub wet_rms: f32,
}
impl Report {
    /// Aim for a -12 dBFS raw peak before pedals. This changes how hard
    /// nonlinear effects are driven, so do not combine it with output matching.
    pub fn input_db(self) -> Option<i16> {
        (self.dry_peak >= -50. && self.dry_peak < 0.)
            .then(|| (-12. - self.dry_peak).round().clamp(-24., 12.) as i16)
    }
    /// Gated RMS matching with 3 dB of peak headroom. No boost from silence.
    pub fn level_db(self, previous: i16) -> Option<i16> {
        if self.dry_peak < -50. || !self.wet_rms.is_finite() {
            return None;
        }
        let delta = (-18. - self.wet_rms)
            .min(-3. - self.wet_peak)
            .min(12.)
            .floor();
        Some((previous + delta.max(-72.) as i16).clamp(-48, 24))
    }
}
impl Calibration {
    pub fn begin(&self) {
        self.request.fetch_add(1, Release);
    }
    pub fn report(&self) -> Option<Report> {
        let id = self.request.load(Acquire);
        if id == 0 || self.done.load(Acquire) != id {
            return None;
        }
        let read = |v: &AtomicU32| 20. * f32::from_bits(v.load(Relaxed)).log10();
        Some(Report {
            dry_peak: read(&self.input),
            wet_peak: read(&self.peak),
            wet_rms: read(&self.rms),
        })
    }
}
impl Window {
    pub fn feed(&mut self, target: &Calibration, dry: &[Frame], wet: &[Frame], rate: u32) {
        let token = target.request.load(Acquire);
        if token == 0 {
            return;
        }
        if token != self.token {
            *self = Self {
                token,
                ..Self::default()
            };
        }
        let total = rate as usize * 3;
        if self.frames >= total {
            return;
        }
        let mut power = 0.;
        for (a, b) in dry.iter().zip(wet) {
            self.input = self.input.max(a[0].abs()).max(a[1].abs());
            self.peak = self.peak.max(b[0].abs()).max(b[1].abs());
            power += 0.5 * (f64::from(b[0]).powi(2) + f64::from(b[1]).powi(2));
        }
        self.frames += wet.len();
        if power > wet.len() as f64 * 1e-6 {
            self.active += wet.len();
            self.power += power;
        }
        if self.frames >= total {
            let rms = (self.power / self.active.max(1) as f64).sqrt() as f32;
            target.input.store(self.input.to_bits(), Relaxed);
            target.peak.store(self.peak.to_bits(), Relaxed);
            target.rms.store(rms.to_bits(), Relaxed);
            target.done.store(token, Release);
        }
    }
}
