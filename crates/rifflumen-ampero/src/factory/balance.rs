//! Static trims for the firmware bank only. A personal editor export already
//! carries the player's choices and never passes through this calibration.
use crate::{Reason, Warning};
use rifflumen::{
    dsp::db,
    practice::loudness,
    preset::{factory, Pedal, Preset},
    Format, Frame, Rack, Result,
};
use rifflumen_lab::signals;

const FORMAT: Format = Format {
    rate: 48000,
    size: 128,
};
const TARGET_LUFS: f32 = -20.;
const MAX_PEAK_DBFS: f32 = -3.;
const GATE_LUFS: f32 = -70.;

pub(super) struct References {
    soft: Vec<Frame>,
    normal: Vec<Frame>,
    firm: Vec<Frame>,
    probes: [Vec<Frame>; signals::ALL.len()],
}

// Start with a fresh rack so that delay and gate histories never leak
// between trials. The reference and lab probes are all block-aligned.
fn render(preset: &Preset, signal: &[Frame]) -> Result<(Vec<Frame>, f32)> {
    let mut rack = Rack::prepare(preset, FORMAT)?;
    let mut frames = signal.to_vec();
    let mut peak = 0_f32;
    let (blocks, tail) = frames.as_chunks_mut::<{ FORMAT.size }>();
    assert!(tail.is_empty());
    for block in blocks {
        rack.process(block);
        for sample in block.as_flattened() {
            if !sample.is_finite() {
                return Err(format!("Non-finite reference render for {}", preset.name).into());
            }
            peak = peak.max(sample.abs());
        }
    }
    Ok((frames, 20. * peak.log10()))
}

struct Response {
    contrast: f32,
    lufs: f32,
    peak: f32,
}

impl References {
    pub(super) fn new() -> Self {
        // Unscaled plucks peak at about -12 dBFS.
        let plucks = loudness::reference(FORMAT.rate);
        let at = |attenuation| {
            let gain = db(attenuation);
            plucks.iter().map(|s| [s * gain; 2]).collect()
        };
        Self {
            soft: at(-24.),
            normal: at(-12.),
            firm: at(-6.),
            probes: signals::ALL.map(|probe| probe.signal(FORMAT)),
        }
    }

    fn response(&self, preset: &Preset) -> Result<Response> {
        let (soft, soft_peak) = render(preset, &self.soft)?;
        let (normal, normal_peak) = render(preset, &self.normal)?;
        let lufs = loudness::integrated(&normal, FORMAT.rate).unwrap_or(GATE_LUFS);
        let quiet = loudness::integrated(&soft, FORMAT.rate).unwrap_or(GATE_LUFS);
        Ok(Response {
            // A gate opening is not extra pick dynamics.
            contrast: (lufs - quiet).clamp(0., 12.),
            lufs,
            peak: soft_peak.max(normal_peak),
        })
    }

    fn choose_input(&self, preset: &Preset) -> Result<(Preset, Response)> {
        // Keep at least two thirds of the soft-to-normal loudness difference.
        let original = self.response(preset)?;
        let mut trial = preset.clone();
        for gain in [12, 9, 6, 3] {
            trial.input_db = gain;
            let response = self.response(&trial)?;
            if response.contrast >= original.contrast * (2. / 3.) && response.lufs > GATE_LUFS {
                return Ok((trial, response));
            }
        }
        if original.lufs <= GATE_LUFS {
            return Err(format!("Silent reference render for {}", preset.name).into());
        }
        Ok((preset.clone(), original))
    }

