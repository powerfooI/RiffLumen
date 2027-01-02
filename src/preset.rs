//! Serializable control-plane model. A preset never contains audio buffers,
//! device selections, or a frontend's cursor state.
use crate::Result;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

mod bindings;
mod scenes;
pub use scenes::{PedalScene, Scene, SCENES};

pub const MAX_PEDALS: usize = 32;
pub const MAX_PARAMS: usize = 14;
pub const LANES: [&str; 3] = ["A", "B", "POST"];

#[derive(Clone, Copy, Debug)]
pub struct Parameter {
    pub name: &'static str,
    pub unit: &'static str,
    pub min: i16,
    pub max: i16,
    pub default: i16,
    pub step: i16,
}

impl Parameter {
    pub(crate) fn contains(self, value: impl Into<i32>) -> bool {
        (i32::from(self.min)..=i32::from(self.max)).contains(&value.into())
    }
}

const fn param(
    name: &'static str,
    unit: &'static str,
    min: i16,
    max: i16,
    default: i16,
    step: i16,
) -> Parameter {
    Parameter {
        name,
        unit,
        min,
        max,
        default,
        step,
    }
}
const fn pct(name: &'static str, default: i16) -> Parameter {
    param(name, "%", 0, 100, default, 1)
}
const fn db(name: &'static str, default: i16) -> Parameter {
    param(name, "dB", -18, 18, default, 1)
}
pub(crate) const INPUT_TRIM: Parameter = param("Input", "dB", -24, 24, 0, 1);
pub(crate) const OUTPUT_LEVEL: Parameter = param("Level", "dB", -48, 24, 0, 1);
pub(crate) const BLEND: Parameter = pct("B mix", 50);
pub(crate) const RETURN_LEVEL: Parameter = param("Level", "dB", -24, 12, 0, 1);
pub(crate) const RETURN_PAN: Parameter = param("Pan", "%", -100, 100, 0, 1);
pub(crate) const RETURN_DELAY: Parameter = param("Delay", "smp", 0, 2048, 0, 1);
pub(crate) const CROSSOVER: Parameter = param("Crossover", "Hz", 40, 12000, 800, 1);

const DRIVE: Parameter = param("Drive", "dB", -36, 18, 0, 1);
const LEVEL: Parameter = db("Level", 0);
const RATE: Parameter = param("Rate", "mHz", 50, 8000, 500, 50);
const DEPTH: Parameter = pct("Depth", 60);
const MIX: Parameter = pct("Mix", 35);
const FEEDBACK: Parameter = param("Feedback", "%", 0, 85, 28, 1);
const RELEASE: Parameter = param("Release", "ms", 10, 600, 120, 5);
const THRESHOLD: Parameter = param("Threshold", "dB", -80, 0, -52, 1);

// Stable selector indices on disk. Append new voices after existing ones.
pub(crate) const BRIT_STUDIO: i16 = 8;
pub(crate) const STUDIO_4X12: i16 = 16;

