//! Read only descriptive fields for browsing. Loading and DSP validation
//! still go through the NAM engine at audition/apply time.
use serde::Deserialize;
use std::{fs, path::Path};

#[derive(Default, Deserialize)]
pub struct ModelInfo {
    #[serde(default)]
    pub architecture: String,
    pub sample_rate: Option<f64>,
    pub metadata: Option<Metadata>,
}

#[derive(Default, Deserialize)]
pub struct Metadata {
    pub name: Option<String>,
    pub modeled_by: Option<String>,
    pub gear_make: Option<String>,
    pub gear_model: Option<String>,
    pub gear_type: Option<String>,
    pub tone_type: Option<String>,
    pub input_level_dbu: Option<f32>,
    pub output_level_dbu: Option<f32>,
    pub loudness: Option<f32>,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
}

impl ModelInfo {
    pub(super) fn read(path: &Path) -> Option<Self> {
        if fs::metadata(path).ok()?.len() > 64 << 20 {
            return None;
        }
        serde_json::from_slice(&fs::read(path).ok()?).ok()
    }
    pub fn kind(&self) -> &'static str {
        let gear = self
            .metadata
            .as_ref()
            .and_then(|m| m.gear_type.as_deref())
            .unwrap_or_default();
        match gear.to_lowercase().replace(['_', '-'], " ").as_str() {
            "full rig" | "amp + cab" | "amp and cab" | "amp+cab" | "amp + cabinet" => "Full Rig",
            "amp" | "amp only" | "amp head" | "head" | "amplifier" => "Amp Only",
            "pedal" | "stompbox" => "Pedal",
            "preamp" => "Preamp",
            _ => "Unknown",
        }
    }
    pub fn description(&self) -> String {
        let Some(m) = &self.metadata else {
            return String::new();
        };
        [
            &m.name,
            &m.modeled_by,
            &m.gear_make,
            &m.gear_model,
            &m.tone_type,
        ]
        .into_iter()
        .flatten()
        .chain(m.tags.iter().flatten())
        .map(|s| s.as_str())
        .collect::<Vec<_>>()
        .join("  ·  ")
    }
    pub fn keywords(&self) -> String {
        let mut s = format!(
            "{} {} {}",
            self.architecture,
            self.sample_rate.unwrap_or_default(),
            self.kind()
        );
        if let Some(m) = &self.metadata {
            for label in [
                &m.name,
                &m.modeled_by,
                &m.gear_make,
                &m.gear_model,
                &m.gear_type,
                &m.tone_type,
            ]
            .into_iter()
            .flatten()
            .chain(m.tags.iter().flatten())
            {
                s.push(' ');
                s.push_str(label);
            }
        }
        s
    }
}
