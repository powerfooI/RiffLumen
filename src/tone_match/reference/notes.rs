use super::{bands, energy, power_db};
use crate::{
    preset::{factory, Kind, Pedal, Preset, BRIT_STUDIO, STUDIO_4X12},
    Frame,
};
use serde::Serialize;

// Only the aligned DI decides when a note is present. Apply the same window
// to both *rendered* signals so the gate, drive and returns keep their history.
pub(in crate::tone_match) struct Notes {
    hop: usize,
    playing: Vec<bool>,
}

impl Notes {
    pub(super) fn new(dry: &[Frame], rate: usize) -> Self {
        let hop = rate / 50;
        let powers: Vec<_> = dry.chunks(hop).map(energy).collect();
        // Keep soft picking down to 40 dB below the strongest 20 ms window.
        let floor = (powers.iter().copied().fold(0., f64::max) * 1e-4).max(1e-7);
        Self {
            hop,
            playing: powers.into_iter().map(|p| p >= floor).collect(),
        }
    }

    pub(in crate::tone_match) fn focus(&self, audio: &mut [Frame]) {
        for (i, part) in audio.chunks_mut(self.hop).enumerate() {
            if self.playing[i] {
                continue;
            }
            // Fade into and out of a rest over one window. Never cut a pick.
            let left = i > 0 && self.playing[i - 1];
            let right = self.playing.get(i + 1) == Some(&true);
            match (left, right) {
                (false, false) => part.fill([0.; 2]),
                (true, true) => (),
                _ => {
                    for (j, frame) in part.iter_mut().enumerate() {
                        let t = j as f32 / self.hop as f32;
                        *frame = frame.map(|x| x * if left { 1. - t } else { t });
                    }
                }
            }
        }
    }

    // Measure returns only in sustained DI gaps, outside the fades. Require
    // at least 80 ms of evidence and ignore inaudible changes near silence.
    pub(super) fn return_level(&self, audio: &[Frame]) -> Option<f32> {
        let (mut notes, mut rests) = (0., 0.);
        let (mut played, mut quiet) = (0, 0);
        let mut start = 0;
        for run in self.playing[..audio.len() / self.hop].chunk_by(|a, b| a == b) {
            let end = start + run.len();
            if run[0] {
                notes += energy(&audio[start * self.hop..end * self.hop]) * run.len() as f64;
                played += run.len();
            } else if played > 0 {
                // Exclude the fades bordering a rest. Several short gaps
                // between picks do not make one sustained rest.
                let first = start + 1;
                let last = end - usize::from(self.playing.get(end) == Some(&true));
                if last >= first + 4 {
                    rests +=
                        energy(&audio[first * self.hop..last * self.hop]) * (last - first) as f64;
                    quiet += last - first;
                }
            }
            start = end;
        }
        (quiet > 0 && notes > 0.)
            .then(|| power_db(rests * played as f64 / (notes * quiet as f64)).max(-50.))
    }

    pub(super) fn check_strike(
        &self,
        original: &[Frame],
        adjusted: &[Frame],
        rate: usize,
    ) -> StrikeCheck {
        let presence = |audio: &[Frame]| {
            let mut notes = audio.to_vec();
            self.focus(&mut notes);
            let curve = bands(&notes, rate);
            let sum_db = |bands: &[f32]| {
                power_db(
                    bands
                        .iter()
                        .map(|db| 10f64.powf(f64::from(*db) / 10.))
                        .sum(),
                )
            };
            // Compare the 2 and 4 kHz bands with 125, 250 and 500 Hz.
            sum_db(&curve[6..=7]) - sum_db(&curve[2..=4])
        };
        StrikeCheck {
            presence_change_db: presence(adjusted) - presence(original),
            return_change_db: self
                .return_level(adjusted)
                .zip(self.return_level(original))
                .map(|(after, before)| after - before),
        }
    }
}

