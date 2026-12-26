//! A bypass has to preserve both the level and the waveform. More return
//! gain alone does not fix a noisy input, clock drift or a filtered path.
use super::{Measurement, Result};
use crate::excite::MIN_PEAK;
use rifflumen::tone_match::power_db;
use serde::Serialize;

const MIN_GAIN: f32 = 0.125;
const MAX_GAIN: f32 = 8.;
const MIN_SNR_DB: f32 = 36.;
const MIN_CORRELATION: f32 = 0.995;

#[derive(Debug, Serialize)]
pub(super) struct Bypass {
    peak_dbfs: f32,
    gain_db: f32,
    level_shortfall_db: f32,
    snr_shortfall_db: f32,
    snr_is_lower_bound: bool,
    flags: Vec<&'static str>,
}

impl Bypass {
    pub(super) fn assess(m: &Measurement) -> Self {
        let db = |amplitude: f32| power_db(f64::from(amplitude).powi(2));
        let peak_dbfs = db(m.peak);
        let gain_db = db(m.coherent_gain);
        let mut flags = Vec::new();
        if m.peak < MIN_PEAK || m.coherent_gain.abs() < MIN_GAIN {
            flags.push("Low bypass level. Check USB send attenuation, temporary patch input trim and preset volume");
        }
        if m.peak >= 0.98 || m.coherent_gain.abs() > MAX_GAIN {
            flags.push("Excessive bypass level. Reduce gain");
        }
        if m.snr_db < MIN_SNR_DB {
            flags.push("Low SNR. Check levels before the noise source");
        }
        if m.correlation.abs() < MIN_CORRELATION {
            flags.push("Bypass waveform mismatch. Check effects and timing");
        }
        if m.drift_frames != 0 {
            flags.push("Unstable bypass latency");
        }
        Self {
            peak_dbfs,
            gain_db,
            // This is an observed deficit, never an instruction to boost
            // a send. SNR has a separate floor and can remain unchanged.
            level_shortfall_db: (db(MIN_GAIN) - gain_db)
                .max(db(MIN_PEAK) - peak_dbfs)
                .max(0.),
            snr_shortfall_db: (MIN_SNR_DB - m.snr_db).max(0.),
            snr_is_lower_bound: m.noise_dbfs <= power_db(0.),
            flags,
        }
    }

    pub(super) fn require_clean(&self) -> Result<()> {
        if self.flags.is_empty() {
            return Ok(());
        }
        Err(format!(
            "{} | peak {:.1} dBFS | gain {:.1} dB | level shortfall {:.1} dB | SNR shortfall {:.1} dB",
            self.flags.join(" / "), self.peak_dbfs, self.gain_db, self.level_shortfall_db, self.snr_shortfall_db,
        ).into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn measured() -> Measurement {
        Measurement {
            latency_frames: 862,
            removed_frames: 862,
            drift_frames: 0,
            correlation: 0.98858,
            coherent_gain: 0.01233,
            noise_dbfs: -119.,
            peak: 10f32.powf(-74.4 / 20.),
            snr_db: 30.5,
        }
    }

    #[test]
    fn distinguishes_low_level_from_low_snr_and_waveform_errors() {
        let mut m = measured();
        let result = Bypass::assess(&m);
        assert!((result.level_shortfall_db - 20.12).abs() < 0.05);
        assert_eq!(result.snr_shortfall_db, 5.5);
        assert_eq!(result.flags.len(), 3);
        // A scalar applied after recording changes neither SNR nor fidelity.
        m.peak *= 16.;
        m.coherent_gain *= 16.;
        let result = Bypass::assess(&m);
        assert_eq!(result.level_shortfall_db, 0.);
        assert_eq!(result.flags.len(), 2);
        assert!(result.require_clean().is_err());
        m.snr_db = 48.;
        assert!(Bypass::assess(&m).require_clean().is_err());
        m.correlation = 0.999;
        assert!(Bypass::assess(&m).require_clean().is_ok());
    }
}
