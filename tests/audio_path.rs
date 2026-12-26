use rifflumen::{
    dsp::db,
    library, live,
    preset::{factory, Kind, Pedal, Preset},
    wav, Format, Rack,
};
const FORMAT: Format = Format {
    rate: 48000,
    size: 128,
};

#[test]
fn drives_keep_independent_histories_after_a_mono_source_splits() {
    for kind in [Kind::GreenDrive, Kind::Distortion, Kind::Overdrive] {
        let mut board = Preset::empty("Drive");
        board.lanes[0].push(Pedal::new(kind));
        let prepare = || Rack::prepare(&board, FORMAT).unwrap();
        let mut stereo = prepare();
        let mut mono = [prepare(), prepare()];
        for _ in 0..2 {
            for i in 0..5 {
                let mut block = [[0.18; 2]; 128];
                if i == 2 {
                    block[127][1] = -0.45;
                }
                let input = block;
                stereo.process(&mut block);
                for ch in 0..2 {
                    let mut reference = input.map(|v| [v[ch]; 2]);
                    mono[ch].process(&mut reference);
                    assert_eq!(
                        block.map(|v| v[ch]),
                        reference.map(|v| v[0]),
                        "{kind:?} block {i}"
                    );
                }
            }
            stereo.reset();
            for rack in &mut mono {
                rack.reset();
            }
        }
    }
}

#[test]
fn parallel_stereo_post_bus_and_linked_safety_ceiling() {
    let mut board = Preset::empty("Split");
    board.lanes[0].push(Pedal::new(Kind::Pan).with(&[-100]));
    board.lanes[1].push(Pedal::new(Kind::Pan).with(&[100]));
    board.lanes[2].push(Pedal::new(Kind::Gain).with(&[6]));
    board.blend = 25;
    let (_ctl, mut live) = live::prepare(&board, FORMAT, 1.).unwrap();
    let mut block = [[1.; 2]; 128];
    live.process(&mut block, 1., false);
    assert_eq!(block[0], [0.75 * db(6.), 0.25 * db(6.)]);
    live.protect(&mut block);
    assert!((block[0][0] - db(-1.)).abs() < 1e-6);
    assert!((block[0][0] / block[0][1] - 3.).abs() < 1e-5);
    live.process(&mut block, 1., true);
    block.fill([0.25, 0.5]);
    live.process(&mut block, 0., true);
    assert!(block.windows(2).all(|w| w[0][0] > w[1][0]));
    assert_eq!(block[127], [0.; 2]);
}

#[test]
fn edits_coalesce_and_invalid_files_do_not_interrupt_a_queued_recall() {
    let (mut ctl, mut live) = live::prepare(&factory(4), FORMAT, 1.).unwrap();
    let mut board = Preset::empty("New");
    board.lanes[0].push(Pedal::new(Kind::Gain));
    ctl.submit(&board).unwrap();
    board.lanes[0][0].set(0, -12);
    ctl.submit(&board).unwrap();
    let mut missing = board.clone();
    missing.lanes[0].push(Pedal::asset(Kind::Ir, "missing-ir.wav".into()));
    assert!(ctl.submit(&missing).is_err());
    assert_eq!(ctl.preset(), &board);
    let mut block = [[0.5; 2]; 128];
    live.process(&mut block, 1., false);
    assert_eq!(block[127], [db(-12.) * 0.5; 2]);
}

#[test]
fn disabled_delay_does_not_replay_a_frozen_note() {
    let mut board = Preset::external(None, None, true);
    let (mut ctl, mut live) = live::prepare(&board, FORMAT, 1.).unwrap();
    let mut block = [[0.; 2]; 128];
    block[127] = [1.; 2];
    live.process(&mut block, 1., false);
    for on in [false, true] {
        board.lanes[2][0].enabled = on;
        ctl.submit(&board).unwrap();
        block.fill([0.; 2]);
        live.process(&mut block, 1., false);
    }
    for _ in 0..230 {
        block.fill([0.; 2]);
        live.process(&mut block, 1., false);
        assert_eq!(block, [[0.; 2]; 128]);
    }
}

