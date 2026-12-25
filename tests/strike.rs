use rifflumen::{
    editor::{Dials, Macro},
    preset::{factory, Kind, Pedal, Preset},
    Format, Frame, Rack,
};

fn impulse(kind: Kind, rate: u32, input: Frame, seconds: usize) -> Vec<Frame> {
    let mut board = Preset::empty("Impulse");
    board.lanes[2].push(Pedal::new(kind));
    let mut rack = Rack::prepare(&board, Format { rate, size: 128 }).unwrap();
    let mut result = vec![[0.; 2]; (seconds * rate as usize).next_multiple_of(128)];
    result[0] = input;
    for block in result.as_chunks_mut::<128>().0 {
        rack.process(block);
    }
    result
}

#[test]
fn factory_strike_is_serial_and_macro_targets_are_independent() {
    use Kind::*;
    let mut p = factory(4);
    assert_eq!((p.input_db, p.level_db), (18, -4));
    assert_eq!(Pedal::new(DualDelay).values[0], 120);
    assert!(p.lanes[1].is_empty());
    assert_eq!(
        p.pedals().map(|fx| fx.kind).collect::<Vec<_>>(),
        [CustomGate, MagicWah, GreenDrive, Brit2204, V30, Volume, DualDelay, Concert]
    );
    assert_eq!(
        p.pedals()
            .filter(|fx| !fx.enabled)
            .map(|fx| fx.kind)
            .collect::<Vec<_>>(),
        [MagicWah]
    );
    assert_eq!(p.lanes[0][2].values, [0, 80, 60]);
    assert_eq!(p.lanes[0][3].values, [50, 60, 50, 40, 45, 50]);
    assert_eq!(
        p.lanes[2][0].values,
        [170, 30, 10, 40, 10, 10, 400, 10000, 50]
    );
    assert_eq!(p.lanes[2][1].values, [60, 45, 14, 75, 50, 50]);
    let d = Dials::read(&p);
    assert!(d.drive_percent && d.linked_space);
    assert_eq!((d.drive, d.tone, d.level), (50, 80, 10));
    Macro::Drive.change(&mut p, Some(2)).unwrap();
    Macro::Tone.change(&mut p, Some(-1)).unwrap();
    assert_eq!(p.lanes[0][3].values[0], 52);
    assert_eq!(p.lanes[0][2].values[1], 79);
    Macro::Space.change(&mut p, None).unwrap();
    assert!(p.lanes[2].iter().all(|fx| !fx.enabled));
    Macro::Space.change(&mut p, None).unwrap();
    assert_eq!(p.lanes[2], factory(4).lanes[2]);
    Macro::Space.change(&mut p, Some(13)).unwrap();
    assert_eq!(p.lanes[2][1].values[2], 32);
    Macro::Space.change(&mut p, Some(90)).unwrap();
    p.validate().unwrap();
}

#[test]
fn green_drive_at_zero_gain_still_tightens_the_low_end() {
    let gain = |hz: f32| {
        let mut p = Preset::empty("Green");
        p.lanes[0].push(Pedal::new(Kind::GreenDrive));
        let mut rack = Rack::prepare(
            &p,
            Format {
                rate: 48000,
                size: 128,
            },
        )
        .unwrap();
        let mut samples = (0..6144)
            .map(|i| [0.01 * (std::f32::consts::TAU * hz * i as f32 / 48000.).sin(); 2])
            .collect::<Vec<_>>();
        for block in samples.as_chunks_mut::<128>().0 {
            rack.process(block);
        }
        samples[1024..]
            .iter()
            .map(|x| x[0].abs())
            .fold(0., f32::max)
            / 0.01
    };
    let low = gain(82.);
    let mid = gain(1100.);
    assert!(low < 1. && mid > 1. && mid > 2. * low);
}

#[test]
fn stereo_taps_follow_beat_and_crossfeed_both_ways() {
    for hz in [44100, 48000, 96000] {
        let first = |ch: usize, x: &[Frame]| {
            x.iter()
                .enumerate()
                .skip(1)
                .find(|(_, s)| s[ch].abs() > 1e-6)
                .unwrap()
                .0
        };
        let left = impulse(Kind::DualDelay, hz, [1., 0.], 1);
        let right = impulse(Kind::DualDelay, hz, [0., 1.], 1);
        let quarter = hz as usize / 2;
        let dotted = hz as usize * 3 / 8;
        assert_eq!(first(0, &left), quarter);
        assert_eq!(first(1, &right), dotted);
        assert_eq!(first(1, &left), quarter + dotted);
        assert_eq!(first(0, &right), quarter + dotted);
        assert_eq!(left[0], [1., 0.]);
        assert_eq!(right[0], [0., 1.]);
    }
}

#[test]
fn hall_has_sixty_ms_predelay_and_a_decaying_stereo_field() {
    for hz in [44100, 48000, 96000] {
        let x = impulse(Kind::Concert, hz, [1., 1.], 4);
        let first = hz as usize * 60 / 1000;
        assert_eq!(x[0], [1., 1.]);
        assert!(x[1..first].iter().all(|&s| s == [0.; 2]));
        assert!(x[first][0] > 0.03);
        assert!(x[first..hz as usize]
            .iter()
            .any(|s| (s[0] - s[1]).abs() > 0.005));
        assert!(x[3 * hz as usize..]
            .as_flattened()
            .iter()
            .all(|v| v.abs() < 1e-4));
    }
}

#[test]
fn strike_resets_all_histories_and_extended_parameters_round_trip() {
    let mut p = factory(4);
    p.lanes[2][0].bind(8, 74);
    let restored: Preset = serde_json::from_str(&serde_json::to_string(&p).unwrap()).unwrap();
    assert_eq!(restored, p);
    assert_eq!(restored.lanes[2][0].cc(8), Some(74));
    let mut bad = p.clone();
    bad.lanes[0][3].values.truncate(3);
    assert!(bad.validate().is_err());
    bad = p.clone();
    bad.lanes[2][0].values[7] = 0;
    assert!(bad.validate().is_err());
    for (rate, size) in [(44100, 64), (48000, 128), (96000, 256)] {
        let mut rack = Rack::prepare(&restored, Format { rate, size }).unwrap();
        let mut signal = vec![[0.17; 2]; size];
        rack.process(&mut signal);
        assert!(signal.iter().any(|s| s[0].abs() > 0.01));
        rack.reset();
        for _ in 0..rate as usize / size {
            signal.fill([0.; 2]);
            rack.process(&mut signal);
            assert!(signal.iter().all(|s| s == &[0.; 2]));
        }
    }
}

#[cfg(feature = "devices")]
#[test]
fn fourth_knob_does_not_collide_with_legacy_midi_bypass() {
    let mut p = factory(4);
    let fx = &mut p.lanes[0][3];
    fx.bind(3, 10);
    fx.midi[3] = Some(11);
    assert!(rifflumen::midi::control(&mut p, 10, 0));
    assert_eq!(p.lanes[0][3].values[3], 0);
    assert!(p.lanes[0][3].enabled);
    assert!(rifflumen::midi::control(&mut p, 11, 0));
    assert!(!p.lanes[0][3].enabled);
}
