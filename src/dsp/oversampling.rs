//! Short, stack-backed batches for the 4x amp stages.
//!
//! Run each recursive filter in time order, but group the independent
//! nonlinear evaluations between filters. This breaks long dependency chains
//! without changing the transfer function or buffering across callbacks.
pub(crate) const FACTOR: usize = 4;
const FRAMES: usize = 64;

#[inline]
pub(crate) fn batches<T>(block: &mut [T], mut process: impl FnMut(&mut [T], &mut [[f32; FACTOR]])) {
    let mut scratch = [[0.; FACTOR]; FRAMES];
    for frames in block.chunks_mut(FRAMES) {
        // Every stage writes all four phases before consuming them.
        let work = &mut scratch[..frames.len()];
        process(frames, work);
    }
}

#[inline]
pub(crate) fn tanh(samples: &mut [f32]) {
    for x in samples {
        *x = x.tanh();
    }
}

/// Use the same runtime tanh for the idle point as for audio. Constant
/// folding can round differently from the Windows math library, turning
/// digital silence into a small signal after the bias is subtracted.
pub(crate) fn idle(bias: f32) -> f32 {
    std::hint::black_box(bias).tanh()
}

// A two-pole Butterworth at the oversampled rate. The corner follows the
// host's Nyquist limit. Before saturation it rejects interpolation images,
// and after clipping it supplements the voice's existing tone filters.
pub(crate) fn guard(rate: u32) -> crate::crunch::Biquad {
    let host = rate as f32;
    crate::crunch::Biquad::lowpass(
        host * FACTOR as f32,
        host * 0.35,
        std::f32::consts::FRAC_1_SQRT_2,
    )
}

#[cfg(test)]
mod tests {
    use super::FRAMES;
    use crate::{
        dsp::{rig, studio},
        strike,
    };

    #[test]
    fn biased_stages_start_at_exact_silence() {
        let mut mono = [0.; 128];
        strike::Amp::new(48000).process(&mut mono);
        assert_eq!(mono, [0.; 128]);
        let mut stereo = [[0.; 2]; 128];
        rig::Head::new(48000, false).run(&mut stereo, 48000., &[50.; 6]);
        assert_eq!(stereo, [[0.; 2]; 128]);
    }

    // A one-frame call runs every stage before accepting the next frame.
    // Changing the batch length must not add latency or lose filter history.
    #[test]
    fn amp_batches_match_single_frames_across_partial_boundaries() {
        let controls = [73., 52., 81., 53., 36., 65., 0.];
        let mono: Vec<_> = (0..FRAMES * 3 + 13)
            .map(|i| (i as f32 * 0.37).sin() * 0.21)
            .collect();
        let stereo: Vec<_> = mono.iter().map(|&x| [x, x * 0.8]).collect();
        for rate in [32000, 48000, 96000, 192000] {
            let british = |n| {
                let mut amp = strike::Amp::new(rate);
                let mut out = mono.clone();
                for buf in out.chunks_mut(n) {
                    amp.process(buf);
                }
                out
            };
            let legacy = |n| {
                let mut amp = rig::Head::new(rate, false);
                let mut out = stereo.clone();
                for buf in out.chunks_mut(n) {
                    amp.run(buf, rate as f32, &controls);
                }
                out
            };
            let studio = |n| {
                let mut amp = studio::Head::new(rate, false);
                let mut out = stereo.clone();
                for buf in out.chunks_mut(n) {
                    amp.run(buf, &controls);
                }
                out
            };
            assert_eq!(british(1), british(131));
            assert_eq!(legacy(1), legacy(131));
            assert_eq!(studio(1), studio(131));
        }
    }
}
