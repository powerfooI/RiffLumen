use super::*;
use rifflumen::spectrum::Trace;
#[derive(Default)]
pub struct Analyzer {
    pub trace: Option<Trace>,
    pub peaks: Vec<f32>,
    pub hold: bool,
    pub solo: bool,
    slot: Option<Slot>,
}
impl Rig {
    pub fn poll_analyzer(&mut self) -> bool {
        let slot = self.selected.filter(|s| {
            self.page == Page::Parameters
                && self.session.is_monitoring()
                && !self.session.bypassed()
                && self.audition.is_none()
                && s.pedal(self.session.board())
                    .is_some_and(|p| p.kind == Kind::Peq)
        });
        let a = &mut self.analyzer;
        let changed = slot != a.slot;
        if changed {
            a.slot = slot;
            a.trace = None;
            a.peaks.clear();
            a.solo = false;
        }
        if !changed && slot.is_none() {
            return false;
        }
        if self.band >= 4 {
            a.solo = false;
        }
        let target = slot.map(|s| (s, a.solo.then_some(self.band)));
        if let Some(trace) = self.session.spectrum(target) {
            if a.hold {
                a.peaks.resize(trace.after.len(), -120.);
                for (peak, val) in a.peaks.iter_mut().zip(&trace.after) {
                    *peak = peak.max(*val);
                }
            }
            a.trace = Some(trace);
            true
        } else {
            changed
        }
    }
}
