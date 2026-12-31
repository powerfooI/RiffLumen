//! Short, synchronized, loudness-matched clips. They are neither serializable
//! nor part of a session snapshot. All allocation and metering happen off-line.
use super::*;
use std::{ops::Range, sync::Arc};

#[derive(Clone)]
pub struct ListeningSet {
    clips: Arc<Vec<Vec<Frame>>>,
    rate: u32,
    level: f32,
    pub(super) loops: Option<[Range<usize>; 2]>,
}

impl ListeningSet {
    /// Compare the working board and a library preset without changing either.
    /// Keep half a second for delay and reverb tails before the player loops.
    pub fn presets(
        current: &Preset,
        candidate: &Preset,
        format: Format,
        locks: Locks,
        take: Option<&crate::practice::Track>,
    ) -> Result<Self> {
        let mut dry = loudness::dry_input(format, take)?;
        dry.resize(dry.len() + format.rate as usize / 2, [0.; 2]);
        let b = render(candidate, format, locks, &dry)?;
        // A missing asset or silent working board must not block browsing.
        if let Ok(a) = render(current, format, locks, &dry) {
            if let Ok(pair) = Self::matched(&[&a, &b], format.rate, false) {
                return Ok(pair);
            }
        }
        Self::matched(&[&b], format.rate, false)
    }

    pub(crate) fn new(
        clips: [&[Frame]; 3],
        rate: u32,
        changed: bool,
        inverted: bool,
    ) -> Result<Self> {
        Self::matched(&clips[..if changed { 3 } else { 2 }], rate, inverted)
    }

    fn matched(clips: &[&[Frame]], rate: u32, inverted: bool) -> Result<Self> {
        let mut level = -21f32;
        let mut levels = Vec::with_capacity(clips.len());
        for &audio in clips {
            let lu = loudness::integrated(audio, rate).ok_or(Diagnostic::MatchQuiet)?;
            let peak = 20. * reference::peak(audio).log10();
            // Move all tracks down together so that no source needs boosting
            // or per-track limiting, even during a linear crossfade.
            level = level.min(lu).min(lu - peak - 3.);
            levels.push(lu);
        }
        let clips = clips
            .iter()
            .zip(levels)
            .enumerate()
            .map(|(i, (audio, lu))| {
                let gain = crate::dsp::db(level - lu) * if inverted && i == 0 { -1. } else { 1. };
                audio.iter().map(|frame| frame.map(|v| v * gain)).collect()
            })
            .collect();
        Ok(Self {
            clips: Arc::new(clips),
            rate,
            level,
            loops: None,
        })
    }

    pub fn count(&self) -> usize {
        self.clips.len()
    }
    pub fn rate(&self) -> u32 {
        self.rate
    }
    pub fn frames(&self) -> usize {
        self.clips[0].len()
    }
    /// 0 is the complete performance, 1 and 2 isolate soft and hard picks.
    pub fn region(&self, index: usize) -> Option<Range<usize>> {
        if index == 0 {
            Some(0..self.frames())
        } else {
            self.loops.as_ref()?.get(index - 1).cloned()
        }
    }
    pub fn lufs(&self) -> f32 {
        self.level
    }
    pub fn sample(&self, source: usize, frame: usize) -> Frame {
        self.clips[source][frame]
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn review_matches_levels_and_keeps_rejected_audio_out_of_the_preset() -> Result<()> {
        let format = Format {
            rate: 48000,
            size: 128,
        };
        let board = crate::preset::factory(4);
        let dry = super::super::tests::isolated_strike_notes();
        let mut darker = board.clone();
        darker.lanes[2].push(filter([125, 500, 2000, 4000], [2, 1, -4, -4]));
        let mut target = vec![[0.; 2]; 173];
        target.extend(
            render(&darker, format, Locks::default(), &dry)?
                .into_iter()
                .map(|s| s.map(|x| -x)),
        );
        let (m, a) = review_reference(&board, format, Locks::default(), &dry, &target)?;
        let v = m.validation.as_ref().unwrap();
        assert!(v.rejected && v.return_delta_db.is_some());
        assert_eq!(m.candidate, board);
        assert!(v.presence_delta_db[0] > v.presence_delta_db[1]);
        assert_eq!(a.count(), 3);
        assert!(a.frames().abs_diff(dry.len()) < 12);
        assert!(a.lufs() <= -21.);
        for samples in a.clips.iter() {
            assert_eq!(samples.len(), a.frames());
            assert!(reference::peak(samples) <= crate::dsp::db(-2.99));
            assert!((loudness::integrated(samples, 48000).unwrap() - a.lufs()).abs() < 0.1);
        }
        let (offset, corr) = align(&a.clips[0], &a.clips[1], 48000);
        assert!(offset.abs() < 10 && corr > 0.8);
        assert_ne!(a.clips[1], a.clips[2]);
        assert!(m.measurements(format.rate).to_string().len() < 5000);
        Ok(())
    }
}
