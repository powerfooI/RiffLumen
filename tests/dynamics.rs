//! Repeatable measurements of the audible signal chain, without devices.
use rifflumen::{
    dsp::db,
    preset::{factory, Kind, Pedal, Preset},
    Format, Frame, Rack,
};
use rustfft::{num_complex::Complex64, FftPlanner};
use std::f64::consts::TAU;

fn run(board: &Preset, rate: u32, mut signal: Vec<Frame>) -> Vec<Frame> {
    let mut rack = Rack::prepare(board, Format { rate, size: 128 }).unwrap();
    let len = signal.len();
    signal.resize(len.next_multiple_of(128), [0.; 2]);
    for block in signal.as_chunks_mut::<128>().0 {
        rack.process(block);
    }
    signal.truncate(len);
    signal
}

fn strike(dynamic: bool, studio: bool) -> Preset {
    let mut board = factory(4);
    board.lanes[2].clear();
    if studio {
        board.lanes[0][3] = Pedal::new(Kind::Stack).with(&[50, 60, 50, 40, 45, 50, 8]);
    }
    for fx in &mut board.lanes[0][2..=3] {
        fx.pick_response = dynamic;
    }
    board
}

#[test]
fn continuous_edits_ramp_across_blocks_and_reset_to_the_target() {
    for rate in [32000, 44100, 48000, 96000, 192000] {
        for size in [64, 128, 256, 512] {
            let mut board = Preset::empty("Automation");
            board.lanes[0].push(Pedal::new(Kind::Gain));
            board.lanes[0].push(Pedal::new(Kind::Pan));
            let mut rack = Rack::prepare(&board, Format { rate, size }).unwrap();
            let mut buf = vec![[0.1; 2]; size];
            rack.process(&mut buf);
            let duration = rate as usize / 200;
            let mut last = 0.1;
            for offset in (0..duration + size).step_by(size) {
                // Identical automation on every callback must not restart a ramp.
                rack.set_value(0, 0, 0, 6);
                rack.set_value(0, 1, 0, 100);
                buf.fill([0.1; 2]);
                rack.process(&mut buf);
                for (i, [l, r]) in buf.iter().copied().enumerate() {
                    assert!(r >= last && r - last < 0.16 / duration as f32);
                    let t = ((i + 1 + offset) as f32 / duration as f32).min(1.);
                    assert!(
                        (r - 0.1 * db(6. * t)).abs() < 0.00005,
                        "{rate} {size} {i} {r}"
                    );
                    assert!((l - r * (1. - t)).abs() < 0.00005);
                    last = r;
                }
            }
            rack.set_value(0, 0, 0, -12);
            rack.reset();
            buf.fill([0.1; 2]);
            rack.process(&mut buf);
            assert_eq!(buf[0], [0., 0.1 * db(-12.)]);
        }
    }
}

fn rms(data: &[Frame]) -> f64 {
    10. * (data.iter().map(|x| f64::from(x[0]).powi(2)).sum::<f64>() / data.len() as f64).log10()
}

#[test]
fn pick_contrast_preserves_hard_attacks_and_sustain() {
    for rate in [44100, 48000, 96000] {
        let ms = |n: usize| rate as usize * n / 1000;
        for studio in [false, true] {
            for hz in [110., 220., 440.] {
                let [stock, responsive] = [false, true].map(|dynamic| {
                    let board = strike(dynamic, studio);
                    [-36., -24.].map(|level| {
                        let data = run(
                            &board,
                            rate,
                            (0..ms(400))
                                .map(|i| {
                                    let t = i as f64 / rate as f64;
                                    let wave = (TAU * hz * t).sin()
                                        * (t * 1000.).min(1.)
                                        * (-t / 0.14).exp();
                                    [db(level) * wave as f32; 2]
                                })
                                .collect(),
                        );
                        [
                            rms(&data[..ms(20)]),
                            rms(&data[ms(100)..ms(200)]),
                            rms(&data[ms(300)..]),
                        ]
                    })
                });
                let contrast = |pair: [[f64; 3]; 2]| pair[1][0] - pair[0][0];
                println!("{rate} studio={studio} {hz} Hz: attack {:.2} -> {:.2} dB, hard change {:.2}, hard tail change {:.2}",contrast(stock),contrast(responsive),responsive[1][0]-stock[1][0],responsive[1][2]-stock[1][2]);
                assert!(contrast(responsive) > contrast(stock) + 0.5);
                assert!((responsive[1][0] - stock[1][0]).abs() < 1.5);
                assert!((responsive[1][1] - stock[1][1]).abs() < 1.5);
                assert!(responsive[1][2] > stock[1][2] - 5.);
                assert!(responsive[0][2] > stock[0][2] - 10.);
            }
        }
    }
}

// Coherent bins permit separating the fundamentals and their harmonics
// from sum/difference products. Report the latter relative to the former.
// This includes higher-order products and residual aliasing, not just IM3.
fn intermod(board: &Preset, tones: &[usize], rate: u32) -> (f64, f64) {
    const N: usize = 8192;
    let signal: Vec<Frame> = (0..N)
        .map(|i| {
            let sum = tones
                .iter()
                .map(|&bin| (TAU * ((bin * i) % N) as f64 / N as f64).sin())
                .sum::<f64>();
            [(0.032 * sum / tones.len() as f64) as f32; 2]
        })
        .collect();
    let data = run(board, rate, signal.repeat(10));
    let mut bins: Vec<_> = data[data.len() - N..]
        .iter()
        .map(|x| Complex64::new(x[0] as f64, 0.))
        .collect();
    FftPlanner::new().plan_fft_forward(N).process(&mut bins);
    let (mut clean, mut side) = (0., 0.);
    for (i, x) in bins.iter().enumerate().take(N / 2).skip(1) {
        if tones.iter().any(|bin| i % bin == 0) {
            clean += x.norm_sqr()
        } else {
            side += x.norm_sqr()
        }
    }
    (10. * (side / clean).log10(), rms(&data[data.len() - N..]))
}

