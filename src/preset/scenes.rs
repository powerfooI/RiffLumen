//! Three non-recursive snapshots. Pedal settings travel with the pedal
//! across moves. Assets and controller assignments are shared by all scenes.
use super::{Kind, Preset, Result, BLEND, INPUT_TRIM, OUTPUT_LEVEL};
use serde::{Deserialize, Serialize};

pub const SCENES: usize = 3;
#[derive(Clone, Copy, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Scene {
    pub input_db: i16,
    pub level_db: i16,
    pub blend: u8,
}
#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PedalScene {
    pub enabled: bool,
    pub values: Vec<i16>,
}

impl Preset {
    fn levels(&self) -> Scene {
        Scene {
            input_db: self.input_db,
            level_db: self.level_db,
            blend: self.blend,
        }
    }
    pub fn store_scene(&mut self, i: usize) -> Result<()> {
        if i >= SCENES {
            return Err("Invalid scene".into());
        }
        self.scenes[i] = Some(self.levels());
        for fx in self.lanes.iter_mut().flatten() {
            fx.scenes[i] = Some(PedalScene {
                enabled: fx.enabled,
                values: fx.values.clone(),
            });
        }
        Ok(())
    }
    pub fn clear_scene(&mut self, i: usize) -> Result<()> {
        if i >= SCENES {
            return Err("Invalid scene".into());
        }
        self.scenes[i] = None;
        self.scene_cc[i] = None;
        for fx in self.lanes.iter_mut().flatten() {
            fx.scenes[i] = None;
        }
        Ok(())
    }
    pub fn recall_scene(&mut self, i: usize) -> Result<()> {
        let s = self.scenes.get(i).copied().flatten().ok_or("Empty scene")?;
        self.validate_scenes()?;
        self.input_db = s.input_db;
        self.level_db = s.level_db;
        self.blend = s.blend;
        for fx in self.lanes.iter_mut().flatten() {
            if let Some(scene) = &fx.scenes[i] {
                fx.enabled = scene.enabled;
                fx.values.clone_from(&scene.values);
            }
        }
        Ok(())
    }
    pub fn scene_matches(&self, i: usize) -> bool {
        self.scenes.get(i) == Some(&Some(self.levels()))
            && self.pedals().all(|fx| {
                fx.scenes[i]
                    .as_ref()
                    .is_none_or(|s| s.enabled == fx.enabled && s.values == fx.values)
            })
    }

    /// A starting point for an empty bank. The current tone remains unchanged.
    pub fn seed_scenes(&mut self) -> Result<()> {
        if self.scenes.iter().any(Option::is_some) {
            return Err(crate::Diagnostic::ScenesInUse.into());
        }
        for i in 0..SCENES {
            self.store_scene(i)?;
        }
        self.scenes[0].as_mut().unwrap().input_db = (self.input_db - 9).max(-24);
        self.scenes[2].as_mut().unwrap().input_db = (self.input_db + 3).min(24);
        for fx in self.lanes.iter_mut().flatten() {
            if matches!(
                fx.kind,
                Kind::Overdrive | Kind::Distortion | Kind::GreenDrive
            ) {
                fx.scenes[0].as_mut().unwrap().enabled = false;
            }
            if fx.kind.has_trail() {
                fx.scenes[0].as_mut().unwrap().enabled = false;
                fx.scenes[2].as_mut().unwrap().enabled = true;
            }
        }
        Ok(())
    }
    pub fn scene_cc_available(&self, slot: usize, number: u8) -> bool {
        number < 120
            && self
                .scene_cc
                .iter()
                .enumerate()
                .all(|(i, x)| i == slot || *x != Some(number))
            && !self.pedals().any(|fx| {
                fx.midi
                    .iter()
                    .chain(&fx.extra_midi)
                    .any(|cc| *cc == Some(number))
            })
    }

    pub(super) fn validate_scenes(&self) -> Result<()> {
        for (i, scene) in self.scenes.iter().enumerate() {
            if self.scene_cc[i].is_some_and(|cc| scene.is_none() || !self.scene_cc_available(i, cc))
            {
                return Err("Invalid or conflicting scene CC".into());
            }
            if scene.is_some_and(|s| {
                !INPUT_TRIM.contains(s.input_db)
                    || !OUTPUT_LEVEL.contains(s.level_db)
                    || !BLEND.contains(s.blend)
            }) {
                return Err("Invalid scene levels".into());
            }
            for fx in self.pedals() {
                if let Some(s) = &fx.scenes[i] {
                    let params = fx.kind.parameters();
                    if scene.is_none()
                        || s.values.len() != params.len().max(3)
                        || s.values
                            .iter()
                            .zip(params)
                            .any(|(v, p)| !(p.min..=p.max).contains(v))
                    {
                        return Err("Invalid scene parameters".into());
                    }
                }
            }
        }
        Ok(())
    }
}
