//! Validate and select a NAM backend during preparation. The portable backend
//! also handles all model families outside the specialized WaveNet subset.
use crate::Result;
use nam_rs::{ActivationSpec, Model, ModelConfig, NamModel};
use std::path::Path;

#[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
mod neon;

pub(super) enum Engine {
    Portable(Box<Model>),
    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    Neon(Box<neon::Network>),
}

impl Engine {
    pub fn load(path: &Path, rate: u32, mode: i16) -> Result<Self> {
        let mut file = NamModel::from_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
        if mode == 1 {
            fast_tanh(&mut file);
        }
        let mut model = Model::from_nam(&file)?;
        if model.expected_sample_rate() != rate as f64 {
            return Err(format!(
                "NAM expects {} Hz, got {rate} Hz",
                model.expected_sample_rate()
            )
            .into());
        }
        if let Some(container) = model.as_slimmable_mut() {
            container.set_slim_size(1.);
        }
        #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
        if mode != 2 {
            let active = match (&file.config, model.as_slimmable()) {
                (ModelConfig::Slimmable(c), Some(s)) => &c.submodels[s.active_index()].model,
                _ => &file,
            };
            if let Some(net) = neon::Network::prepare(active, model.prewarm_samples()) {
                return Ok(Self::Neon(Box::new(net)));
            }
        }
        Ok(Self::Portable(Box::new(model)))
    }

    pub fn reset(&mut self) {
        match self {
            Self::Portable(model) => model.reset(),
            #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
            Self::Neon(model) => model.reset(),
        }
    }
    pub fn process_buffer(&mut self, samples: &mut [f32]) {
        match self {
            Self::Portable(model) => model.process_buffer(samples),
            #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
            Self::Neon(model) => model.process(samples),
        }
    }
}

fn fast_tanh(file: &mut NamModel) {
    fn replace(spec: &mut ActivationSpec) {
        if let ActivationSpec::Named { name, .. } = spec {
            if name == "Tanh" {
                *name = "Fasttanh".into();
            }
        }
    }
    match &mut file.config {
        ModelConfig::Slimmable(c) => {
            for s in &mut c.submodels {
                fast_tanh(&mut s.model);
            }
        }
        ModelConfig::Sequential(c) => {
            for m in &mut c.models {
                fast_tanh(m);
            }
        }
        ModelConfig::WaveNet(w) => {
            for a in &mut w.layers {
                for spec in a.activations.iter_mut().chain(&mut a.secondary_activations) {
                    replace(spec);
                }
            }
            if let Some(c) = &mut w.condition_dsp {
                fast_tanh(c);
            }
            if let Some(h) = &mut w.post_stack_head {
                replace(&mut h.activation);
            }
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    // Synthetic, nonzero captures with the same dimensions as the supported
    // networks. No user models or audio are required by the test suite.
    fn capture(wide: bool, activation: &str) -> NamModel {
        let mut layers = vec![];
        let mut count = 1;
        let mut add = |input: usize, c: usize, output: usize, head: usize, bias: bool| {
            let k = 3;
            // Include a delay longer than the sliding window's spare
            // space. The mixed block sizes must compact it mid-stream.
            let dilations = [1, 4, 37, 311];
            layers.push(json!({
                "input_size":input, "condition_size":1, "channels":c, "bottleneck":c,
                "kernel_size":k, "dilations":dilations, "activation":activation, "gated":false,
                "head":{"out_channels":output,"kernel_size":head,"bias":bias}
            }));
            count += input * c
                + dilations.len() * (k * c * c + c * c + 3 * c)
                + c * output * head
                + usize::from(bias);
        };
        if wide {
            add(1, 16, 8, 1, false);
        }
        add(
            if wide { 16 } else { 1 },
            8,
            1,
            if wide { 1 } else { 16 },
            true,
        );
        let mut seed = 7193u32;
        let mut weights: Vec<f32> = (0..count)
            .map(|_| {
                seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
                seed as i32 as f32 * 6e-11
            })
            .collect();
        weights[count - 1] = 0.7;
        let mut model = NamModel::from_json_str(
            &json!({
               "version":"0.7.0","architecture":"WaveNet",
               "sample_rate":48000, "config":{"layers":layers,"head_scale":0.7,"head":null},
               "weights":[]
            })
            .to_string(),
        )
        .unwrap();
        model.weights = weights;
        model
    }

    #[test]
    fn fast_tanh_only_replaces_tanh() {
        for (original, expected) in [("Tanh", "Fasttanh"), ("LeakyReLU", "LeakyReLU")] {
            let mut file = capture(true, original);
            fast_tanh(&mut file);
            Model::from_nam(&file).unwrap();
            let ModelConfig::WaveNet(w) = &file.config else {
                panic!()
            };
            for a in &w.layers {
                for spec in &a.activations {
                    assert!(matches!(spec,ActivationSpec::Named{name,..} if name==expected));
                }
            }
        }
    }

    #[cfg(all(target_arch = "aarch64", target_feature = "neon"))]
    #[test]
    fn neon_matches_reference_across_short_blocks_and_reset() {
        for wide in [false, true] {
            for activation in ["Tanh", "Fasttanh", "LeakyReLU"] {
                let file = capture(wide, activation);
                let mut reference = Model::from_nam(&file).unwrap();
                let mut fused = neon::Network::prepare(&file, reference.prewarm_samples()).unwrap();
                for _ in 0..2 {
                    for n in [1, 7, 8, 13, 64, 127, 128, 129, 256, 512, 31, 65, 511] {
                        let mut samples: Vec<_> = (0..n).map(|i| (0.13 * i as f32).cos()).collect();
                        let mut expected = samples.clone();
                        reference.process_buffer(&mut expected);
                        fused.process(&mut samples);
                        assert_eq!(samples, expected, "{wide}, {activation}, {n}");
                    }
                    reference.reset();
                    fused.reset();
                }
            }
        }
        let other = capture(false, "ReLU");
        assert!(neon::Network::prepare(&other, 128).is_none());
    }
}