// Detect copies of the calibrated A00-1 signal path even if the player
// renamed the preset, bypassed the ambience or appended a correction EQ.
pub(super) fn strike_path(board: &Preset) -> bool {
    let stock = factory(4);
    // Keep the return and presence checks when substituting the studio head
    // or cabinet, without applying them to every Stack or Speaker setting.
    let active = |p: &Pedal| {
        if !p.enabled {
            return None;
        }
        Some(match p.kind {
            Kind::Stack if p.values[6] == BRIT_STUDIO => Kind::Brit2204,
            Kind::Speaker if p.values[3] == STUDIO_4X12 => Kind::V30,
            kind => kind,
        })
    };
    // A nonempty B still mixes in a copy of the input when all its pedals
    // are bypassed. Only ignore bypassed slots on the two serial paths.
    board.lanes[1].is_empty()
        && board.lanes[0]
            .iter()
            .filter_map(active)
            .eq(stock.lanes[0].iter().filter_map(active))
        && board.lanes[2]
            .iter()
            .filter_map(active)
            .all(|kind| matches!(kind, Kind::DualDelay | Kind::Concert | Kind::Peq))
}

/// Changes in the held-out segment, independent of absolute playback level.
#[derive(Clone, Debug, Serialize)]
pub struct StrikeCheck {
    pub presence_change_db: f32,
    pub return_change_db: Option<f32>,
}

impl StrikeCheck {
    pub fn too_dark(&self) -> bool {
        self.presence_change_db < -2.
    }

    pub fn louder_returns(&self) -> bool {
        self.return_change_db.is_some_and(|change| change > 1.)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studio_substitutions_preserve_strike_protection() {
        let mut board = factory(4);
        board.lanes[0][3] = Pedal::new(Kind::Stack);
        board.lanes[0][3].set(6, BRIT_STUDIO);
        assert!(strike_path(&board));
        board.lanes[0][4] = Pedal::new(Kind::Speaker);
        assert!(!strike_path(&board));
        board.lanes[0][4].set(3, STUDIO_4X12);
        assert!(strike_path(&board));
        board.lanes[0][3].set(6, 1);
        assert!(!strike_path(&board));
    }

    #[test]
    fn quiet_gaps_measure_relative_returns_and_require_enough_silence() {
        for rate in [44100, 48000, 96000] {
            let hop = rate / 50;
            let mut dry = vec![[0.1; 2]; hop * 20];
            let mut audio = dry.clone();
            let start = hop * 10;
            audio[start..].fill([0.01; 2]);
            assert_eq!(Notes::new(&dry, rate).return_level(&audio), None);
            for i in [1, 5, 9, 13] {
                dry[i * hop..(i + 3) * hop].fill([0.; 2]);
            }
            assert_eq!(Notes::new(&dry, rate).return_level(&audio), None);
            dry[..start].fill([0.1; 2]);
            dry[start..].fill([0.; 2]);
            let notes = Notes::new(&dry, rate);
            let mut louder = audio.clone();
            louder[start..].fill([0.02; 2]);
            let check = notes.check_strike(&audio, &louder, rate);
            assert!((check.return_change_db.unwrap() - 6.02).abs() < 0.01);
            assert!(check.louder_returns());
        }
    }

    #[test]
    fn follows_the_chain_even_when_returns_are_bypassed_and_ignores_the_name() {
        let mut board = factory(4);
        board.name = "Bank copy".into();
        for effect in &mut board.lanes[2] {
            effect.enabled = false;
        }
        board.lanes[2].push(Pedal::new(Kind::Peq));
        assert!(strike_path(&board));
        board.lanes[0].remove(1); // bypassed wah
        assert!(strike_path(&board));
        let mut extra = Pedal::new(Kind::Tilt);
        extra.enabled = false;
        board.lanes[0].insert(1, extra.clone());
        assert!(strike_path(&board));
        board.lanes[1].push(extra);
        assert!(!strike_path(&board));
        board.lanes[1].clear();
        board.lanes[0][1].enabled = true;
        assert!(!strike_path(&board));
        let mut other = factory(1);
        other.name = "STRIKE".into();
        assert!(!strike_path(&other));
    }
}
