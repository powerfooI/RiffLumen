//! Detect attacks on the DI alone. A validation pick is never used to
//! tune the drive. Compare strong-minus-soft levels to cancel output trim.
use super::{energy, power_db, Frame};
use serde::Serialize;
use std::ops::Range;

#[derive(Clone, Debug, Serialize)]
pub struct PickComparison {
    pub picks_per_group: usize,
    pub input_span_db: f32,
    pub reference_span_db: f32,
    /// Original and trial attack contrast relative to the target.
    pub attack_delta_db: [f32; 2],
    /// Strong-minus-soft sustain contrast, when the strings are still ringing.
    pub sustain_delta_db: Option<[f32; 2]>,
}

impl PickComparison {
    pub fn regressed(&self) -> bool {
        let worse = |[before, after]: [f32; 2]| after.abs() > before.abs() + 0.5;
        worse(self.attack_delta_db) || self.sustain_delta_db.is_some_and(worse)
    }
}

pub(super) struct Picks {
    groups: [Vec<usize>; 2],
    hop: usize,
    input_span_db: f32,
    sustain: bool,
    windows: [Range<usize>; 2],
}

impl Picks {
    pub(super) fn detect(dry: &[Frame], rate: usize) -> Option<Self> {
        let hop = rate / 200;
        let powers: Vec<_> = dry.chunks_exact(hop).map(energy).collect();
        let floor = (powers.iter().copied().fold(0., f64::max) * 1e-4).max(1e-7);
        let mut attacks = vec![];
        let mut i = 4;
        // At least 20 ms of context and 180 ms to observe the decay.
        // Require a 6 dB rise, then skip the remainder of this attack.
        while i + 36 <= powers.len() {
            let before = powers[i - 4..i].iter().sum::<f64>() / 4.;
            if powers[i] >= floor && powers[i] > 4. * before {
                let onset = i * hop;
                let level = energy(&dry[onset..onset + 4 * hop]);
                if level >= floor {
                    attacks.push((power_db(level), onset));
                    i += 40;
                    continue;
                }
            }
            i += 1;
        }
        let onsets: Vec<_> = attacks.iter().map(|&(_, pos)| pos).collect();
        attacks.sort_by(|a, b| a.0.total_cmp(&b.0));
        // Leave intermediate attacks unclassified. Never infer dynamics
        // from one stray peak or a performance at a single level.
        let n = attacks.len().div_ceil(3);
        if n < 2 || attacks[attacks.len() - n].0 - attacks[n - 1].0 < 6. {
            return None;
        }
        let groups: [Vec<usize>; 2] = [&attacks[..n], &attacks[attacks.len() - n..]]
            .map(|g| g.iter().map(|&(_, start)| start).collect());
        let windows = groups.each_ref().map(|group| {
            let start = group[group.len() / 2];
            let next = onsets
                .iter()
                .copied()
                .find(|&i| i > start)
                .map_or(dry.len(), |i| i - 4 * hop);
            start - 4 * hop..(start + 96 * hop).min(next)
        });
        let mut picks = Self {
            windows,
            groups,
            hop,
            input_span_db: 0.,
            sustain: false,
        };
        picks.input_span_db = picks.span(dry, 0..4)?;
        picks.sustain = picks.span(dry, 20..36).is_some();
        Some(picks)
    }

    fn span(&self, audio: &[Frame], hops: Range<usize>) -> Option<f32> {
        self.groups
            .iter()
            .flatten()
            .all(|&start| {
                energy(&audio[start + hops.start * self.hop..start + hops.end * self.hop]) >= 1e-7
            })
            .then(|| self.output_span(audio, hops))
    }

    // Never drop a quiet software pick from the score. A trial that
    // completely gates it away should pay the full contrast penalty.
    fn output_span(&self, audio: &[Frame], hops: Range<usize>) -> f32 {
        let mean = |starts: &[usize]| {
            let mut db = 0.;
            for &start in starts {
                let e = energy(&audio[start + hops.start * self.hop..start + hops.end * self.hop]);
                db += power_db(e);
            }
            db / starts.len() as f32
        };
        mean(&self.groups[1]) - mean(&self.groups[0])
    }

    pub(super) fn attack_error(&self, target: &[Frame], audio: &[Frame]) -> Option<f32> {
        Some(self.output_span(audio, 0..4) - self.span(target, 0..4)?)
    }

    pub(super) fn compare(
        &self,
        target: &[Frame],
        original: &[Frame],
        trial: &[Frame],
    ) -> Option<PickComparison> {
        let sustain = || {
            let reference = self.span(target, 20..36)?;
            Some([
                self.output_span(original, 20..36) - reference,
                self.output_span(trial, 20..36) - reference,
            ])
        };
        Some(PickComparison {
            picks_per_group: self.groups[0].len(),
            input_span_db: self.input_span_db,
            reference_span_db: self.span(target, 0..4)?,
            attack_delta_db: [
                self.attack_error(target, original)?,
                self.attack_error(target, trial)?,
            ],
            sustain_delta_db: if self.sustain { sustain() } else { None },
        })
    }

    // Audition one representative from each group with the same lead-in on
    // every source. End before the next eligible attack. Preserve whole-take gain.
    pub(super) fn loops(&self, offset: usize) -> [Range<usize>; 2] {
        self.windows
            .each_ref()
            .map(|range| offset + range.start..offset + range.end)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn attack_contrast_is_trim_invariant_and_ignores_single_peaks() {
        for rate in [32000, 44100, 48000, 192000] {
            let mut dry = vec![[0.; 2]; rate * 2];
            for i in 0..6 {
                let pos = rate * (1 + i * 3) / 10;
                dry[pos..pos + rate / 5].fill([if i % 2 == 0 { 0.025 } else { 0.1 }; 2]);
            }
            let picks = Picks::detect(&dry, rate).unwrap();
            let quiet: Vec<_> = dry.iter().map(|s| s.map(|x| x * 0.5)).collect();
            let flat: Vec<_> = dry.iter().map(|s| s.map(|x| x.min(0.025))).collect();
            let contrast = picks.compare(&dry, &quiet, &flat).unwrap();
            assert!((contrast.input_span_db - 12.04).abs() < 0.6);
            assert!(contrast.attack_delta_db[0].abs() < 0.001);
            assert!(contrast.attack_delta_db[1] < -11.);
            assert!(contrast.sustain_delta_db.unwrap()[1] < -11.);
            assert!(contrast.regressed());
            assert!(!picks.compare(&dry, &flat, &quiet).unwrap().regressed());
            assert!(Picks::detect(&flat, rate).is_none());
            assert!(Picks::detect(&dry[..rate / 2], rate).is_none());
            assert!(Picks::detect(&[], rate).is_none());
        }
    }
}
