//! Headless DAW adapter. The host supplies the parameter UI and state storage.
mod processor;
use nice_plug::prelude::*;
use processor::{Mix, Processor, COUNT, SIZE};
use rifflumen::{library, preset::FACTORY};
use std::{
    path::Path,
    sync::{Arc, Mutex},
};

#[derive(Params)]
struct Controls {
    #[persist = "user_slots_v1"]
    slots: Mutex<Option<processor::Slots>>,
    #[id = "rig"]
    rig: IntParam,
    #[id = "input"]
    input: FloatParam,
    #[id = "tone"]
    tone: IntParam,
    #[id = "delay"]
    delay: IntParam,
    #[id = "reverb"]
    reverb: IntParam,
    #[id = "wet"]
    wet: IntParam,
    #[id = "level"]
    level: FloatParam,
    #[id = "bypass"]
    bypass: BoolParam,
}
impl Default for Controls {
    fn default() -> Self {
        let pct = |name: &str, v| {
            IntParam::new(name, v, IntRange::Linear { min: 0, max: 100 }).with_unit(" %")
        };
        let gain = |name: &str, v| {
            FloatParam::new(
                name,
                v,
                FloatRange::Linear {
                    min: -48.,
                    max: 24.,
                },
            )
            .with_unit(" dB")
        };
        Self {
            slots: Mutex::default(),
            rig: IntParam::new(
                "Rig",
                2,
                IntRange::Linear {
                    min: 1,
                    max: COUNT as i32,
                },
            )
            .with_value_to_string(Arc::new(|n| {
                let idx = n as usize - 1;
                if let Some(name) = FACTORY.get(idx) {
                    name.to_string()
                } else {
                    format!("User {}", idx + 1 - FACTORY.len())
                }
            })),
            input: gain("Input", 0.),
            tone: pct("Tone", 50),
            delay: pct("Delay", 0),
            reverb: pct("Room", 0),
            wet: pct("Mix", 100),
            level: gain("Output", -6.),
            bypass: BoolParam::new("Bypass", false).make_bypass(),
        }
    }
}
impl Controls {
    // Only activation and state transfer access the saved boards. Automation
    // switches between fully prepared rigs without locking or reading files.
    fn prepare(&self, rate: u32, dir: &Path) -> rifflumen::Result<Processor> {
        let mut guard = self.slots.lock().map_err(|_| "Slot state unavailable")?;
        let slots = guard.get_or_insert_with(|| {
            std::array::from_fn(|i| {
                let file = dir.join(format!("{}.json", i + 1));
                if !file.exists() {
                    return None;
                }
                match library::load(&file) {
                    Ok(board) => Some(board),
                    Err(e) => {
                        eprintln!("RiffLumen slot {}: {e}", i + 1);
                        None
                    }
                }
            })
        });
        Processor::prepare(rate, slots)
    }

    fn snapshot(&self) -> Mix {
        Mix {
            rig: (self.rig.value() - 1) as usize,
            input: self.input.value(),
            level: self.level.value(),
            wet: self.wet.value() as f32 * 0.01,
            tone: self.tone.value() as i16,
            delay: self.delay.value() as i16,
            reverb: self.reverb.value() as i16,
            bypass: self.bypass.value(),
        }
    }
}
#[derive(Default)]
struct RiffLumen {
    params: Arc<Controls>,
    processor: Option<Processor>,
}
impl Plugin for RiffLumen {
    const NAME: &'static str = "RiffLumen";
    const VENDOR: &'static str = "RiffLumen";
    const URL: &'static str = "";
    const EMAIL: &'static str = "";
    const VERSION: &'static str = env!("CARGO_PKG_VERSION");
    const AUDIO_IO_LAYOUTS: &'static [AudioIOLayout] = &[
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(2),
            main_output_channels: NonZeroU32::new(2),
            ..AudioIOLayout::const_default()
        },
        AudioIOLayout {
            main_input_channels: NonZeroU32::new(1),
            main_output_channels: NonZeroU32::new(1),
            ..AudioIOLayout::const_default()
        },
    ];
    type Editor = ();
    type SysExMessage = ();
    type BackgroundTask = ();
    fn params(&self) -> Arc<dyn Params> {
        self.params.clone()
    }
    fn activate(
        &mut self,
        _: &AudioIOLayout,
        config: &BufferConfig,
        ctx: &mut impl ActivateContext<Self>,
    ) -> bool {
        self.processor = self
            .params
            .prepare(
                config.sample_rate.round() as u32,
                &library::home().join("plugin"),
            )
            .ok();
        ctx.set_latency_samples(SIZE as u32);
        self.processor.is_some()
    }
    fn reset(&mut self) {
        if let Some(dsp) = &mut self.processor {
            dsp.reset();
        }
    }
    fn process(
        &mut self,
        buffer: &mut Buffer,
        _: &mut AuxiliaryBuffers,
        _: &mut impl ProcessContext<Self>,
    ) -> ProcessStatus {
        let Some(dsp) = &mut self.processor else {
            return ProcessStatus::Error("RiffLumen not activated");
        };
        dsp.process(buffer.as_slice(), &self.params.snapshot());
        ProcessStatus::Tail(dsp.tail())
    }
}
impl ClapPlugin for RiffLumen {
    const CLAP_ID: &'static str = "org.rifflumen.fx";
    const CLAP_DESCRIPTION: Option<&'static str> =
        Some("Guitar and bass amp modeller and multi-effects");
    const CLAP_MANUAL_URL: Option<&'static str> = None;
    const CLAP_SUPPORT_URL: Option<&'static str> = None;
    const CLAP_FEATURES: &'static [ClapFeature] = &[
        ClapFeature::AudioEffect,
        ClapFeature::Distortion,
        ClapFeature::Mono,
        ClapFeature::Stereo,
    ];
}
impl Vst3Plugin for RiffLumen {
    const VST3_CLASS_ID: [u8; 16] = *b"RiffLumenFx00001";
    const VST3_SUBCATEGORIES: &'static [Vst3SubCategory] =
        &[Vst3SubCategory::Fx, Vst3SubCategory::Distortion];
}
nice_export_clap!(RiffLumen);
nice_export_vst3!(RiffLumen);
#[cfg(target_os = "macos")]
clap_wrapper::export_auv2!();

#[cfg(test)]
mod tests {
    use super::*;
    use rifflumen::preset::Preset;
    #[test]
    fn host_state_restores_the_saved_tone_after_the_slot_is_replaced() {
        let dir = std::env::temp_dir().join(format!("rl-slot-test-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        let path = dir.join("1.json");
        let mut board = Preset::empty("User tone");
        board.level_db = -12;
        library::save(&board, &path, false).unwrap();
        let render = |controls: &Controls, size: usize| {
            let mut engine = controls.prepare(48000, &dir).unwrap();
            let mut mix = controls.snapshot();
            mix.rig = FACTORY.len();
            let mut samples = [0.25; 512];
            for chunk in samples.chunks_mut(size) {
                engine.process(&mut [chunk], &mix);
            }
            samples
        };
        let initial = Controls::default();
        let expected = render(&initial, 17);
        let state = initial.serialize_fields();
        assert!(state.contains_key("user_slots_v1"));
        board.level_db = 0;
        library::save(&board, &path, true).unwrap();
        assert_ne!(expected, render(&Controls::default(), 64));
        let restored = Controls::default();
        restored.deserialize_fields(&state);
        assert_eq!(expected, render(&restored, 89));
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(expected, render(&restored, 1));
    }
}
