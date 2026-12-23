//! RiffLumen's host-independent guitar processor. See [preset] and [Rack].
pub mod cab_mix;
mod cabinet;
pub use cabinet::{inspect_ir, IrInfo};
mod crunch;
mod diagnostic;
pub use diagnostic::Diagnostic;
pub mod dsp;
pub mod preset;
mod strike;
pub mod wav;

pub use dsp::{Format, Frame, Rack};
pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error + Send + Sync>>;
pub mod i18n;
pub mod library;
pub mod live;
pub mod practice;
pub mod spectrum;
pub mod tone_match;

#[cfg(feature = "audio-devices")]
pub mod audio;
pub mod editor;

#[cfg(feature = "audio-devices")]
pub mod midi;

#[cfg(feature = "audio-devices")]
pub mod session;

#[cfg(feature = "audio-devices")]
pub mod persistence;