// Single source of truth for value ranges, defaults, editor and MIDI labels.
macro_rules! catalog {
    ($($kind:ident => $name:literal [$($param:expr),*]),* $(,)?) => {
        #[derive(Serialize, Deserialize, Copy, Clone, PartialEq, Eq, Debug)]
        #[serde(rename_all="snake_case")]
        pub enum Kind { $($kind),* }
        impl Kind {
            pub const ALL: &'static [Kind] = &[$(Self::$kind),*];
            pub fn name(self) -> &'static str {match self {$(Self::$kind => $name),*}}
            pub fn parameters(self) -> &'static [Parameter] {
                match self {$(Self::$kind => { const P: &[Parameter] = &[$($param),*]; P }),*}
            }
        }
    };
}
catalog! {
    Gate => "Noise Gate" [THRESHOLD, RELEASE, param("Range","dB",6,80,55,1)],
    Compressor => "Compressor" [param("Threshold","dB",-60,0,-24,1),param("Ratio",":1",1,20,4,1),db("Makeup",4)],
    Overdrive => "Overdrive" [param("Gain","dB",0,42,19,1),pct("Tone",55),db("Level",-6)],
    Distortion => "Distortion" [param("Gain","dB",0,60,32,1),pct("Tone",48),db("Level",-8)],
    Crunch => "Classic Amp" [DRIVE, LEVEL],
    Strike => "British 800" [DRIVE, LEVEL],
    Nam => "NAM" [DRIVE, LEVEL, param("Engine","",0,2,0,1)],
    Ir => "Cabinet IR" [param("Level","dB",-48,18,0,1),param("Length","",0,3,0,1),param("Dedup","",0,1,0,1)],
    Gain => "Gain" [param("Trim","dB",-36,18,0,1)],
    Tilt => "Tone" [pct("Tilt",50)],
    Eq => "3 Band EQ" [db("120 Hz",0),db("800 Hz",0),db("3.2 kHz",0)],
    Peq => "4 Band PEQ" [
        param("B1 Freq","Hz",20,20000,100,1),db("B1 Gain",0),param("B1 Q","×0.1",2,100,10,1),
        param("B2 Freq","Hz",20,20000,400,1),db("B2 Gain",0),param("B2 Q","×0.1",2,100,10,1),
        param("B3 Freq","Hz",20,20000,1600,1),db("B3 Gain",0),param("B3 Q","×0.1",2,100,10,1),
        param("B4 Freq","Hz",20,20000,6400,1),db("B4 Gain",0),param("B4 Q","×0.1",2,100,10,1),
        param("Low Cut","Hz",19,2000,19,1),param("High Cut","Hz",2000,20001,20001,1)
    ],
    Peak => "Parametric EQ" [param("Freq","Hz",30,16000,1000,10),db("Gain",0),param("Q","×0.1",2,100,10,1)],
    Wah => "Wah" [pct("Pedal",50),param("Q","×0.1",4,80,23,1),MIX],
    Chorus => "Chorus" [RATE,DEPTH,MIX],
    Flanger => "Flanger" [RATE,DEPTH,MIX],
    Phaser => "Phaser" [RATE,DEPTH,MIX],
    Tremolo => "Tremolo" [param("Rate","mHz",50,15000,4200,50),DEPTH,pct("Spread",25)],
    Pitch => "Pitch Shift" [param("Shift","st",-24,24,-12,1),pct("Mix",100)],
    Doubler => "Doubler" [param("Width","ms",4,45,18,1),MIX],
    Echo => "Twin Echo" [pct("Mix",55)],
    Delay => "Delay" [param("Time","ms",10,2000,375,5),FEEDBACK,pct("Mix",25)],
    Tape => "Tape Echo" [param("Time","ms",10,2000,500,5),FEEDBACK,pct("Mix",20)],
    Reverb => "Room" [pct("Decay",52),pct("Damping",50),pct("Mix",18)],
    Pan => "Pan" [param("Pan","%",-100,100,0,1), LEVEL],
    Limiter => "Limiter" [param("Ceiling","dB",-24,0,-1,1), RELEASE],
    CustomGate => "Custom Gate" [pct("Threshold",35),pct("Attack",25),pct("Release",60)],
    MagicWah => "Magic Wah" [pct("Range",50),pct("Q",50),pct("Volume",50),pct("Position",100)],
    GreenDrive => "Green Drive" [pct("Gain",0),pct("Tone",80),pct("Volume",60)],
    Brit2204 => "Brit 2204" [pct("Gain",50),pct("Presence",60),pct("Master",50),
        pct("Bass",50),pct("Middle",30),pct("Treble",50)],
    V30 => "V30 4x12" [pct("Volume",50),param("Low Cut","Hz",19,2000,19,1),
        param("High Cut","Hz",2000,20001,20001,1)],
    Volume => "Volume" [pct("Volume",100)],
    DualDelay => "Dual Delay" [param("Tempo","BPM",40,300,120,1),pct("FB L",30),pct("Mix",13),
        pct("FB R",40),pct("L to R",10),pct("R to L",10),
        param("Low Cut","Hz",100,1000,400,10),param("High Cut","Hz",1000,10000,10000,100),pct("Level",50)],
    Concert => "Concert" [param("Pre Delay","ms",0,300,60,1),pct("Decay",45),pct("Mix",18),
        pct("Low Damp",75),pct("Hi Damp",50),pct("Mod",50)],
    Stack => "Amp Stack" [pct("Gain",35),pct("Presence",50),pct("Master",50),
        pct("Bass",50),pct("Middle",50),pct("Treble",50),param("Voice","",0,BRIT_STUDIO,1,1)],
    Speaker => "Speaker" [pct("Volume",50),param("Low Cut","Hz",19,2000,19,1),
        param("High Cut","Hz",2000,20001,20001,1),param("Cabinet","",0,STUDIO_4X12,2,1),
        param("Mic","",0,3,0,1),param("Position","",0,5,0,1)],
    StereoDelay => "Stereo Delay" [param("Time L","ms",10,2000,500,1),param("Feedback","%",0,90,28,1),pct("Mix",18),
        param("Time R","ms",10,2000,375,1),pct("Tone",70),pct("Mod",0),param("Mode","",0,3,0,1),pct("Level",50)],
    Swell => "Auto Swell" [param("Attack","ms",5,2000,300,5),pct("Curve",50),THRESHOLD],
    Sweep => "Auto Filter" [pct("Sense",40),pct("Freq",40),pct("Resonance",45),MIX,
        param("Step","mHz",0,12000,0,50)],
    Voices => "Harmonizer" [param("Voice 1","st",-24,24,12,1),pct("Level 1",30),
        param("Voice 2","st",-24,24,-12,1),pct("Level 2",30),
        param("Voice 3","st",-24,24,7,1),pct("Level 3",0),MIX],
}

