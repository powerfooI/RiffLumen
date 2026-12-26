//! Exercise the public session commands without manually publishing to Live.
use super::*;
use crate::{
    audio::OfflineDriver as Driver,
    preset::{Kind, Pedal},
    Diagnostic,
};
use std::time::{Duration, Instant};

fn start(board: Preset, format: Format) -> (Session, Driver) {
    let mut session = Session::new(board, format, 0, vec![], vec![]);
    let mut driver = session.start_offline().unwrap();
    driver.block(&vec![0.; format.size]); // finish the startup gain ramp
    (session, driver)
}

#[test]
fn save_as_keeps_echo_across_parameter_edits_and_history() -> Result<()> {
    for (rate, size) in [(44100, 64), (48000, 128), (96000, 512)] {
        for change_mix in [false, true] {
            let dir = tempfile::tempdir()?;
            let mut board = Preset::empty("Echo");
            board.lanes[0].push(Pedal::new(Kind::Echo).with(&[50]));
            let (mut session, mut driver) = start(board, Format { rate, size });
            session.swap_sides()?;
            let mut input = vec![0.; size];
            input[0] = 0.8;
            assert_eq!(driver.block(&input)[0], [0.8; 2]);
            input[0] = 0.;
            let SaveOutcome::Written(path) =
                session.save_as(dir.path(), "Copy", SaveTarget::Preset, false)?
            else {
                panic!("new file should not require confirmation")
            };
            assert_eq!(&crate::library::load(&path)?, session.board());
            let mut next = session.board().clone();
            if change_mix {
                next.lanes[0][0].set(0, 49);
            } else {
                next.level_db = -1;
            }
            session.apply(next)?;
            let delay = rate as usize * 3 / 10;
            for _ in 1..delay / size {
                driver.block(&input);
            }
            let echo = driver.block(&input)[delay % size];
            let expected = if change_mix { 0.392 } else { 0.4 * db(-1.) };
            for sample in echo {
                assert!(
                    (sample - expected).abs() < 1e-6,
                    "{rate}/{size}: {sample} != {expected}"
                );
            }
            session.undo()?;
            assert!(!session.dirty());
            session.save_as(dir.path(), "Final", SaveTarget::Preset, false)?;
            session.redo()?;
            assert!(session.dirty());
            assert_eq!(session.board().name, "Final");
            assert_eq!(session.alternate().unwrap().name, "Echo");
        }
    }
    Ok(())
}

#[test]
fn rejected_edit_keeps_the_recorded_signal_and_history() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut board = Preset::empty("Capture");
    board.level_db = -6;
    let (mut session, mut driver) = start(
        board,
        Format {
            rate: 48000,
            size: 128,
        },
    );
    session.toggle_recording(dir.path())?;
    let mut invalid = session.board().clone();
    invalid.name.clear();
    assert!(session.apply(invalid).is_err());
    assert_eq!(session.history(), (0, 0));
    let expected = 0.25 * db(-6.);
    assert_eq!(driver.block(&[0.25; 128])[127], [expected; 2]);
    session.stop()?; // also finalizes the take
    let dry = session.transport().last_take().unwrap().to_owned();
    let wet = dry.with_file_name(
        dry.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .replace("-dry", "-wet"),
    );
    for (path, channels, value) in [(dry, 1, 0.25), (wet, 2, expected)] {
        let mut file = hound::WavReader::open(path)?;
        assert_eq!(file.spec().channels, channels);
        assert_eq!(file.duration(), 128);
        assert!(file
            .samples::<f32>()
            .all(|s| (s.unwrap() - value).abs() < 1e-6));
    }
    Ok(())
}

