use rifflumen::practice::{pair, Mix, Track};

#[test]
fn dry_reamp_and_wet_capture_stay_in_sync_and_exclude_click() {
    let dir = std::env::temp_dir().join(format!("rl-{}-record", std::process::id()));
    let (mut ctl, mut player) = pair(48000, 128);
    ctl.update(Mix {
        click: 50,
        ..Default::default()
    });
    let take = ctl.recorder.start(&dir).unwrap();
    let mut x = [[0.125; 2]; 128];
    player.before(&mut x);
    x.fill([0.2, -0.3]);
    player.after(&mut x);
    assert_ne!(x[5], [0.2, -0.3]);
    assert_eq!(ctl.recorder.stop().unwrap(), 128);
    let mut wet = hound::WavReader::open(&take.wet).unwrap();
    assert_eq!(wet.duration(), 128);
    assert_eq!(
        wet.samples::<f32>().map(|x| x.unwrap()).collect::<Vec<_>>(),
        [0.2, -0.3].repeat(128)
    );
    ctl.load(Track::load(&take.dry, true).unwrap());
    ctl.play(true);
    x.fill([0.; 2]);
    player.before(&mut x);
    assert_eq!(x, [[0.125; 2]; 128]);
    assert!(!ctl.playing());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn chromatic_tuner_tracks_bass_and_guitar_and_rejects_silence() {
    for (hz, key) in [(30.868, 23), (82.407, 40), (329.628, 64)] {
        let (mut ctl, mut player) = pair(48000, 128);
        ctl.update(Mix {
            tuner: true,
            ..Default::default()
        });
        for i in 0..72 {
            let mut x: [[f32; 2]; 128] = std::array::from_fn(|j| {
                [(std::f32::consts::TAU * hz * (i * 128 + j) as f32 / 48000.).sin() * 0.1; 2]
            });
            player.before(&mut x);
        }
        let note = ctl.tuner.read().unwrap();
        assert_eq!(note.midi, key);
        assert!(note.cents.abs() < 4., "{note:?}");
        for _ in 0..72 {
            player.before(&mut [[0.; 2]; 128]);
        }
        assert!(ctl.tuner.read().is_none());
    }
}

#[test]
fn loop_layers_are_reversible_and_export_only_while_parked() {
    use rifflumen::practice::looper::{Action::*, Mode, Options};
    let (mut controls, mut player) = pair(48000, 64);
    let mut run = |v: f32| {
        let mut block = [[v; 2]; 64];
        player.before(&mut block);
        for sample in block.as_flattened_mut() {
            *sample *= 2.
        }
        player.after(&mut block);
        block
    };
    let l = &mut controls.looper;
    l.request(Record).unwrap();
    run(0.125);
    run(0.25);
    l.request(Record).unwrap();
    assert_eq!(run(0.), [[0.25; 2]; 64]);
    l.request(Record).unwrap();
    run(0.125);
    run(0.125);
    assert_eq!(l.status().mode, Mode::Playing);
    l.request(Undo).unwrap();
    assert_eq!(run(0.), [[0.5; 2]; 64]);
    l.request(Undo).unwrap();
    assert_eq!(run(0.), [[0.5; 2]; 64]);
    let path = std::env::temp_dir().join(format!("rl-loop-{}.wav", std::process::id()));
    assert!(l.export(&path).is_err());
    l.request(Stop).unwrap();
    run(0.);
    l.export(&path).unwrap();
    let mut file = hound::WavReader::open(&path).unwrap();
    assert_eq!(file.duration(), 128);
    assert_eq!(file.samples::<f32>().next().unwrap().unwrap(), 0.25);
    std::fs::remove_file(path).unwrap();
    l.configure(Options {
        reverse: true,
        half: true,
        ..Default::default()
    });
    l.request(Record).unwrap();
    let x = run(0.);
    assert_eq!([x[0][0], x[1][0], x[2][0]], [0.5, 0.625, 0.75]);
    l.request(Clear).unwrap();
    run(0.);
    assert_eq!(l.status().mode, Mode::Empty);
}

#[test]
fn wet_loop_quantizes_across_blocks_without_printing_the_drums() {
    use rifflumen::practice::looper::{Action::*, Mode, Options};
    let (mut c, mut p) = pair(48000, 128);
    c.update(Mix {
        bpm: 120,
        beats: 3,
        ..Default::default()
    });
    c.drums(1);
    c.looper.configure(Options {
        wet: true,
        quantize: true,
        ..Default::default()
    });
    c.looper.request(Record).unwrap();
    for i in 0..563 {
        if i == 1 {
            c.looper.request(Record).unwrap();
        }
        let mut b = [[0.; 2]; 128];
        p.before(&mut b);
        b.fill([0.1, 0.2]);
        p.after(&mut b);
        if i == 0 {
            assert_ne!(b[5], [0.1, 0.2])
        }
    }
    assert_eq!(c.looper.status().mode, Mode::Playing);
    assert_eq!(c.looper.status().frames, 72000);
    c.drums(0);
    let mut b = [[0.; 2]; 128];
    p.before(&mut b);
    assert_eq!(b, [[0.; 2]; 128]);
    p.after(&mut b);
    assert_eq!(b, [[0.1, 0.2]; 128]);
}
