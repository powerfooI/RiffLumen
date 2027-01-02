//! Recoverable control-plane failures. Frontends can translate these without
//! parsing strings or losing error details supplied by an audio driver.
use std::{error::Error, fmt};

#[derive(Debug)]
#[non_exhaustive]
pub enum Diagnostic {
    EmptySlot(usize),
    StreamFailed,
    TrackRead,
    LowDiskSpace,
    RecordingLimit,
    DamagedRecording,
    DecoderBusy,
    DecoderStopped,
    MonitorRequired,
    AnalysisFailed,
    ClipFormat(u32, u32),
    MatchRate(u32),
    MatchAlignment,
    MatchDrift,
    MatchQuiet,
    MatchPeak,
    MatchClipped,
    MatchPassage,
    ReferenceFormat,
    ReferenceTimeout,
    ReferenceInterrupted,
    CalibrationBypassed,
    CalibrationMonitorRequired,
    PlaybackMonitorRequired,
    TrackRequired,
    TakeRequired,
    RecordingActive,
    LoopNotEmpty,
    LoopNotStopped,
    LoopDirection,
    InvalidSession,
    PresetChanged,
    PresetNameTaken,
    SetlistFull,
    PedalLimit,
    BindingRequired,
    ControllerConflict,
    EmptyScene,
    ScenesInUse,
    CallbackTimeout,
    MonitorStopped,
    InvalidInput,
    InvalidOutput,
    #[cfg(windows)]
    AsioPair,
    #[cfg(windows)]
    AsioSwitch,
    NoInput,
    NoOutput,
    SwitchInput(Box<dyn Error + Send + Sync>),
    SwitchOutput(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySlot(n) => {
                write!(f, "User {n} is empty.")
            }
            Self::DecoderBusy => f.write_str("Wait for the current track to load."),
            Self::DecoderStopped => f.write_str("Track decoder stopped unexpectedly."),
            Self::MonitorRequired => f.write_str("Start monitoring before recording."),
            Self::ClipFormat(lo, hi) => write!(
                f,
                "Expected mono or stereo WAV at 32–192 kHz, {lo}–{hi} ms."
            ),
            Self::MatchRate(hz) => write!(f, "Both WAVs must use the session rate of {hz} Hz."),
            Self::MatchAlignment => {
                f.write_str("Cannot align takes. Use the same audible DI performance.")
            }
            Self::MatchDrift => {
                f.write_str("The final passage is out of sync. Use the same unedited take.")
            }
            Self::MatchQuiet => f.write_str("Too quiet for loudness matching."),
            Self::MatchPeak => f.write_str("Lower the rack gain before matching."),
            Self::MatchClipped => {
                f.write_str("Clipped DI or target. Lower the source gain and record again.")
            }
            Self::ReferenceFormat => f.write_str("Check the input format and session sample rate."),
            Self::ReferenceTimeout => {
                f.write_str("Capture timed out. Check the DI channel and play again.")
            }
            Self::ReferenceInterrupted => {
                f.write_str("Input interrupted. Incomplete reference discarded.")
            }
            Self::MatchPassage => {
                f.write_str("Play in both halves of the take. Vary your picking strength.")
            }
            Self::AnalysisFailed => f.write_str("Loudness analysis failed."),
            Self::CalibrationBypassed => f.write_str("Turn off bypass before calibration."),
            Self::CalibrationMonitorRequired => f.write_str("Start monitoring before calibration."),
            Self::PlaybackMonitorRequired => f.write_str("Start monitoring before playback."),
            Self::TrackRequired => f.write_str("Choose a track or take."),
            Self::TakeRequired => f.write_str("Record a take before reamping."),
            Self::RecordingActive => f.write_str("Finish recording first."),
            Self::LoopNotEmpty => f.write_str("Clear the loop before changing the recording tap."),
            Self::LoopNotStopped => f.write_str("Stop the loop before exporting."),
            Self::LoopDirection => {
                f.write_str("Return to forward playback at normal speed before overdubbing.")
            }
            Self::PedalLimit => f.write_str("Effect chain full."),
            Self::BindingRequired => {
                f.write_str("Assign a controller before setting an expression range.")
            }
            Self::ControllerConflict => {
                f.write_str("Controller already assigned to an incompatible target.")
            }
            Self::EmptyScene => f.write_str("Empty scene."),
            Self::ScenesInUse => f.write_str("Clear stored scenes before creating a new bank."),
            Self::PresetChanged => {
                f.write_str("The saved preset changed or is missing. Save a copy instead.")
            }
            Self::PresetNameTaken => f.write_str("Name already in use. Choose a different name."),
            Self::InvalidSession => f.write_str("Invalid session file"),
            Self::SetlistFull => f.write_str("Setlist full."),
            Self::LowDiskSpace => f.write_str("Low disk space. Free up space before recording."),
            Self::RecordingLimit => f.write_str("WAV size limit reached. Start a new take."),
            Self::DamagedRecording => {
                f.write_str("Recording is incomplete or contains invalid samples.")
            }
            Self::TrackRead => {
                f.write_str("Track read failed. Playback stopped. Reload the track.")
            }
            Self::StreamFailed => f.write_str("Audio stream failed."),
            Self::CallbackTimeout => f.write_str("Timed out waiting for the audio device."),
            Self::MonitorStopped => {
                f.write_str("Audio stream failed. Monitoring stopped. Check your interface.")
            }
            Self::InvalidInput => f.write_str("Invalid input device."),
            Self::InvalidOutput => f.write_str("Invalid output device."),
            #[cfg(windows)]
            Self::AsioPair => f.write_str("Select the same ASIO driver for input and output."),
            #[cfg(windows)]
            Self::AsioSwitch => f.write_str("Stop audio before changing ASIO drivers."),
            Self::NoInput => f.write_str("No input device available."),
            Self::NoOutput => f.write_str("No output device available."),
            Self::SwitchInput(e) => {
                write!(f, "Could not switch inputs. Kept the previous device. {e}")
            }
            Self::SwitchOutput(e) => {
                write!(f, "Could not switch outputs. Kept the previous device. {e}")
            }
        }
    }
}

impl Error for Diagnostic {
    fn source(&self) -> Option<&(dyn Error + 'static)> {
        match self {
            Self::SwitchInput(e) | Self::SwitchOutput(e) => Some(e.as_ref()),
            _ => None,
        }
    }
}
