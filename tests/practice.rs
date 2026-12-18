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