#[test]
fn looper_enforces_tap_and_overdub_rules_and_exports_the_stopped_tape() -> Result<()> {
    use crate::practice::looper::{Action, Mode};
    let dir = tempfile::tempdir()?;
    let (mut s, mut driver) = start(
        Preset::empty("Loop"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    s.toggle_loop_control(LoopControl::Wet)?;
    s.loop_action(Action::Record)?;
    driver.block(&[0.125; 128]);
    assert!(s.toggle_loop_control(LoopControl::Wet).is_err());
    s.loop_action(Action::Record)?;
    driver.block(&[0.; 128]);
    assert!(s.loop_status().mode == Mode::Playing);
    assert!(s.export_loop(dir.path()).is_err());
    for option in [LoopControl::HalfSpeed, LoopControl::Reverse] {
        s.toggle_loop_control(option)?;
        assert!(s.loop_action(Action::Record).is_err());
        s.toggle_loop_control(option)?;
    }
    s.loop_action(Action::Stop)?;
    driver.block(&[0.; 128]);
    let path = s.export_loop(dir.path())?;
    assert!(path.to_string_lossy().ends_with("-loop-wet.wav"));
    let mut file = hound::WavReader::open(path)?;
    assert_eq!(file.duration(), 128);
    assert!(file.samples::<f32>().all(|v| v.unwrap() == 0.125));
    Ok(())
}

#[test]
fn tap_tempo_and_click_reach_the_engine_without_a_ui_tick() {
    let (mut s, mut driver) = start(
        Preset::empty("Tap"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let now = Instant::now();
    s.tap_tempo(now);
    s.tap_tempo(now + Duration::from_millis(500));
    assert_eq!(s.transport().mix().bpm, 120);
    s.toggle_metronome();
    assert!(driver.block(&[0.; 128]).iter().any(|v| v[0] != 0.));
    s.toggle_metronome();
    for _ in 0..20 {
        driver.block(&[0.; 128]);
    }
    assert_eq!(driver.block(&[0.; 128]), &[[0.; 2]; 128]);
}

#[test]
fn reamp_region_repeats_in_the_callback_and_invalid_edits_are_atomic() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let (mut s, mut driver) = start(
        Preset::empty("Region"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    s.toggle_recording(dir.path())?;
    for level in [0.1, 0.2, 0.3, 0.4] {
        driver.block(&[level; 128]);
    }
    assert!(s.reamp_last_take().is_err());
    s.toggle_recording(dir.path())?;
    s.reamp_last_take()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !s.poll_track()? {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    let step = 128. / 48000.;
    s.set_region(step, 2. * step)?;
    assert!(s.set_region(2. * step, step).is_err());
    assert!(s.seek(f32::NAN).is_err());
    for _ in 0..3 {
        assert_eq!(driver.block(&[0.; 128])[64], [0.2; 2]);
    }
    s.playback(Playback::ClearRegion)?;
    assert!(!s.transport().mix().repeat);
    s.seek(3. * step)?;
    assert_eq!(driver.block(&[0.; 128])[64], [0.4; 2]);
    Ok(())
}

#[test]
fn matched_side_switch_keeps_the_output_level_through_the_crossfade() -> Result<()> {
    let (mut s, mut driver) = start(
        Preset::empty("Compare"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    s.swap_sides()?;
    let mut louder = s.board().clone();
    louder.level_db = 6;
    s.apply(louder)?;
    s.set_matching(true);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        s.poll_comparison(false)?;
        if !s.comparison().pending() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    driver.block(&[0.1; 128]);
    for _ in 0..2 {
        s.swap_sides()?;
        let audio = driver.block(&[0.1; 128]);
        assert!(audio.as_flattened().iter().all(|v| (v - 0.1).abs() < 1e-4));
    }
    s.set_matching(false);
    assert!((driver.block(&[0.1; 128])[127][0] - 0.1 * db(6.)).abs() < 1e-6);
    Ok(())
}

#[test]
fn monitor_commands_reach_the_next_block_without_polling() -> Result<()> {
    let mut board = Preset::empty("Control");
    board.level_db = -6;
    let (mut s, mut driver) = start(
        board.clone(),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let mut check = |expected: f32| {
        let out = driver.block(&[0.25; 128]);
        for sample in out[127] {
            assert!((sample - expected).abs() < 1e-6, "{sample} vs {expected}");
        }
    };
    s.set_master_db(-6);
    check(0.25 * db(-12.));
    s.set_bypassed(true);
    check(0.25 * db(-6.));
    assert!(s.begin_calibration().is_err());
    s.set_muted(true);
    check(0.);
    s.set_master_db(i32::MAX);
    assert_eq!(s.master_db(), MASTER_LIMIT_DB);
    s.set_master_db(i32::MIN);
    assert_eq!(s.master_db(), -MASTER_LIMIT_DB);
    check(0.);
    s.set_master_db(0);
    s.change(3, None)?;
    check(0.25);
    let mut invalid = board.clone();
    invalid.name.clear();
    assert!(s.recall(invalid).is_err());
    check(0.25);
    s.recall(board)?;
    check(0.25 * db(-6.));
    s.change(3, Some(-3))?;
    check(0.25 * db(-9.));
    let levels = s.take_levels().unwrap();
    assert_eq!(levels.input, 0.25);
    assert_eq!(levels.output, 0.25);
    assert_eq!(levels.protected, 0.25);
    assert_eq!(s.take_levels().unwrap().output, 0.);
    assert_eq!(s.monitor_status().unwrap().xruns, 0);
    assert_eq!(s.performance().unwrap().xruns, 0);
    s.stop()?;
    assert!(s.monitor_status().is_none() && s.take_levels().is_none());
    Ok(())
}

#[test]
fn stopped_session_republishes_monitor_and_practice_settings_on_attach() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let mut s = Session::new(Preset::empty("Restart"), format, 0, vec![], vec![]);
    assert!(s.select_input(0, Some(0)).is_err());
    assert!(s.select_output(usize::MAX, Some(usize::MAX)).is_err());
    s.set_muted(true);
    s.toggle_metronome();
    s.toggle_loop_control(LoopControl::Quantize)?;
    for _ in 0..2 {
        let mut driver = s.start_offline()?;
        assert!(s.start_offline().is_err());
        assert_eq!(driver.block(&[0.25; 128]), &[[0.; 2]; 128]);
        assert_eq!(s.monitor_status().unwrap().beat, 1);
        s.loop_action(crate::practice::looper::Action::Record)?;
        driver.block(&[0.; 128]);
        assert!(s.loop_status().mode == crate::practice::looper::Mode::Armed);
        s.stop()?;
    }
    Ok(())
}

#[test]
fn missing_assets_preserve_live_sound_and_redo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let board = Preset::empty("Dry");
    let (mut session, mut driver) = start(
        board.clone(),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let mut changed = board.clone();
    changed.level_db = -6;
    session.apply(changed.clone())?;
    session.undo()?;
    for kind in [Kind::Nam, Kind::Ir] {
        let mut missing = board.clone();
        missing.lanes[0].push(Pedal::asset(
            kind,
            dir.path().join(if kind == Kind::Nam {
                "missing.nam"
            } else {
                "missing.wav"
            }),
        ));
        assert!(session.apply(missing).is_err());
        assert_eq!(session.board(), &board);
        assert!(!session.dirty());
        assert_eq!(session.history(), (0, 1));
        assert_eq!(driver.block(&[0.125; 128])[127], [0.125; 2]);
    }
    session.redo()?;
    assert_eq!(session.board(), &changed);
    Ok(())
}

#[test]
fn batch_edits_publish_once_and_fail_without_disturbing_redo_or_audio() -> Result<()> {
    use crate::editor::{AssetTarget, Binding, Change, Edit, Feedback, Global, Slot};
    let mut original = Preset::empty("Edit");
    original.lanes[0].push(Pedal::new(Kind::Gain));
    let slot = Slot { lane: 0, index: 0 };
    let (mut s, mut driver) = start(
        original.clone(),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let result = s.edit_many([
        Edit::Bind {
            target: Binding::Parameter { slot, parameter: 0 },
            number: 10,
        },
        Edit::Control {
            number: 10,
            value: 127,
        },
        Edit::Control {
            number: 10,
            value: 0,
        },
        Edit::Global(Global::Level, Change::Set(-6)),
    ])?;
    assert_eq!(result, Feedback::Bound(10));
    assert_eq!(s.history(), (1, 0));
    let edited = s.board().clone();
    assert_eq!(edited.lanes[0][0].values[0], -36);
    assert_eq!(edited.level_db, -6);
    // The coalesced MIDI move spans 5 ms (240 frames). The intermediate
    // +18 dB command must never reach the output, even for one sample.
    let mut previous = 0.1;
    for _ in 0..2 {
        for &[left, right] in driver.block(&[0.1; 128]) {
            assert_eq!(left, right);
            assert!(left <= previous && previous - left < 0.003);
            previous = left;
        }
    }
    assert!((previous - 0.1 * db(-42.)).abs() < 1e-6);
    s.undo()?;
    for _ in 0..2 {
        for &[left, right] in driver.block(&[0.1; 128]) {
            assert_eq!(left, right);
            assert!(left >= previous && left - previous < 0.003);
            previous = left;
        }
    }
    assert_eq!(previous, 0.1);
    let dir = tempfile::tempdir()?;
    for (kind, file) in [(Kind::Nam, "bad.nam"), (Kind::Ir, "bad.wav")] {
        let path = dir.path().join(file);
        std::fs::write(&path, b"not a model or IR")?;
        assert!(s
            .edit_many([
                Edit::Global(Global::Level, Change::Set(-12)),
                Edit::LoadAsset {
                    lane: 0,
                    target: AssetTarget::Replace(0),
                    kind,
                    path
                },
            ])
            .is_err());
        assert_eq!(s.board(), &original);
        assert_eq!(s.history(), (0, 1));
        assert_eq!(driver.block(&[0.1; 128]), &[[0.1; 2]; 128]);
    }
    s.edit(Edit::Move {
        from: slot,
        to: Slot { lane: 0, index: 1 },
    })?;
    assert_eq!(s.history(), (0, 1));
    s.redo()?;
    assert_eq!(s.board(), &edited);
    Ok(())
}

#[test]
fn muted_tuner_follows_the_dry_input_and_clears_after_silence() -> Result<()> {
    let (mut session, mut driver) = start(
        crate::preset::factory(4),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    session.set_muted(true);
    session.toggle_tuner();
    let mut play = |hz: f32| {
        for i in 0..72 {
            let mono: [f32; 128] = std::array::from_fn(|j| {
                (std::f32::consts::TAU * hz * (i * 128 + j) as f32 / 48000.).sin() * 0.1
            });
            let output = driver.block(&mono);
            if i >= 24 {
                assert!(output.iter().all(|s| *s == [0.; 2]));
            }
        }
    };
    for (midi, offset) in [
        (23, 0.),
        (28, -14.),
        (40, 0.),
        (45, 12.),
        (57, 0.),
        (64, -10.),
    ] {
        let hz = 440. * 2f32.powf((midi as f32 - 69. + offset / 100.) / 12.);
        play(hz);
        let note = session
            .tuner_note()
            .expect("detect a single note while muted");
        assert_eq!(note.midi, midi);
        assert!(
            (note.cents - offset).abs() < 4.,
            "{note:?}, expected {offset} cents"
        );
    }

    // Reopening must discard both the last reading and any unread audio.
    session.toggle_tuner();
    session.toggle_tuner();
    assert!(session.tuner_note().is_none());
    play(110.);
    session.toggle_tuner();
    session.toggle_tuner();
    assert!(session.tuner_note().is_none());
    play(110.);
    assert_eq!(session.tuner_note().unwrap().midi, 45);
    for _ in 0..72 {
        driver.block(&[0.; 128]);
    }
    assert!(session.tuner_note().is_none());
    session.toggle_tuner();
    assert!(session.muted());
    session.stop()
}

#[test]
fn boosted_master_keeps_the_tail_below_the_note_and_recovers() {
    for (rate, size) in [(44100, 64), (48000, 128), (96000, 512)] {
        let (mut s, mut driver) = start(Preset::empty("Tail"), Format { rate, size });
        s.set_master_db(30);
        let mut play = |ms: usize, amplitude: f32| {
            let block = vec![amplitude; size];
            let mut last = 0.;
            for _ in 0..(rate as usize * ms).div_ceil(1000 * size) {
                let out = driver.block(&block);
                assert!(out.as_flattened().iter().all(|v| v.abs() <= 0.891_252));
                last = out[size - 1][0];
            }
            last
        };

        // A sustained note drives the output 17 dB over the ceiling. Its
        // -20 dB return should still be a quiet echo one beat later.
        let note = play(300, 0.2);
        let tail = play(350, 0.02);
        assert!((note - 0.891_250_9).abs() < 1e-5);
        assert!(tail / note < 0.16, "tail/note = {}", tail / note);
        assert!(s.take_levels().unwrap().reduction_db > 16.);
        play(4000, 0.);
        assert!((play(10, 0.01) - 0.01 * crate::dsp::db(30.)).abs() < 1e-5);
    }
}

#[test]
fn pre_and_post_peaks_and_calibration_survive_real_processing() -> Result<()> {
    let (s, mut driver) = start(
        Preset::empty("Meter"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    s.begin_calibration()?;
    for _ in 0..1124 {
        driver.block(&[0.25; 128]);
    }
    assert!(s.calibration_report().is_none());
    driver.block(&[0.25; 128]);
    let report = s.calibration_report().unwrap();
    assert_eq!(report.input_db(), Some(0));
    assert_eq!(report.level_db(0), Some(-6));
    s.take_levels();
    for _ in 0..188 {
        driver.block(&[2.; 128]);
    }
    let levels = s.take_levels().unwrap();
    let [input, output, post] = levels.peaks();
    assert_eq!((input, output), (2., 2.));
    assert!((post - 0.8912509).abs() < 1e-6);
    assert!((levels.reduction_db - 7.0206).abs() < 0.001 && levels.limiting);
    assert_eq!(s.take_levels().unwrap().peaks(), [0.; 3]);
    Ok(())
}

#[test]
fn cue_while_stopped_then_reamp_through_two_presets_without_changing_the_take() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let (mut s, mut driver) = start(Preset::empty("Unity"), format);
    let invalid = dir.path().join("file");
    std::fs::write(&invalid, [])?;
    assert!(s.toggle_recording(&invalid).is_err());
    assert!(!s.monitor_status().unwrap().recording);
    s.toggle_recording(dir.path())?;
    for value in [0.1, 0.2, 0.3, 0.4] {
        driver.block(&[value; 128]);
    }
    s.stop()?;
    let file = s.transport().last_take().unwrap().to_owned();
    let original = std::fs::read(&file)?;
    s.reamp_last_take()?;
    let deadline = Instant::now() + Duration::from_secs(5);
    while !s.poll_track()? {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(s.transport().reamp());
    assert!(s.playback(Playback::Toggle).is_err());
    let block = 128. / 48000.;
    s.cue(block)?;
    s.playback(Playback::MarkStart)?;
    s.playback(Playback::SeekBy(block * 2.))?;
    s.playback(Playback::MarkEnd)?;
    assert_eq!(s.transport().region(), (block, 3. * block));
    assert!(s.transport().mix().repeat);
    s.cue(2. * block)?;
    let mut driver = s.start_offline()?;
    driver.block(&[0.; 128]);
    assert!(!s.monitor_status().unwrap().playing);
    assert_eq!(s.playback_position(), 2. * block);
    s.playback(Playback::Toggle)?;
    assert_eq!(driver.block(&[0.8; 128])[64], [0.3; 2]);
    let mut second = Preset::empty("Quiet");
    second.level_db = -6;
    s.recall(second)?;
    for _ in 0..40 {
        driver.block(&[0.8; 128]);
        s.poll()?;
    }
    assert!(s.monitor_status().unwrap().playing);
    s.seek(block)?;
    let sample = driver.block(&[0.8; 128])[64][0];
    assert!((sample - 0.2 * db(-6.)).abs() < 1e-5, "{sample}");
    s.playback(Playback::Toggle)?;
    assert!((driver.block(&[0.8; 128])[64][0] - 0.8 * db(-6.)).abs() < 1e-5);
    s.stop()?;
    assert_eq!(std::fs::read(file)?, original);
    Ok(())
}

#[test]
fn prepared_audition_returns_to_the_original_or_commits_once() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let original = Preset::empty("Base");
    let mut candidate = original.clone();
    candidate.level_db = -12;
    let (mut session, mut driver) = start(original.clone(), format);
    let measure = |driver: &mut Driver, gain: f32| {
        for _ in 0..8 {
            driver.block(&[0.25; 128]);
        }
        let frame = driver.block(&[0.25; 128])[127];
        for sample in frame {
            assert!((sample - 0.25 * db(gain)).abs() < 1e-6);
        }
    };
    for keep in [false, true] {
        let preview = session.audition(
            PreparedTone::new(original.clone(), format)?,
            PreparedTone::new(candidate.clone(), format)?,
        )?;
        measure(&mut driver, -12.);
        assert_eq!(session.board(), &original);
        assert_eq!(session.history(), (0, 0));
        assert!(!session.dirty());
        session.finish_audition(preview, keep)?;
        if keep {
            assert_eq!(session.history(), (1, 0));
            assert_eq!(session.board(), &candidate);
            measure(&mut driver, -12.);
            session.undo()?;
        }
        measure(&mut driver, 0.);
        assert_eq!(session.board(), &original);
        assert!(!session.dirty());
    }
    Ok(())
}

#[test]
fn stale_preparations_cannot_advance_history_or_replace_live_audio() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let original = Preset::empty("Base");
    let (mut session, mut driver) = start(original.clone(), format);
    let mut next = original.clone();
    next.level_db = -6;
    session.apply_prepared(PreparedTone::new(next.clone(), format)?)?;
    let stale = PreparedTone::new(original.clone(), format)?;
    next.level_db = -12;
    session.apply(next.clone())?;
    assert!(session
        .step_history(HistoryStep::Undo, Some(stale))
        .is_err());
    let wrong_format = Format {
        rate: 44100,
        ..format
    };
    assert!(session
        .recall_prepared(PreparedTone::new(original.clone(), wrong_format)?, None)
        .is_err());
    assert_eq!(session.history(), (2, 0));
    assert_eq!(session.board(), &next);
    for _ in 0..8 {
        driver.block(&[0.25; 128]);
    }
    assert_eq!(driver.block(&[0.25; 128])[127], [0.25 * db(-12.); 2]);
    Ok(())
}

#[test]
fn prepared_side_switch_checks_the_snapshot_and_applies_trim_in_the_same_block() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let base = Preset::empty("A");
    let (mut session, mut driver) = start(base.clone(), format);
    session.swap_sides()?;
    let mut louder = base.clone();
    louder.name = "B".into();
    louder.level_db = 6;
    session.apply(louder.clone())?;
    session.set_matching(true);
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
        session.poll_comparison(true)?;
        if !session.comparison().pending() {
            break;
        }
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(2));
    }
    assert!((session.comparison().trim + 6.).abs() < 0.01);
    driver.block(&[0.1; 128]);
    assert!(session
        .swap_prepared(PreparedTone::new(louder.clone(), format)?)
        .is_err());
    assert!(session.side_b() && session.board() == &louder);
    for next in [&base, &louder] {
        session.swap_prepared(PreparedTone::new(next.clone(), format)?)?;
        assert_eq!(session.board(), next);
        assert!(driver
            .block(&[0.1; 128])
            .as_flattened()
            .iter()
            .all(|v| (v - 0.1).abs() < 1e-4));
    }
    Ok(())
}

#[test]
fn only_file_scenes_that_need_a_new_graph_request_background_preparation() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let dir = tempfile::tempdir()?;
    let model = dir.path().join("amp.nam");
    std::fs::write(&model, br#"{"version":"0.7.0","architecture":"Linear","sample_rate":48000,"config":{"receptive_field":2,"bias":false},"weights":[0.1,0.65]}"#)?;
    let mut board = Preset::empty("Scenes");
    board.lanes[0].push(Pedal::asset(Kind::Nam, model));
    board.lanes[2].push(Pedal::new(Kind::Echo));
    board.store_scene(0)?;
    board.level_db = -3;
    board.store_scene(1)?;
    board.lanes[2][0].enabled = false;
    board.store_scene(2)?;
    board.recall_scene(0)?;
    let (mut session, _driver) = start(board.clone(), format);
    assert!(session.scene_to_prepare(1)?.is_none());
    let next = session.scene_to_prepare(2)?.unwrap();
    session.set_trails(false);
    assert!(session.scene_to_prepare(2)?.is_none());
    session.set_trails(true);
    let wrong = PreparedTone::new(next.clone(), format)?;
    assert!(session.recall_prepared_scene(1, wrong).is_err());
    assert_eq!(session.history(), (0, 0));
    session.recall_prepared_scene(2, PreparedTone::new(next.clone(), format)?)?;
    assert_eq!(session.board(), &next);
    session.undo()?;
    assert_eq!(session.board(), &board);
    session.swap_sides()?;
    assert!(session.scene_to_prepare(2)?.is_none());
    Ok(())
}

#[test]
fn midi_loop_overdub_undo_and_clear_follow_callback_boundaries() -> Result<()> {
    use crate::{
        midi::Message,
        practice::looper::{Action, Mode},
    };
    let dir = tempfile::tempdir()?;
    let (mut s, mut driver) = start(
        Preset::empty("Tap"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let mut midi = MidiController::default();
    let mut press = |s: &mut Session, number| {
        midi.dispatch(
            s,
            dir.path(),
            MidiMode::Looper,
            [127, 127, 0].map(|value| Message::Control { number, value }),
            |_| panic!("Unexpected edit"),
        )
    };
    press(&mut s, 90)?;
    driver.block(&[0.125; 128]);
    driver.block(&[0.125; 128]);
    press(&mut s, 90)?;
    assert_eq!(driver.block(&[0.; 128])[0], [0.125; 2]);
    press(&mut s, 90)?;
    driver.block(&[0.25; 128]);
    assert_eq!(s.loop_status().mode, Mode::Overdub);
    driver.block(&[0.25; 128]);
    assert_eq!(s.loop_status().mode, Mode::Playing);
    assert_eq!(driver.block(&[0.; 128])[0], [0.375; 2]);
    press(&mut s, 92)?;
    assert_eq!(driver.block(&[0.; 128])[0], [0.125; 2]);
    press(&mut s, 92)?;
    assert_eq!(driver.block(&[0.; 128])[0], [0.375; 2]);
    press(&mut s, 91)?;
    driver.block(&[0.; 128]);
    let file = hound::WavReader::open(s.export_loop(dir.path())?)?;
    assert_eq!(file.duration(), 256);
    assert!(file.into_samples::<f32>().all(|s| s.unwrap() == 0.375));
    s.loop_action(Action::Clear)?;
    driver.block(&[0.; 128]);
    assert_eq!(s.loop_status().mode, Mode::Empty);
    assert_eq!(s.loop_status().frames, 0);
    Ok(())
}

#[test]
fn bar_sync_keeps_drums_out_of_the_recorded_phrase() -> Result<()> {
    use crate::practice::looper::{Action, Mode};
    let dir = tempfile::tempdir()?;
    let (mut s, mut driver) = start(
        Preset::empty("Grid"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    s.set_practice(PracticeControl::Tempo, 120);
    s.set_practice(PracticeControl::Beats, 2);
    s.toggle_loop_control(LoopControl::Quantize)?;
    s.toggle_loop_control(LoopControl::Wet)?;
    s.set_drums(1);
    s.loop_action(Action::Record)?;
    let audio = driver.block(&[0.; 128]);
    assert!(audio.iter().any(|x| x[0].abs() > 0.001));
    assert_eq!(s.loop_status().mode, Mode::Recording);
    s.loop_action(Action::Record)?;
    driver.block(&[0.; 128]);
    assert_eq!(s.loop_status().mode, Mode::Closing);
    for _ in 2..376 {
        driver.block(&[0.; 128]);
    }
    assert_eq!(s.loop_status().mode, Mode::Playing);
    assert_eq!(s.loop_status().frames, 48000);
    s.loop_action(Action::Stop)?;
    driver.block(&[0.; 128]);
    let file = hound::WavReader::open(s.export_loop(dir.path())?)?;
    assert_eq!(file.duration(), 48000);
    assert!(file.into_samples::<f32>().all(|s| s.unwrap() == 0.));
    Ok(())
}

#[test]
fn global_locks_override_once_on_start_recall_and_release() -> Result<()> {
    use crate::dsp::locks::{Lock, Locks};
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let mut board = Preset::empty("A");
    board.input_db = -12;
    board.lanes[0].push(Pedal::new(Kind::Doubler).with(&[7, 100]));
    let mut session = Session::new(board.clone(), format, 0, vec![], vec![]);
    let mut locks = Locks::default();
    locks.set(Lock::Doubler, Some([4, 100, 0]))?;
    locks.set(Lock::Input, Some([6, 0, 0]))?;
    session.set_locks(locks)?;
    let mut driver = session.start_offline()?;
    driver.block(&[0.; 128]);
    let mut input = [0.; 128];
    input[0] = 0.1;
    let level = 0.1 * db(6.);
    let frame = driver.block(&input)[0];
    assert!((frame[0] - level).abs() < 1e-6 && frame[1] == 0.);
    let mut next = Preset::empty("B");
    next.input_db = -6;
    session.recall_prepared(PreparedTone::new(next.clone(), format)?, None)?;
    // The delayed right channel crosses the program boundary intact.
    let frame = driver.block(&[0.; 128])[64];
    assert!((frame[1] - level).abs() < 1e-6, "{frame:?}");
    assert_eq!(session.board(), &next);
    assert!(!session.dirty());
    session.undo()?;
    assert_eq!(session.board(), &board);
    session.redo()?;
    assert_eq!(session.locks(), locks);
    session.set_locks(Locks::default())?;
    driver.block(&[0.; 128]);
    let frame = driver.block(&input)[0];
    assert!((frame[0] - 0.1 * db(-6.)).abs() < 1e-6 && frame[0] == frame[1]);
    assert_eq!(session.board(), &next);
    Ok(())
}

#[test]
fn global_gate_and_pitch_work_on_an_empty_rack_and_obey_bypass() -> Result<()> {
    use crate::dsp::locks::{Lock, Locks};
    let (mut session, mut driver) = start(
        Preset::empty("A"),
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let mut locks = Locks::default();
    locks.set(Lock::Gate, Some([-10, 40, 70]))?;
    session.set_locks(locks)?;
    for _ in 0..32 {
        driver.block(&[0.02; 128]);
    }
    assert!(driver.block(&[0.02; 128])[127][0].abs() < 0.001);
    locks.set(Lock::Gate, None)?;
    locks.set(Lock::Transpose, Some([12, 100, 0]))?;
    session.set_locks(locks)?;
    for _ in 0..32 {
        driver.block(&[0.; 128]);
    }
    let mut crossings = 0;
    let mut prev = 0.;
    for n in 0..120 {
        let data = std::array::from_fn::<_, 128, _>(|i| {
            0.1 * (std::f32::consts::TAU * 1000. * (n * 128 + i) as f32 / 48000.).sin()
        });
        for &[sample, _] in driver.block(&data) {
            if n >= 30 && prev < 0. && sample >= 0. {
                crossings += 1;
            }
            prev = sample;
        }
    }
    assert!((478..=482).contains(&crossings), "{crossings}");
    session.set_bypassed(true);
    driver.block(&[0.02; 128]);
    assert_eq!(driver.block(&[0.02; 128])[60], [0.02; 2]);
    assert!(locks.set(Lock::Transpose, Some([30, 100, 0])).is_err());
    assert_eq!(session.history(), (0, 0));
    Ok(())
}

#[test]
fn format_change_is_atomic_while_live_or_after_an_edit() -> Result<()> {
    let board = Preset::empty("A");
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let next = Format {
        rate: 44100,
        size: 64,
    };
    let (mut session, mut driver) = start(board.clone(), format);
    assert!(session
        .apply_format(PreparedTone::new(board.clone(), next)?)
        .is_err());
    assert_eq!(session.format(), format);
    assert_eq!(driver.block(&[0.1; 128]).len(), 128);
    session.stop()?;
    let other = Preset::empty("B");
    assert!(session
        .apply_format(PreparedTone::new(other, next)?)
        .is_err());
    session.apply_format(PreparedTone::new(board, next)?)?;
    let mut driver = session.start_offline()?;
    assert_eq!(driver.block(&[0.1; 64]).len(), 64);
    Ok(())
}

#[test]
fn eq_drag_reaches_both_channels_and_undo_restores_flat_output() -> Result<()> {
    let mut board = Preset::empty("Stereo EQ");
    board.lanes[0].push(Pedal::new(Kind::Peq));
    let slot = Slot { lane: 0, index: 0 };
    let (mut s, mut driver) = start(
        board,
        Format {
            rate: 48000,
            size: 128,
        },
    );
    // Exactly four cycles of 1.5 kHz per block, with ample headroom for a boost.
    let sine =
        std::array::from_fn::<_, 128, _>(|i| (std::f32::consts::TAU * i as f32 / 32.).sin() * 0.1);
    driver.block(&sine);
    s.begin_parameter_edit(slot, 9);
    for values in [[3000, -4], [1500, 6]] {
        s.edit(Edit::ParameterPair {
            slot,
            parameter: 9,
            values,
        })?;
        let block = driver.block(&sine);
        assert!((block[104][0] - 0.1).abs() > 0.001);
    }
    s.finish_parameter_edit();
    assert_eq!(s.history(), (1, 0));
    for v in driver.block(&sine)[104] {
        assert!((v - 0.1 * db(6.)).abs() < 1e-5);
    }
    s.undo()?;
    driver.block(&sine);
    for (frame, expected) in driver.block(&sine).iter().zip(sine) {
        assert_eq!(*frame, [expected; 2]);
    }
    Ok(())
}

#[test]
fn cycling_previews_restores_original_and_does_not_store_monitor_trim() -> Result<()> {
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let base = Preset::empty("Initial");
    let (mut s, mut driver) = start(base.clone(), format);
    let tone = |name| PreparedTone::new(Preset::empty(name), format);
    for keep in [false, true] {
        let mut a = s.audition_at(tone("Initial")?, tone("First")?, -6.)?;
        driver.block(&[0.1; 128]);
        assert!((driver.block(&[0.1; 128])[127][0] - 0.1 * db(-6.)).abs() < 1e-5);
        s.replace_audition(&mut a, tone("Second")?, -12.)?;
        driver.block(&[0.1; 128]);
        assert!((driver.block(&[0.1; 128])[127][0] - 0.1 * db(-12.)).abs() < 1e-5);
        assert_eq!(s.board(), &base);
        s.finish_audition(a, keep)?;
        driver.block(&[0.1; 128]);
        assert_eq!(driver.block(&[0.1; 128])[127], [0.1; 2]);
        assert_eq!(s.history(), (usize::from(keep), 0));
        assert_eq!(s.board().name, if keep { "Second" } else { "Initial" });
    }
    Ok(())
}

#[test]
fn selected_eq_spectrum_taps_only_that_slot_and_solo_is_monitor_only() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut board = Preset::empty("Tap");
    board.lanes[0].push(Pedal::new(Kind::Gain).with(&[-6]));
    board.lanes[2].push(Pedal::new(Kind::Peq).with(&[1500, 6, 10]));
    let slot = Slot { lane: 2, index: 0 };
    let (mut s, mut driver) = start(
        board,
        Format {
            rate: 48000,
            size: 128,
        },
    );
    let target = Some((slot, None));
    s.spectrum(target);
    let sine = |period: f32| {
        std::array::from_fn::<_, 128, _>(|i| {
            0.1 * (std::f32::consts::TAU * i as f32 / period).sin()
        })
    };
    for _ in 0..48 {
        driver.block(&sine(32.));
    }
    let start = Instant::now();
    let trace = loop {
        if let Some(t) = s.spectrum(target) {
            break t;
        }
        assert!(start.elapsed().as_secs() < 3);
        std::thread::sleep(Duration::from_millis(5));
    };
    for (curve, expected) in [(trace.before, -26.), (trace.after, -20.)] {
        let peak = curve.into_iter().fold(-120., f32::max);
        assert!((peak - expected).abs() < 0.2, "{peak} vs {expected}");
    }
    s.spectrum(Some((slot, Some(0))));
    s.toggle_recording(dir.path())?;
    for _ in 0..8 {
        driver.block(&sine(4.));
    }
    let heard = driver.block(&sine(4.))[125][0];
    assert!(heard.abs() < 0.012);
    s.toggle_recording(dir.path())?;
    let wet = s
        .transport()
        .last_take()
        .unwrap()
        .to_string_lossy()
        .replace("-dry.wav", "-wet.wav");
    let mut file = hound::WavReader::open(wet)?;
    let samples = file
        .samples::<f32>()
        .collect::<std::result::Result<Vec<_>, _>>()?;
    assert!(samples[samples.len() - 6].abs() > 0.045);
    s.spectrum(None);
    driver.block(&sine(4.));
    assert!(driver.block(&sine(4.))[125][0].abs() > 0.045);
    Ok(())
}

#[test]
fn instrument_eq_tracks_the_profile_across_live_board_changes_and_bypass() -> Result<()> {
    for (rate, size) in [(44100, 64), (48000, 128), (96000, 512)] {
        let (mut s, mut driver) = start(Preset::empty("A"), Format { rate, size });
        let mut bank = Instruments::default();
        bank.save(&mut s, "Flat")?;
        let mut locks = s.locks();
        assert!(locks.set_compensation([0, 13, 0, 0]).is_err());
        locks.set_compensation([0, 6, 0, 0])?;
        s.set_locks(locks)?;
        bank.save(&mut s, "Mid boost")?;
        bank.store_chain(1, &s)?;
        bank.load(&mut s, 0)?;
        s.recall(Preset::empty("B"))?;
        let mut measure = || {
            let mut input = vec![0.; size];
            let mut power = [0f64; 2];
            for block in 0..120 {
                for (j, v) in input.iter_mut().enumerate() {
                    *v = 0.04
                        * (std::f64::consts::TAU * 400. * (block * size + j) as f64 / rate as f64)
                            .sin() as f32;
                }
                let out = driver.block(&input);
                if block >= 60 {
                    for (x, y) in input.iter().zip(out) {
                        assert_eq!(y[0], y[1]);
                        power[0] += f64::from(*x).powi(2);
                        power[1] += f64::from(y[0]).powi(2);
                    }
                }
            }
            10. * (power[1] / power[0]).log10()
        };
        assert!(measure().abs() < 0.001);
        bank.load(&mut s, 1)?;
        assert_eq!(s.board().name, "A");
        assert!((measure() - 6.).abs() < 0.02);
        s.recall(Preset::empty("C"))?;
        assert!((measure() - 6.).abs() < 0.02);
        s.set_bypassed(true);
        assert!(measure().abs() < 0.001);
        s.set_bypassed(false);
        bank.load(&mut s, 0)?;
        assert!(measure().abs() < 0.001);
        assert_eq!(s.board().name, "C");
    }
    Ok(())
}

#[test]
fn dry_and_wet_play_directly_and_only_explicit_reamp_uses_the_new_rig() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut board = Preset::empty("Record");
    board.level_db = -6;
    let (mut session, mut driver) = start(
        board,
        Format {
            rate: 48000,
            size: 128,
        },
    );
    session.set_practice(PracticeControl::Track, 100);
    session.toggle_recording(dir.path())?;
    for _ in 0..12 {
        driver.block(&[0.2; 128]);
    }
    session.toggle_recording(dir.path())?;
    let dry = session.transport().last_take().unwrap().to_owned();
    let wet = std::path::PathBuf::from(dry.to_string_lossy().replace("-dry.wav", "-wet.wav"));
    let mut other = Preset::empty("Preview");
    other.level_db = -12;
    session.recall(other)?;
    for _ in 0..40 {
        driver.block(&[0.; 128]);
    }
    for (file, reamp, gain) in [(&dry, false, 0.), (&wet, false, -6.), (&dry, true, -12.)] {
        session.load_track(file.clone(), reamp)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !session.poll_track()? {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(2));
        }
        let heard = driver.block(&[0.; 128])[75][0];
        let expected = 0.2 * crate::dsp::db(gain);
        assert!(
            (heard - expected).abs() < 1e-5,
            "{file:?}, reamp={reamp}, {heard} vs {expected}"
        );
        let duration = session.transport().duration();
        session.cue(0.)?;
        session.playback(Playback::SeekBy(duration / 4.))?;
        session.playback(Playback::SeekBy(duration / 4.))?;
        assert_eq!(session.playback_position(), duration / 2.);
        session.playback(Playback::SeekBy(5.))?;
        driver.block(&[0.; 128]);
        assert!(!session.monitor_status().unwrap().playing);
        assert_eq!(session.playback_position(), duration);
        session.playback(Playback::Toggle)?;
        driver.block(&[0.; 128]);
        assert!(session.playback_position() < duration);
        session.playback(Playback::SeekBy(-5.))?;
        assert_eq!(session.playback_position(), 0.);
    }
    Ok(())
}

#[test]
fn takes_play_on_the_output_clock_without_an_input_or_a_second_pass_through_the_rig() -> Result<()>
{
    let dir = tempfile::tempdir()?;
    let format = Format {
        rate: 48_000,
        size: 128,
    };
    let mut preset = Preset::empty("Capture");
    preset.level_db = -6;
    let (mut s, mut input) = start(preset, format);
    s.toggle_recording(dir.path())?;
    for _ in 0..16 {
        input.block(&[0.25; 128]);
    }
    s.stop()?;
    drop(input);
    let dry = s.transport().last_take().unwrap().to_owned();
    let wet = dry.with_file_name(
        dry.file_name()
            .unwrap()
            .to_str()
            .unwrap()
            .replace("-dry.wav", "-wet.wav"),
    );
    let mut other = Preset::empty("Another rig");
    other.level_db = -18;
    s.recall(other)?;
    s.set_practice(PracticeControl::Track, 100);
    s.set_practice(PracticeControl::Click, 100);

    for (take, expected) in [(dry, 0.25), (wet, 0.25 * db(-6.))] {
        s.load_track(take, false)?;
        let deadline = Instant::now() + Duration::from_secs(5);
        while !s.poll_track()? {
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(1));
        }
        assert!(s.can_play());
        assert!(!s.has_audio_output());
        let error = s.playback(Playback::Toggle).unwrap_err();
        assert!(matches!(
            error.downcast_ref::<Diagnostic>(),
            Some(Diagnostic::NoOutput)
        ));
        assert!(!s.has_audio_output());
        let mut output = s.start_preview_offline()?;
        assert!(s.is_playing() && s.monitor_status().is_none());
        assert!(s.toggle_recording(dir.path()).is_err());
        let mut block = [[0.; 2]; 315];
        output.render(&mut block);
        for sample in block[128..].as_flattened() {
            assert!((sample - expected).abs() < 1e-5);
        }
        let levels = s.take_levels().unwrap();
        assert_eq!(levels.input, 0.);
        assert!((levels.protected - expected).abs() < 1e-5);
        assert_eq!(s.playback_position(), 315. / 48000.);
        s.playback(Playback::Toggle)?;
        assert!(!s.has_audio_output());
        assert_eq!(s.playback_position(), 315. / 48000.);
        drop(output);

        let mut output = s.start_preview_offline()?;
        output.render(&mut block[..20]);
        assert_eq!(s.playback_position(), 335. / 48000.);
        s.set_muted(true);
        output.render(&mut block);
        assert_eq!(block[128..], [[0.; 2]; 187]);
        s.set_muted(false);
        s.set_master_db(24);
        output.render(&mut block);
        let levels = s.take_levels().unwrap();
        assert!(levels.output > 1. && levels.reduction_db > 0.);
        assert!((levels.protected - 0.8912509).abs() < 1e-5);
        s.set_master_db(0);
        s.set_region(0., 0.01)?;
        s.cue(0.009)?;
        output.render(&mut block);
        assert!(s.is_playing() && s.playback_position() < 0.01);
        s.playback(Playback::ClearRegion)?;
        s.cue(s.transport().duration())?;
        assert!(!s.is_playing());
        s.playback(Playback::Toggle)?;
        output.render(&mut block[..20]);
        assert_eq!(s.playback_position(), 20. / 48000.);
        s.cue(s.transport().duration() - 0.001)?;
        output.render(&mut block);
        assert!(!s.is_playing());
        s.poll()?;
        assert_eq!(s.playback_position(), 0.);
        assert!(!s.has_audio_output());
    }

    let mut output = s.start_preview_offline()?;
    output.render(&mut [[0.; 2]; 77]);
    let mut live = s.start_offline()?;
    assert!(s.is_monitoring() && !s.is_playing());
    assert_eq!(s.playback_position(), 77. / 48000.);
    s.playback(Playback::Toggle)?;
    live.block(&[0.; 128]);
    s.stop()?;
    assert_eq!(s.playback_position(), 205. / 48000.);
    Ok(())
}

#[test]
fn live_take_uses_the_output_clock_and_respects_mute_without_monitoring() -> Result<()> {
    use crate::practice::mixdown::{LiveMix, Mixdown};
    let dir = tempfile::tempdir()?;
    let format = Format {
        rate: 48000,
        size: 128,
    };
    let (mut session, mut input) = start(Preset::empty("Capture"), format);
    session.toggle_recording(dir.path())?;
    for _ in 0..16 {
        input.block(&[0.25; 128]);
    }
    session.stop()?;
    drop(input);
    let mut mix = Mixdown {
        mute: [false, true, true, true],
        ..Default::default()
    };
    let (source, faders) = LiveMix::prepare(session.transport().last_take().unwrap(), &mix)?;
    let (mut preview, mut output) =
        crate::audio::PreviewDriver::open(format, session.initial_controls());
    preview.practice.load_mix(Some(source));
    preview.practice.play(true);
    session.preview = Some(preview);
    let mut block = [[0.; 2]; 315];
    output.render(&mut block);
    assert_eq!(block[314], [0.25; 2]);
    mix.levels[0] = 50;
    faders.update(&mix);
    output.render(&mut block);
    assert_eq!(block[314], [0.125; 2]);
    session.set_muted(true);
    output.render(&mut block);
    assert_eq!(block[314], [0.; 2]);
    assert!(!session.is_monitoring() && session.is_playing());
    for _ in 0..4 {
        output.render(&mut block)
    }
    session.poll()?;
    assert!(!session.has_audio_output());
    Ok(())
}
