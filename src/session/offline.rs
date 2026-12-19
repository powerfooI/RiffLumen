//! Exercise the public session commands without manually publishing to Live.
use super::*;
use crate::{
    audio::offline::{open, Driver},
    preset::{Kind, Pedal},
};

fn start(board: Preset, format: Format) -> (Session, Driver) {
    let mut session = Session::new(board, format, 0, vec![], vec![]);
    let (monitor, mut driver) = open(format, session.board(), session.initial_controls()).unwrap();
    session.attach(monitor).unwrap();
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
    let dry = session.transport.last_take.unwrap();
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
    assert_eq!(s.transport.mix.bpm, 120);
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
    assert!(!s.transport.mix.repeat);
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