    pub(super) fn apply(&self, preset: &mut Preset, strike: bool) -> Result<Warning> {
        if strike {
            // Only tune the known stock A00-1 scene. Preserve the bank name
            // and leave a revised bank's knobs, bypass states and taps alone.
            let tuned = factory(4);
            let mut stock = tuned.lanes.clone();
            for pedal in stock.iter_mut().flatten() {
                pedal.values = Pedal::new(pedal.kind).values;
            }
            if preset.lanes == stock && preset.level_db == 3 && preset.input_db == 0 {
                preset.lanes = tuned.lanes;
                preset.input_db = tuned.input_db;
                preset.level_db = tuned.level_db;
                let amp = &preset.lanes[0][3].values;
                let delay = &preset.lanes[2][0].values;
                let hall = &preset.lanes[2][1].values;
                return Ok(Warning::new("LEVEL", Reason::Approximation, format!(
                    "A00-1 STRIKE calibration with Brit 2204 bass {}, middle {}, Dual Delay {} BPM, delay mix {}, hall mix {}, input {:+} dB, level {:+} dB",
                    amp[3], amp[4], delay[0], delay[2], hall[2], preset.input_db, preset.level_db
                )));
            }
        }

        let (trial, response) = self.choose_input(preset)?;
        // Narrow resonances can peak on harmonics or bass long before the
        // ordinary plucks do. Include the full lab suite and effect tails.
        let mut peak = response.peak;
        for signal in std::iter::once(&self.firm).chain(&self.probes) {
            peak = peak.max(render(&trial, signal)?.1);
        }
        let correction = (TARGET_LUFS - response.lufs)
            .round()
            .min((MAX_PEAK_DBFS - peak).floor())
            .min(18.) as i16;
        preset.input_db = trial.input_db;
        preset.level_db = (preset.level_db + correction).clamp(-48, 24);
        let change = f32::from(preset.level_db - trial.level_db);
        Ok(Warning::new("LEVEL", Reason::Approximation, format!(
            "Offline factory calibration: input {:+} dB, level {:+} dB. Reference {:.1} LUFS, strongest peak {:.1} dBFS",
            preset.input_db, preset.level_db, response.lufs + change, peak + change
        )))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use rifflumen::preset::{Kind, STRIKE_TEMPO_BPM};

    #[test]
    fn confirmed_strike_matches_builtin_without_retiming_other_delays() {
        let mut raw = factory(4);
        raw.input_db = 0;
        raw.level_db = 3;
        raw.lanes[0][3] = Pedal::new(Kind::Brit2204);
        raw.lanes[2] = vec![Pedal::new(Kind::DualDelay), Pedal::new(Kind::Concert)];
        let mut strike = raw.clone();
        let refs = References::new();
        refs.apply(&mut strike, true).unwrap();
        assert_eq!(strike, factory(4));

        let mut previous = raw.clone();
        previous.lanes[2][0].set(0, STRIKE_TEMPO_BPM);
        previous.input_db = 12;
        let old = refs.response(&previous).unwrap();
        let new = refs.response(&strike).unwrap();
        assert!(new.contrast >= old.contrast * (2. / 3.));
        assert!((new.lufs - TARGET_LUFS).abs() < 1.);
        assert!(new.peak <= MAX_PEAK_DBFS);

        let mut other_slot = raw.clone();
        refs.apply(&mut other_slot, false).unwrap();
        assert_eq!(other_slot.lanes, raw.lanes);

        // Even at A00-1 a revised scene must retain its own mix and tempo.
        raw.lanes[2][0].set(2, 17);
        let mut other = raw.clone();
        let baseline = refs.response(&raw).unwrap();
        refs.apply(&mut other, true).unwrap();
        assert_eq!(other.lanes, raw.lanes);
        assert!(other.input_db < strike.input_db);
        let calibrated = refs.response(&other).unwrap();
        assert!(calibrated.contrast >= baseline.contrast * (2. / 3.) - 0.01);
    }

    #[test]
    fn linear_chain_keeps_peak_margin_even_when_loudness_target_is_unreachable() {
        let refs = References::new();
        let mut clean = Preset::empty("Linear");
        refs.apply(&mut clean, false).unwrap();
        assert_eq!(clean.input_db, 12);
        for signal in &refs.probes {
            assert!(render(&clean, signal).unwrap().1 <= MAX_PEAK_DBFS + 0.001);
        }
        assert!(refs.response(&clean).unwrap().lufs < TARGET_LUFS);
    }

    #[test]
    fn silent_reference_leaves_the_original_preset_intact() {
        let mut board = factory(2);
        let before = board.clone();
        let mut refs = References::new();
        refs.normal.fill([0.; 2]);
        assert!(refs.apply(&mut board, false).is_err());
        assert_eq!(board, before);
    }
}