impl Kind {
    pub(crate) fn has_trail(self) -> bool {
        matches!(
            self,
            Self::Echo
                | Self::Delay
                | Self::Tape
                | Self::DualDelay
                | Self::StereoDelay
                | Self::Reverb
                | Self::Concert
        )
    }
    /// Discrete settings which require preparing a new processor off the audio thread.
    pub fn choices(self, param: usize) -> &'static [&'static str] {
        match (self, param) {
            (Self::Stack, 6) => &[
                "British",
                "Clean",
                "Chime",
                "Vintage",
                "Hot",
                "Modern",
                "Bass",
                "Jazz",
                "Brit Studio",
            ],
            (Self::Speaker, 3) => &[
                "1x10",
                "1x12",
                "2x12",
                "Blue 2x12",
                "4x10",
                "Green 4x12",
                "UK 4x12",
                "US 4x12",
                "Bass 2x10",
                "Bass 4x10",
                "Dread",
                "Orchestra",
                "Jumbo",
                "Concert",
                "Mandolin",
                "Upright",
                "Studio 4x12",
            ],
            (Self::Speaker, 4) => &["Dynamic", "Ribbon", "Condenser", "Room"],
            (Self::Speaker, 5) => &["Center", "Cap", "Cone", "Edge", "Off axis", "Far"],
            (Self::StereoDelay, 6) => &["Stereo", "Ping Pong", "Reverse", "Four Tap"],
            (Self::Nam, 2) => &["Auto", "Fast", "Reference"],
            (Self::Ir, 1) => &["Full", "8192", "2048", "512"],
            (Self::Ir, 2) => &["Off", "On"],
            _ => &[],
        }
    }
    /// Some filter endpoints explicitly disable the filter.
    pub fn off_value(self, param: usize) -> Option<i16> {
        match (self, param) {
            (Self::Peq, 12) | (Self::Speaker | Self::V30, 1) => Some(self.parameters()[param].min),
            (Self::Peq, 13) | (Self::Speaker | Self::V30, 2) => Some(self.parameters()[param].max),
            _ => None,
        }
    }
    pub fn needs_file(self) -> bool {
        matches!(self, Self::Nam | Self::Ir)
    }
    pub fn supports_pick_response(self) -> bool {
        matches!(self, Self::GreenDrive | Self::Brit2204 | Self::Stack)
    }
    pub fn is_head(self) -> bool {
        matches!(
            self,
            Self::Nam | Self::Crunch | Self::Strike | Self::Brit2204 | Self::Stack
        )
    }
}

