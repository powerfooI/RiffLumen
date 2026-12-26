#![doc = include_str!("../README.md")]
mod brand;
mod components;
mod controls;
mod curve;
mod drawing;
mod feedback;
mod icon;
mod input;
mod instruments;
mod names;
mod pedal;
mod speaker;
pub use speaker::speaker;
pub mod theme;

pub use brand::{logo, BrandAssets};
pub use components::{
    button, col, dialog, dialog_panel, divider, dropdown, emblem, heading, keycap, label, mono,
    panel, row, segments, shortcut, shortcut_switch, strong, switch, ButtonLabel, MenuEvent,
};
pub use controls::{fader, knob, scrubber, slider, ValueControl};
pub use curve::{Curve, CurveEvent, Handle};
pub use drawing::{grille, tuning_scale};
pub use feedback::{
    anchored_menu, context_menu, menu_item, shortcut_tooltip, toast, tooltip, Prompt,
};
pub use icon::Icon;
pub use input::TextInput;
pub use instruments::{level_meter, tuner, waveform, Pitch, Tuning};
pub use names::{name, name_block, name_with_detail};
pub use pedal::{pedal_icon, Pedal, PedalShape};