#[test]
fn two_tones_and_chords_bound_intermodulation_at_comparable_levels() {
    for rate in [44100, 48000, 96000] {
        for studio in [false, true] {
            for tones in [&[37, 53][..], &[19, 29, 47][..]] {
                let [a, b] =
                    [false, true].map(|dynamic| intermod(&strike(dynamic, studio), tones, rate));
                println!("{rate} studio={studio} {tones:?}: residual {:.2} -> {:.2} dBc, RMS {:.2} -> {:.2}",a.0,b.0,a.1,b.1);
                assert!(b.0 < a.0);
                assert!((a.1 - b.1).abs() < 4.);
            }
        }
    }
}

#[test]
fn opt_in_is_persistent_and_leaves_the_v1_defaults_alone() {
    let stock = factory(4);
    let json = serde_json::to_string(&stock).unwrap();
    assert!(!json.contains("pick_response"));
    let mut loaded: Preset = serde_json::from_str(&json).unwrap();
    assert_eq!(loaded, stock);
    loaded.lanes[0][2].pick_response = true;
    loaded.validate().unwrap();
    let json = serde_json::to_string(&loaded).unwrap();
    assert_eq!(serde_json::from_str::<Preset>(&json).unwrap(), loaded);
    loaded.lanes[0][0].pick_response = true;
    assert!(loaded.validate().is_err());
}

#[test]
fn reversing_live_edits_starts_at_the_last_heard_setting() {
    use rifflumen::live;
    let mut board = Preset::empty("Controller");
    board.lanes[0].push(Pedal::new(Kind::Gain));
    let (mut ctl, mut audio) = live::prepare(
        &board,
        Format {
            rate: 48000,
            size: 64,
        },
        1.,
    )
    .unwrap();
    let mut last = 0.1f32;
    for db in [6, -6, 6, -6, -6, -6, -6] {
        board.lanes[0][0].set(0, db);
        ctl.submit(&board).unwrap();
        let mut block = [[0.1; 2]; 64];
        audio.process(&mut block, 1., false);
        for [l, r] in block {
            assert_eq!(l, r);
            assert!((l - last).abs() < 0.001);
            last = l;
        }
    }
    assert_eq!(last, 0.1 * db(-6.));
}

#[test]
fn simultaneous_delay_and_mix_edits_do_not_shorten_the_tap_crossfade() {
    let mut board = Preset::empty("Delay");
    board.lanes[0].push(Pedal::new(Kind::Delay).with(&[10, 0, 100]));
    let mut rack = Rack::prepare(
        &board,
        Format {
            rate: 48000,
            size: 128,
        },
    )
    .unwrap();
    for i in 0..8 {
        rack.process(&mut [[if i < 4 { 0.2 } else { 0.1 }; 2]; 128]);
    }
    rack.set_value(0, 0, 0, 20);
    rack.set_value(0, 0, 2, 0);
    let mut buf = [[0.; 2]; 128];
    rack.process(&mut buf);
    for (i, [sample, _]) in buf.into_iter().enumerate() {
        let tap = 0.1 + 0.1 * (i + 1) as f32 / 128.;
        let mix = 1. - (i + 1).next_multiple_of(4) as f32 / 240.;
        assert!((sample - tap * mix).abs() < 1e-5, "{i}: {sample}");
    }
    rack.process(&mut [[0.; 2]; 128]);
    let mut silent = [[0.; 2]; 128];
    rack.process(&mut silent);
    assert_eq!(silent, [[0.; 2]; 128]);
}

#[test]
fn all_continuous_controls_stay_finite_during_retargeting() {
    for kind in Kind::ALL.iter().copied().filter(|k| !k.needs_file()) {
        let mut board = Preset::empty("Automation");
        let mut fx = Pedal::new(kind);
        fx.pick_response = kind.supports_pick_response();
        board.lanes[0].push(fx);
        for rate in [32000, 48000, 192000] {
            let mut rack = Rack::prepare(&board, Format { rate, size: 128 }).unwrap();
            for step in 0..24 {
                for (i, spec) in kind.parameters().iter().enumerate() {
                    let value = if (step / 4 + i) % 2 == 0 {
                        spec.min
                    } else {
                        spec.max
                    };
                    rack.set_value(0, 0, i, value);
                }
                let mut data =
                    std::array::from_fn::<_, 128, _>(|i| [0.03 * (i as f32 * 0.13).sin(), 0.01]);
                rack.process(&mut data);
                assert!(
                    data.as_flattened().iter().all(|x| x.is_finite()),
                    "{kind:?} {rate}"
                );
            }
        }
    }
}

#[test]
fn lowering_the_limiter_ceiling_takes_effect_immediately() {
    let mut board = Preset::empty("Ceiling");
    board.lanes[0].push(Pedal::new(Kind::Limiter));
    let mut rack = Rack::prepare(
        &board,
        Format {
            rate: 48000,
            size: 128,
        },
    )
    .unwrap();
    rack.set_value(0, 0, 0, -12);
    let mut data = [[0.8, -0.32]; 128];
    rack.process(&mut data);
    assert!(data.iter().all(|x| x[0] <= db(-12.) + 1e-6));
}