/// A measured stage at the pedal's default knob positions. The input trim
/// belongs to the measurement, so it survives edits, scene changes and reset.
#[derive(Serialize, Deserialize, Clone, Copy, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Capture {
    pub input_db: i16,
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Pedal {
    pub kind: Kind,
    #[serde(default, skip_serializing_if = "unassigned")]
    pub scenes: [Option<PedalScene>; SCENES],
    pub enabled: bool,
    /// Existing v1 pedals keep their three entries, including padding.
    pub values: Vec<i16>,
    #[serde(default, skip_serializing_if = "crate::dsp::peq::Voicing::is_default")]
    pub voicing: crate::dsp::peq::Voicing,
    /// Optional gain staging, shared across scenes like the physical pedal.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub pick_response: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub capture: Option<Capture>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub file: Option<PathBuf>,
    /// Original v1 bindings: first three knobs, then the footswitch.
    #[serde(default, skip_serializing_if = "unassigned")]
    pub midi: [Option<u8>; 4],
    #[serde(default, with = "bindings", skip_serializing_if = "unassigned")]
    pub extra_midi: [Option<u8>; MAX_PARAMS - 3],
    /// Optional heel and toe values in the parameter's native units.
    #[serde(default, with = "bindings", skip_serializing_if = "unassigned")]
    pub expression: [Option<[i16; 2]>; MAX_PARAMS],
}
fn unassigned<T, const N: usize>(v: &[Option<T>; N]) -> bool {
    v.iter().all(Option::is_none)
}
impl Pedal {
    pub fn new(kind: Kind) -> Self {
        let mut values = vec![0; kind.parameters().len().max(3)];
        for (dst, p) in values.iter_mut().zip(kind.parameters()) {
            *dst = p.default;
        }
        Self {
            kind,
            scenes: Default::default(),
            enabled: true,
            values,
            voicing: Default::default(),
            pick_response: false,
            capture: None,
            file: None,
            midi: [None; 4],
            extra_midi: [None; MAX_PARAMS - 3],
            expression: [None; MAX_PARAMS],
        }
    }
    pub fn asset(kind: Kind, path: PathBuf) -> Self {
        Self {
            file: Some(path),
            ..Self::new(kind)
        }
    }
    pub fn captured(kind: Kind, path: PathBuf, input_db: i16) -> Self {
        Self {
            capture: Some(Capture { input_db }),
            ..Self::asset(kind, path)
        }
    }
    /// The library stores files by format, while the editor uses the pedal's role.
    pub fn asset_kind(&self) -> Option<Kind> {
        match (self.kind, self.capture) {
            (Kind::GreenDrive | Kind::Brit2204, Some(_)) => Some(Kind::Nam),
            (Kind::V30, Some(_)) => Some(Kind::Ir),
            (kind, None) if kind.needs_file() => Some(kind),
            _ => None,
        }
    }
    /// Raw imports are identified by filename. A measured stage already
    /// has a pedal name, and its file may just be a content hash.
    pub fn display_file(&self) -> Option<&Path> {
        self.file.as_deref().filter(|_| self.capture.is_none())
    }

