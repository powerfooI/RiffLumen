//! Map the preset schema to visual categories at the application boundary.
use rifflumen::preset::Kind;
use rifflumen_ui::{theme::*, PedalShape};

pub fn shape(k: Kind) -> PedalShape {
    use Kind::*;
    match k {
        Brit2204 | Stack | Crunch | Strike | Nam => PedalShape::Amp,
        Speaker | Ir | V30 => PedalShape::Cabinet,
        Wah | MagicWah | Volume => PedalShape::Expression,
        _ => PedalShape::Stomp,
    }
}

pub fn family(k: Kind) -> (&'static str, u32) {
    use Kind::*;
    match k {
        Gate | CustomGate | Compressor | Limiter | Swell => ("DYN", BLUE),
        GreenDrive | Distortion | Overdrive => ("DRV", 0x6fda93),
        Crunch | Strike | Brit2204 | Stack | Nam => ("AMP", GOLD),
        Speaker | Ir | V30 => ("CAB", 0xe2bf87),
        Tilt | Eq | Peq | Peak | Wah | MagicWah | Sweep => ("FLT", 0xf88c83),
        Chorus | Phaser | Tremolo | Flanger | Doubler | Pitch | Voices => ("MOD", 0xf898ca),
        Echo | Delay | Tape | StereoDelay | DualDelay => ("DLY", MINT),
        Reverb | Concert => ("REV", LILAC),
        Pan | Volume | Gain => ("VOL", 0xabb9cc),
    }
}
