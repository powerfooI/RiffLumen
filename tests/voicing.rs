use rifflumen::{
    preset::{Kind, Pedal, Preset},
    Format, Rack,
};

fn rack(pedal: Pedal, rate: u32) -> Rack {
    let mut preset = Preset::empty("Test");
    preset.lanes[0].push(pedal);
    Rack::prepare(&preset, Format { rate, size: 128 }).unwrap()
}

fn impulse(rack: &mut Rack, blocks: usize) -> Vec<[f32; 2]> {
    let mut rendered = Vec::new();
    for i in 0..blocks {
        let mut frames = [[0.; 2]; 128];
        if i == 0 {
            frames[0] = [0.2; 2];
        }
        rack.process(&mut frames);
        rendered.extend(frames);
    }
    rendered
}

#[test]
fn stereo_timing_and_cross_feedback_are_rate_independent() {
    for rate in [32000, 48000, 96000] {
        let delays = [20, 50, 100, 30, 100, 0, 0, 50];
        let mut stereo = rack(Pedal::new(Kind::StereoDelay).with(&delays), rate);
        let size = rate as usize / 1000;
        let out = impulse(&mut stereo, size / 2);
        assert!(out[20 * size][0] > 0.05 && out[20 * size][1] == 0.);
        assert!(out[30 * size][1] > 0.05 && out[30 * size][0].abs() < 0.001);
        let mut ping = Pedal::new(Kind::StereoDelay).with(&delays);
        ping.set(6, 1);
        let out = impulse(&mut rack(ping, rate), size / 2);
        assert!(out[20 * size][0] > 0.05);
        assert!(out[1..50 * size].iter().all(|x| x[1] == 0.));
        assert!(out[50 * size][1] > 0.01);
    }
}

#[test]
fn all_new_voices_reset_and_stay_finite_at_extreme_settings() {
    for (kind, choice, count) in [
        (Kind::Stack, 6, 9),
        (Kind::Speaker, 3, 17),
        (Kind::StereoDelay, 6, 4),
        (Kind::Voices, 0, 1),
        (Kind::Swell, 0, 1),
        (Kind::Sweep, 0, 1),
    ] {
        for mode in 0..count {
            let mut pedal = Pedal::new(kind);
            if count > 1 {
                pedal.set(choice, mode);
            }
            if kind == Kind::StereoDelay {
                pedal = pedal.with(&[10, 90, 100, 14, 100, 100]);
            }
            if kind == Kind::Sweep {
                pedal = pedal.with(&[100, 100, 100, 100, 12000]);
            }
            if kind == Kind::Speaker {
                pedal.set(4, 2);
                pedal.set(5, 5);
            }
            let mut chain = rack(pedal, 32000);
            let first = impulse(&mut chain, 32);
            assert!(
                first
                    .iter()
                    .flatten()
                    .all(|s| s.is_finite() && s.abs() < 4.),
                "{kind:?} {mode}"
            );
            assert!(
                first.iter().flatten().any(|s| s.abs() > 1e-8),
                "{kind:?} {mode}"
            );
            chain.reset();
            let second = impulse(&mut chain, 32);
            assert_eq!(first, second, "{kind:?} {mode}");
        }
    }
}

#[test]
fn a_swell_reduces_the_attack_then_opens_on_a_sustained_note() {
    let mut fx = rack(Pedal::new(Kind::Swell).with(&[40, 50, -52]), 48000);
    for i in 0..20 {
        let mut block = [[0.1; 2]; 128];
        fx.process(&mut block);
        if i == 0 {
            assert!(block[127][0] < 0.01);
        }
        if i == 19 {
            assert!((block[127][0] - 0.1).abs() < 0.0001);
        }
    }
}
