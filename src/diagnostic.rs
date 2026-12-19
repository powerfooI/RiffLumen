//! Recoverable control-plane failures. Frontends can translate these without
//! parsing strings or losing error details supplied by an audio driver.
use std::{error::Error, fmt};

#[derive(Debug)]
#[non_exhaustive]
pub enum Diagnostic {
    EmptySlot(usize),
    StreamFailed,
    TrackRead,
    DecoderBusy,
    DecoderStopped,
    MonitorRequired,
    CallbackTimeout,
    MonitorStopped,
    InvalidInput,
    InvalidOutput,
    NoInput,
    NoOutput,
    SwitchInput(Box<dyn Error + Send + Sync>),
    SwitchOutput(Box<dyn Error + Send + Sync>),
}

impl fmt::Display for Diagnostic {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptySlot(n) => {
                write!(f, "User {n} is empty. Press S, then Tab to select a slot.")
            }
            Self::DecoderBusy => f.write_str("Wait for the current track to load."),
            Self::DecoderStopped => f.write_str("Track decoder stopped unexpectedly."),
            Self::MonitorRequired => f.write_str("Press Space to monitor before recording."),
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
