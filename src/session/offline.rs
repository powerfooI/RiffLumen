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
            session.swap_sides(0.)?;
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