    pub fn with(mut self, values: &[i16]) -> Self {
        for (i, v) in values.iter().enumerate() {
            self.set(i, *v);
        }
        self
    }
    pub fn set(&mut self, index: usize, value: i16) {
        if let Some(p) = self.kind.parameters().get(index) {
            self.values[index] = value.clamp(p.min, p.max);
        }
    }
    pub fn cc(&self, index: usize) -> Option<u8> {
        if index < 3 {
            self.midi[index]
        } else {
            self.extra_midi.get(index - 3).copied().flatten()
        }
    }
    pub fn bind(&mut self, index: usize, number: u8) {
        if index < 3 {
            self.midi[index] = Some(number);
        } else if let Some(slot) = self.extra_midi.get_mut(index - 3) {
            *slot = Some(number);
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Branch {
    pub db: i16,
    pub pan: i16,
    pub delay: u16,
    pub invert: bool,
}

#[derive(Serialize, Deserialize, Clone, Copy, Default, PartialEq, Eq, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Routing {
    /// Number of A slots ahead of the split. Clamped to A's current length.
    pub prefix: u8,
    /// Low band to A and high band to B. Zero duplicates the full spectrum.
    pub hz: u16,
    pub branches: [Branch; 2],
}
impl Routing {
    pub fn inactive(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[serde(deny_unknown_fields)]
pub struct Preset {
    #[serde(default, skip_serializing_if = "Routing::inactive")]
    pub routing: Routing,
    pub version: u8,
    #[serde(default, skip_serializing_if = "unassigned")]
    pub scenes: [Option<Scene>; SCENES],
    #[serde(default, skip_serializing_if = "unassigned")]
    pub scene_cc: [Option<u8>; SCENES],
    pub name: String,
    pub input_db: i16,
    pub level_db: i16,
    /// B's share of the linear parallel mix. With B empty, A passes at unity.
    pub blend: u8,
    /// Parallel paths A and B, followed by the common serial bus.
    pub lanes: [Vec<Pedal>; 3],
}

impl Preset {
    pub fn empty(name: &str) -> Self {
        Self {
            version: 1,
            routing: Routing::default(),
            scene_cc: [None; SCENES],
            scenes: Default::default(),
            name: name.to_owned(),
            input_db: 0,
            level_db: 0,
            blend: 50,
            lanes: Default::default(),
        }
    }
    /// Older v1 files can retain a count larger than the current A lane.
    /// Keep them readable and edit from the same split point the rack uses.
    pub fn shared_slots(&self) -> usize {
        usize::from(self.routing.prefix).min(self.lanes[0].len())
    }
    pub fn pedals(&self) -> impl Iterator<Item = &Pedal> {
        self.lanes.iter().flatten()
    }
    pub fn validate(&self) -> Result<()> {
        if self.version != 1 {
            return Err(format!("Unsupported preset version {}", self.version).into());
        }
        if self.name.trim().is_empty()
            || self.name.len() > 160
            || self.name.chars().any(char::is_control)
        {
            return Err("Invalid preset name".into());
        }
        if !INPUT_TRIM.contains(self.input_db)
            || !OUTPUT_LEVEL.contains(self.level_db)
            || !BLEND.contains(self.blend)
        {
            return Err("Preset level or blend out of range".into());
        }
        if self.pedals().count() > MAX_PEDALS {
            return Err(format!("Maximum {MAX_PEDALS} pedals").into());
        }
        let r = self.routing;
        if r.prefix as usize > MAX_PEDALS
            || (r.hz != 0 && !CROSSOVER.contains(r.hz))
            || r.branches.iter().any(|b| {
                !RETURN_LEVEL.contains(b.db)
                    || !RETURN_PAN.contains(b.pan)
                    || !RETURN_DELAY.contains(b.delay)
            })
        {
            return Err("Invalid parallel routing".into());
        }
        self.validate_scenes()?;
        for pedal in self.pedals() {
            if pedal.pick_response && !pedal.kind.supports_pick_response() {
                return Err("Unexpected pick response setting".into());
            }
            if pedal.kind != Kind::Peq && !pedal.voicing.is_default() {
                return Err("Unexpected EQ settings".into());
            }
            let count = pedal.kind.parameters().len();
            if count > MAX_PARAMS || pedal.values.len() != count.max(3) {
                return Err(format!("{}: invalid parameter count", pedal.kind.name()).into());
            }
            if pedal
                .midi
                .iter()
                .chain(&pedal.extra_midi)
                .flatten()
                .any(|&cc| cc >= 120)
            {
                return Err("MIDI CC must be 0–119".into());
            }
            for (i, range) in pedal.expression.iter().enumerate() {
                if let Some(ends) = range {
                    if pedal.cc(i).is_none()
                        || !pedal
                            .kind
                            .parameters()
                            .get(i)
                            .is_some_and(|p| ends.iter().all(|x| (p.min..=p.max).contains(x)))
                    {
                        return Err("Invalid expression range".into());
                    }
                }
            }
            let asset = pedal.asset_kind();
            if let Some(capture) = pedal.capture {
                let ext = match asset {
                    Some(Kind::Nam) if (DRIVE.min..=DRIVE.max).contains(&capture.input_db) => "nam",
                    Some(Kind::Ir) if capture.input_db == 0 => "wav",
                    _ => return Err("Invalid captured pedal or calibration".into()),
                };
                if !pedal
                    .file
                    .as_ref()
                    .and_then(|path| path.extension())
                    .is_some_and(|s| s.eq_ignore_ascii_case(ext))
                {
                    return Err(format!("{}: expected a .{ext} capture", pedal.kind.name()).into());
                }
            }
            if asset.is_some() != pedal.file.is_some()
                || pedal
                    .file
                    .as_ref()
                    .is_some_and(|p| p.as_os_str().is_empty())
            {
                return Err(format!("{}: invalid asset", pedal.kind.name()).into());
            }
            for (v, p) in pedal.values.iter().zip(pedal.kind.parameters()) {
                if !(p.min..=p.max).contains(v) {
                    return Err(
                        format!("{} parameter {} out of range", pedal.kind.name(), p.name).into(),
                    );
                }
            }
        }
        Ok(())
    }
    pub(crate) fn same_topology(&self, other: &Self) -> bool {
        self.routing == other.routing
            && self.lanes.iter().zip(&other.lanes).all(|(a, b)| {
                a.len() == b.len()
                    && a.iter().zip(b).all(|(x, y)| {
                        x.kind == y.kind
                            && x.file == y.file
                            && x.capture == y.capture
                            && x.pick_response == y.pick_response
                            && x.values
                                .iter()
                                .zip(&y.values)
                                .enumerate()
                                .all(|(i, (a, b))| a == b || x.kind.choices(i).is_empty())
                    })
            })
    }
    pub fn external(nam: Option<&Path>, ir: Option<&Path>, echo: bool) -> Self {
        let mut p = Self::empty("EXTERNAL");
        let path = &mut p.lanes[0];
        path.push(nam.map_or_else(
            || Pedal::new(Kind::Gain),
            |f| Pedal::asset(Kind::Nam, f.into()),
        ));
        if let Some(f) = ir {
            path.push(Pedal::asset(Kind::Ir, f.into()));
        }
        path.push(Pedal::new(Kind::Tilt));
        p.lanes[2].push(Pedal {
            enabled: echo,
            ..Pedal::new(Kind::Echo)
        });
        p
    }
}

// The USB comparisons called for more drive. Stop at +18 dB to keep
// at least two thirds of the original soft-to-normal pluck contrast.
pub const STRIKE_INPUT_DB: i16 = 18;
const STRIKE_LEVEL_DB: i16 = -4;
pub const STRIKE_TEMPO_BPM: i16 = 170;

pub const FACTORY: [&str; 10] = [
    "CLEAN", "CRUNCH", "LEAD", "SPACE", "STRIKE", "BASS DI", "GLASS", "HEAVY", "SWELL", "DUAL",
];
pub fn factory(index: usize) -> Preset {
    use Kind::*;
    let index = if index < FACTORY.len() { index } else { 1 };
    let mut p = Preset::empty(FACTORY[index]);
    let a = &mut p.lanes[0];
    let pedal = Pedal::new;
    match index {
        0..=3 => {
            // Compensation measured with the same DI, independent of master gain.
            let (drive, tone, echo, on, trim) = [
                (-31, 57, 32, false, 8),
                (-3, 53, 55, false, 1),
                (6, 47, 24, true, -2),
                (-20, 41, 55, true, 1),
            ][index];
            p.level_db = trim;
            a.push(pedal(Crunch).with(&[drive]));
            a.push(pedal(Tilt).with(&[tone]));
            p.lanes[2].push(Pedal {
                enabled: on,
                ..pedal(Echo).with(&[echo])
            });
        }
        4 => {
            // A00-1 wraps its serial chain onto row B. Here B is parallel,
            // so delay and hall go on the serial POST bus.
            a.extend([
                pedal(CustomGate),
                Pedal {
                    enabled: false,
                    ..pedal(MagicWah)
                },
                pedal(GreenDrive),
                pedal(Brit2204).with(&[50, 60, 50, 40, 45]),
                pedal(V30),
                pedal(Volume),
            ]);
            // Leave the individual pedals at their original defaults. The
            // linked AMBI control rounds 10% delay to 14% hall.
            p.lanes[2] = vec![
                pedal(DualDelay).with(&[STRIKE_TEMPO_BPM, 30, 10]),
                pedal(Concert).with(&[60, 45, 14]),
            ];
            p.input_db = STRIKE_INPUT_DB;
            p.level_db = STRIKE_LEVEL_DB;
        }
        5 => {
            a.extend([
                pedal(Compressor).with(&[-22, 3, 3]),
                pedal(Eq).with(&[2, 0, 1]),
            ]);
            p.lanes[1] = vec![
                pedal(Overdrive).with(&[14, 35, -6]),
                pedal(Crunch).with(&[-13]),
            ];
            p.blend = 25;
            p.level_db = 5;
        }
        6 => {
            a.extend([
                pedal(Compressor),
                pedal(Crunch).with(&[-32]),
                pedal(Tilt).with(&[63]),
            ]);
            p.lanes[2] = vec![pedal(Chorus), pedal(Reverb).with(&[72, 35, 28])];
            p.level_db = 14;
        }
        7 => {
            a.extend([
                pedal(Gate).with(&[-49, 155]),
                pedal(Overdrive).with(&[10, 56, -5]),
                pedal(Strike).with(&[5]),
                pedal(Eq).with(&[0, -2, 0]),
            ]);
            p.lanes[2] = vec![pedal(Doubler)];
            p.level_db = -1;
        }
        8 => {
            a.extend([
                pedal(Crunch).with(&[-24]),
                pedal(Tremolo).with(&[2200, 62, 78]),
            ]);
            p.lanes[2] = vec![
                pedal(Delay).with(&[480, 48, 38]),
                pedal(Reverb).with(&[82, 55, 34]),
            ];
            p.level_db = 4;
        }
        _ => {
            a.extend([pedal(Crunch).with(&[-10]), pedal(Pan).with(&[-78])]);
            p.lanes[1] = vec![pedal(Strike), pedal(Pan).with(&[78])];
            p.lanes[2] = vec![pedal(Delay).with(&[320, 20, 14]), pedal(Reverb)];
            p.level_db = 5;
        }
    }
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prepared_choices_are_persistent_and_require_rebuilding() {
        let old = Preset::external(
            Some(Path::new("head.nam")),
            Some(Path::new("cab.wav")),
            false,
        );
        for (idx, knob, choices) in [
            (0, 2, &["Auto", "Fast", "Reference"][..]),
            (1, 1, &["Full", "8192", "2048", "512"]),
            (1, 2, &["Off", "On"]),
        ] {
            let mut p = old.clone();
            let fx = &mut p.lanes[0][idx];
            assert_eq!(fx.values[knob], 0);
            assert_eq!(fx.kind.choices(knob), choices);
            fx.set(knob, 1);
            assert!(!old.same_topology(&p));
            let restored: Preset =
                serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
            restored.validate().unwrap();
            assert_eq!(restored, p);
            p.lanes[0][idx].set(0, -6);
            assert!(restored.same_topology(&p));
        }
    }
}