#[test]
fn legacy_strike_delay_and_room_keep_time_across_sample_rates() {
    for rate in [44100, 48000, 96000] {
        let mut board = Preset::empty("Legacy STRIKE POST");
        board.lanes[2] = vec![
            Pedal::new(Kind::Tape).with(&[500, 20, 20]),
            Pedal::new(Kind::Reverb).with(&[60, 50, 18]),
        ];
        let mut rack = Rack::prepare(&board, Format { rate, ..FORMAT }).unwrap();
        let mut x = vec![[0.; 2]; (3 * rate as usize).next_multiple_of(128)];
        x[0] = [1.; 2];
        for chunk in x.as_chunks_mut::<128>().0 {
            rack.process(chunk);
        }
        let ms = |t: usize| t * rate as usize / 1000;
        assert_eq!(x[0], [1.; 2]);
        assert!(x[1..ms(29)].iter().all(|s| *s == [0.; 2]));
        assert!(x[ms(29)..ms(55)].iter().any(|s| s[0].abs() > 0.01));
        assert!(x[ms(500)][0] > 0.025);
        assert!(x[ms(2900)..]
            .as_flattened()
            .iter()
            .all(|s| s.abs() < 0.0001));
    }
}

#[test]
fn portable_ir_preset_keeps_unaligned_wav_tail_without_overwriting() {
    let root = std::env::temp_dir().join(format!("rl-{}-ir", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let input = root.join("dry.wav");
    let ir = root.join("cab.wav");
    let output = root.join("wet.wav");
    let preset = root.join("rig.json");
    let write = |path: &std::path::Path, data: &[i16]| {
        let mut w = hound::WavWriter::create(
            path,
            hound::WavSpec {
                channels: 1,
                sample_rate: 48000,
                bits_per_sample: 16,
                sample_format: hound::SampleFormat::Int,
            },
        )
        .unwrap();
        for &x in data {
            w.write_sample(x).unwrap();
        }
        w.finalize().unwrap();
    };
    let mut x = [0; 131];
    x[130] = 16384;
    write(&input, &x);
    write(&ir, &[16384, 0, -8192]);
    let board = Preset::external(None, Some(&ir), false);
    library::save(&board, &preset, false).unwrap();
    assert!(library::save(&board, &preset, false).is_err());
    assert!(std::fs::read_to_string(&preset)
        .unwrap()
        .contains("\"cab.wav\""));
    let loaded = library::load(&preset).unwrap();
    let run = || {
        wav::render(
            Rack::prepare(&loaded, FORMAT).unwrap(),
            &input,
            &output,
            1.,
            false,
        )
    };
    run().unwrap();
    assert!(run().is_err());
    let wet: Vec<f32> = hound::WavReader::open(output)
        .unwrap()
        .into_samples()
        .map(|v| v.unwrap())
        .collect();
    assert_eq!(wet.len(), 133);
    assert!((wet[130] - 0.25).abs() < 1e-6);
    assert!((wet[132] + 0.125).abs() < 1e-6);
    std::fs::remove_dir_all(root).unwrap();
}

#[cfg(feature = "sharing")]
#[test]
fn portable_pack_deduplicates_assets_and_rejects_damage_before_import() {
    use library::{sharing, Category};
    let dir = std::env::temp_dir().join(format!("rl-{}-pack", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let src = dir.join("cab.wav");
    let mut w = hound::WavWriter::create(
        &src,
        hound::WavSpec {
            channels: 2,
            sample_rate: 44100,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for x in [16384_i16, 8192, 16384, 8192, 16384, 8192] {
        w.write_sample(x).unwrap();
    }
    w.finalize().unwrap();
    let mut preset = Preset::empty("Stereo");
    let trim = rifflumen::editor::load_asset(
        &mut preset,
        0,
        rifflumen::editor::AssetTarget::Auto,
        Kind::Ir,
        src,
        FORMAT.rate,
    )
    .unwrap();
    assert_eq!(trim, -4);
    preset.lanes[1] = preset.lanes[0].clone();
    let pack = dir.join("export");
    let manifest = sharing::pack(&preset, &pack).unwrap();
    let root = dir.join("incoming");
    let file = sharing::import(&pack, &root).unwrap();
    assert_eq!(sharing::import(&pack, &root).unwrap(), file);
    assert_eq!(library::scan(&root, Category::Cabinet).unwrap().len(), 1);
    let mut rack = Rack::prepare(&library::load(&file).unwrap(), FORMAT).unwrap();
    let mut signal = [[0.; 2]; 128];
    signal[0] = [1.; 2];
    rack.process(&mut signal);
    let sum: f32 = signal.iter().map(|s| s[0]).sum();
    assert!((sum - 1.5 * db(-4.)).abs() < 1e-5);
    assert!(signal.iter().all(|s| (s[0] - 2. * s[1]).abs() < 1e-5));
    let model = library::load(&manifest).unwrap();
    std::fs::write(model.lanes[0][0].file.as_ref().unwrap(), b"damaged").unwrap();
    let invalid = dir.join("invalid");
    assert!(sharing::import(&pack, &invalid).is_err());
    assert!(!invalid.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn ir_modes_rebuild_live_and_preserve_the_source() {
    let root = std::env::temp_dir().join(format!("rl-{}-ir-modes", std::process::id()));
    std::fs::create_dir(&root).unwrap();
    let ir = root.join("duplicate.wav");
    let mut writer = hound::WavWriter::create(
        &ir,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    let mut taps = vec![0i16; 9000];
    taps[0] = 16384;
    taps[511] = 4096;
    taps[800] = -8192;
    for x in taps.repeat(2) {
        writer.write_sample(x).unwrap();
    }
    writer.finalize().unwrap();
    let original = std::fs::read(&ir).unwrap();
    let info = rifflumen::inspect_ir(&ir).unwrap();
    assert_eq!((info.rate, info.taps, info.period), (48000, 18000, 9000));
    let mut board = Preset::external(None, Some(&ir), false);
    let (mut ctrl, mut live) = live::prepare(&board, FORMAT, 1.).unwrap();
    for (length, dedup, taps) in [
        (0, 0, 18000),
        (0, 1, 9000),
        (1, 1, 8192),
        (2, 0, 2048),
        (3, 0, 512),
    ] {
        let fx = &mut board.lanes[0][1];
        fx.set(1, length);
        fx.set(2, dedup);
        assert_eq!(Rack::prepare(&board, FORMAT).unwrap().tail(), taps - 1);
        ctrl.submit(&board).unwrap();
        live.process(&mut [[0.; 2]; 128], 1., false);
        let mut output = vec![[0.; 2]; 9216];
        output[0] = [1., 0.];
        for block in output.as_chunks_mut::<128>().0 {
            live.process(block, 1., false);
        }
        for (i, expected) in [
            (0, 0.5),
            (511, if taps > 512 { 0.125 } else { 0. }),
            (800, if taps > 800 { -0.25 } else { 0. }),
            (9000, if taps > 9000 { 0.5 } else { 0. }),
        ] {
            assert!(
                (output[i][0] - expected).abs() < 1e-5,
                "tap {i}, length {taps}"
            );
            assert!(output[i][1].abs() < 1e-5);
        }
    }
    board.lanes[0][1].set(1, 0);
    board.lanes[0][1].set(2, 1);
    let double_rate = Format {
        rate: 96000,
        ..FORMAT
    };
    assert_eq!(Rack::prepare(&board, double_rate).unwrap().tail(), 17999);
    assert_eq!(std::fs::read(&ir).unwrap(), original);
    std::fs::remove_dir_all(root).unwrap();
}

#[test]
fn integer_ir_dedup_checks_low_bits_before_converting_to_float() {
    let path = std::env::temp_dir().join(format!("rl-{}-pcm32.wav", std::process::id()));
    let mut writer = hound::WavWriter::create(
        &path,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for s in [1_i32 << 30, 0, 0, (1 << 30) + 1, 0, 0] {
        writer.write_sample(s).unwrap();
    }
    writer.finalize().unwrap();
    let info = rifflumen::inspect_ir(&path).unwrap();
    let mut board = Preset::external(None, Some(&path), false);
    board.lanes[0][1].set(2, 1);
    let rack = Rack::prepare(&board, FORMAT).unwrap();
    std::fs::remove_file(path).unwrap();
    assert_eq!(info.period, 6);
    assert_eq!(rack.tail(), 5);
}

#[test]
fn recall_drains_existing_echo_without_sending_the_new_instrument_to_it() {
    for lane in 0..3 {
        let mut old = Preset::empty("Echo");
        old.lanes[lane].push(Pedal::new(Kind::Echo).with(&[50]));
        let (mut ctl, mut live) = live::prepare(&old, FORMAT, 1.).unwrap();
        let mut block = [[0.; 2]; 128];
        block[0] = [0.8, -0.4];
        live.process(&mut block, 1., false);
        let mut next = Preset::empty("Clean");
        ctl.recall(&next).unwrap();
        next.level_db = -6;
        ctl.submit(&next).unwrap();
        let mut heard = vec![];
        for index in 1..250 {
            block.fill([0.; 2]);
            if index == 3 {
                block[0] = [0.5; 2];
            }
            live.process(&mut block, 1., false);
            heard.extend(block);
        }
        assert_eq!(heard[256], [0.5 * db(-6.); 2]);
        let tap = 14400 - 128;
        let blend = if lane == 1 { 0.5 } else { 1. };
        assert_eq!(heard[tap], [0.4 * blend, -0.2 * blend]);
        assert_eq!(heard[tap + 384], [0.; 2]);
        assert!(heard[29000..].iter().all(|&x| x == [0.; 2]));
    }
}

#[test]
fn recall_keeps_reverb_and_does_not_double_the_dry_signal() {
    let mut old = Preset::empty("Room");
    old.lanes[2].push(Pedal::new(Kind::Reverb));
    let (mut ctl, mut live) = live::prepare(&old, FORMAT, 1.).unwrap();
    let mut block = [[0.; 2]; 128];
    block[0] = [0.5; 2];
    live.process(&mut block, 1., false);
    ctl.recall(&Preset::empty("Dry")).unwrap();
    let mut peak = 0f32;
    for _ in 0..100 {
        block.fill([0.; 2]);
        live.process(&mut block, 1., false);
        peak = block
            .as_flattened()
            .iter()
            .fold(peak, |a, b| a.max(b.abs()));
    }
    assert!(peak > 0.001);
    let old = Preset::external(None, None, true);
    let (mut ctl, mut live) = live::prepare(&old, FORMAT, 1.).unwrap();
    for i in 0..48 {
        let mut next = old.clone();
        next.name = format!("Echo {i}");
        ctl.recall(&next).unwrap();
        block.fill([0.25; 2]);
        live.process(&mut block, 1., false);
        assert!(block.as_flattened().iter().all(|x| (x - 0.25).abs() < 1e-6));
    }
}

#[test]
fn shared_prefix_and_delayed_inverted_return_cross_block_boundaries() {
    use rifflumen::preset::Branch;
    let mut board = Preset::empty("Shared");
    board.lanes[0].push(Pedal::new(Kind::Gain).with(&[6]));
    board.lanes[1].push(Pedal::new(Kind::Gain).with(&[0]));
    let json = serde_json::to_string(&board).unwrap();
    assert!(!json.contains("routing"));
    assert_eq!(board, serde_json::from_str(&json).unwrap());
    board.routing.prefix = 1;
    board.blend = 100;
    board.routing.branches[1] = Branch {
        db: -3,
        pan: 100,
        invert: true,
        delay: 130,
    };
    let mut rack = Rack::prepare(&board, FORMAT).unwrap();
    let mut block = [[0.; 2]; 128];
    block[0] = [0.25; 2];
    rack.process(&mut block);
    assert_eq!(block, [[0.; 2]; 128]);
    rack.process(&mut block);
    assert_eq!(block[2][0], 0.);
    assert!((block[2][1] + 0.25 * db(3.)).abs() < 1e-6);
    rack.process(&mut block);
    rack.reset();
    block.fill([0.; 2]);
    rack.process(&mut block);
    assert_eq!(block, [[0.; 2]; 128]);
    board.routing.branches[1].delay = 2049;
    assert!(Rack::prepare(&board, FORMAT).is_err());
}

#[test]
fn complementary_bands_recombine_at_unity_and_can_be_edited_live() {
    let mut board = Preset::empty("Bands");
    board.lanes[1].push(Pedal::new(Kind::Gain).with(&[0]));
    board.routing.hz = 800;
    let (mut ctl, mut audio) = live::prepare(&board, FORMAT, 1.).unwrap();
    for k in 0..8 {
        let mut block =
            std::array::from_fn::<_, 128, _>(|i| [0.25, ((k * 128 + i) as f32 * 0.39).sin()]);
        let original = block;
        audio.process(&mut block, 1., false);
        for (a, b) in block.as_flattened().iter().zip(original.as_flattened()) {
            assert!((a - b).abs() < 1e-6);
        }
    }
    board.routing.branches[0].pan = 100;
    ctl.submit(&board).unwrap();
    let mut block = [[0.; 2]; 128];
    for _ in 0..12 {
        block.fill([0.25; 2]);
        audio.process(&mut block, 1., false);
    }
    assert!(block[127][0].abs() < 1e-6);
    assert!((block[127][1] - 0.25).abs() < 1e-6);
}

#[test]
fn switching_nam_and_ir_crossfades_instead_of_stepping_to_a_new_level() {
    let tmp = tempfile::tempdir().unwrap();
    let model = tmp.path().join("test.nam");
    let ir = tmp.path().join("test.wav");
    std::fs::write(&model, br#"{"version":"0.7.0","architecture":"Linear","sample_rate":48000,"config":{"receptive_field":2,"bias":false},"weights":[0.1,0.65]}"#).unwrap();
    let mut w = hound::WavWriter::create(
        &ir,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    w.write_sample(-16384i16).unwrap();
    w.write_sample(0i16).unwrap();
    w.finalize().unwrap();
    let clean = Preset::empty("Dry");
    let amp = Preset::external(Some(&model), None, false);
    let cab = Preset::external(Some(&model), Some(&ir), false);
    for size in [64, 128, 256, 512] {
        let (mut ctl, mut live) = live::prepare(&clean, Format { size, ..FORMAT }, 1.).unwrap();
        let mut block = vec![[0.2; 2]; size];
        live.process(&mut block, 1., false);
        let mut last = block[size - 1][0];
        for next in [&amp, &cab, &clean, &cab, &amp, &clean] {
            ctl.recall(next).unwrap();
            let start = last;
            for _ in 0..(2048 / size) {
                block.fill([0.2; 2]);
                live.process(&mut block, 1., false);
                for &[x, y] in &block {
                    assert!(
                        x.is_finite() && x.abs() < 1. && (x - y).abs() < 0.00001,
                        "{x} {y}"
                    );
                    assert!((last - x).abs() < 0.015, "block {size}: {last} to {x}");
                    last = x;
                }
            }
            assert!(
                (start - last).abs() > 0.02,
                "no change at block {size}: {start} to {last}"
            );
        }
    }
}
