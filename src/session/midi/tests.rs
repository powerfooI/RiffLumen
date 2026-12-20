use super::*;
use crate::{editor::Slot, preset::factory, Diagnostic, Format};

fn session() -> Session {
    Session::new(
        factory(1),
        Format {
            rate: 48_000,
            size: 128,
        },
        0,
        vec![],
        vec![],
    )
}

fn cc(number: u8, value: u8) -> Message {
    Message::Control { number, value }
}

#[test]
fn suspended_switches_remain_held_and_each_tap_advances_once() -> Result<()> {
    let mut controller = MidiController::default();
    let mut session = session();
    let songs = [factory(1), factory(2), factory(4)];
    let root = tempfile::tempdir()?;
    controller.dispatch(
        &mut session,
        root.path(),
        MidiMode::Suspended,
        [cc(94, 127), Message::Program(0)],
        |_| panic!("suspended"),
    )?;
    let mut changes = vec![];
    controller.dispatch(
        &mut session,
        root.path(),
        MidiMode::Setlist {
            songs: &songs,
            selected: 0,
        },
        [
            cc(94, 127),
            cc(94, 0),
            cc(94, 127),
            cc(94, 127),
            cc(94, 0),
            cc(94, 64),
        ],
        |change| changes.push(change),
    )?;
    assert_eq!(changes, [MidiChange::Song(1), MidiChange::Song(2)]);
    assert_eq!(session.board(), &songs[2]);
    Ok(())
}

#[test]
fn explicit_bindings_override_shortcuts_and_sweeps_batch_before_a_scene() -> Result<()> {
    let mut session = session();
    let mut board = session.board().clone();
    board.seed_scenes()?;
    board.scene_cc[0] = Some(90);
    session.recall(board)?;
    let mut controller = MidiController::default();
    let mut changes = vec![];
    controller.learn = Some(Binding::Parameter {
        slot: Slot { lane: 0, index: 0 },
        parameter: 0,
    });
    let history = session.history().0;
    let root = tempfile::tempdir()?;
    controller.dispatch(
        &mut session,
        root.path(),
        MidiMode::Looper,
        [cc(11, 0), cc(11, 64), cc(11, 127), cc(90, 127), cc(90, 127)],
        |change| changes.push(change),
    )?;
    assert_eq!(
        changes,
        [
            MidiChange::Edited(Feedback::Bound(11)),
            MidiChange::Scene(0)
        ]
    );
    assert_eq!(session.history().0, history + 2);
    assert!(session.board().scene_matches(0));
    session.undo()?;
    assert_eq!(session.board().lanes[0][0].values[0], 18);
    Ok(())
}

#[test]
fn a_program_replaces_pending_controls_before_a_later_error() -> Result<()> {
    let mut controller = MidiController::default();
    let mut session = session();
    let mut changes = vec![];
    controller.learn = Some(Binding::Switch(Slot { lane: 0, index: 0 }));
    let root = tempfile::tempdir()?;
    let error = controller
        .dispatch(
            &mut session,
            root.path(),
            MidiMode::Looper,
            [cc(11, 0), Message::Program(4), cc(90, 127)],
            |change| changes.push(change),
        )
        .unwrap_err();
    assert!(matches!(
        error.downcast_ref::<Diagnostic>(),
        Some(Diagnostic::MonitorRequired)
    ));
    assert_eq!(changes, [MidiChange::Program(Some(Entry::Factory(4)))]);
    assert_eq!(session.board(), &factory(4));
    assert_eq!(session.history(), (1, 0));
    session.undo()?;
    assert_eq!(session.board(), &factory(1));
    Ok(())
}
