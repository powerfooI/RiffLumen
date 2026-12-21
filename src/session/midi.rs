//! MIDI routing on the control thread. A client chooses the active shortcuts,
//! and receives notifications only for changes already applied to the session.
use super::{Program, Session, Song};
use crate::{
    editor::{Binding, Edit, Feedback},
    library::Entry,
    midi::{Footswitches, Message},
    practice::looper::Action,
    preset::Preset,
    Result,
};
use std::path::Path;

#[derive(Default)]
pub struct MidiController {
    pub learn: Option<Binding>,
    switches: Footswitches,
    // Reuse the batch buffer for continuous expression sweeps.
    pending: Vec<Edit>,
}

pub enum MidiMode<'a> {
    /// Track switch levels but ignore actions during a modal operation.
    Suspended,
    Performance,
    Looper,
    Setlist {
        songs: &'a [Preset],
        selected: usize,
    },
}

#[derive(Debug, PartialEq, Eq)]
pub enum MidiChange {
    Program(Option<Entry>),
    Song(usize),
    Scene(usize),
    Edited(Feedback),
}

/// A recall the caller must prepare before consuming the remaining messages.
#[derive(Debug, PartialEq, Eq)]
pub enum MidiRecall {
    Program(u8),
    Song(usize),
    Scene(usize),
}

impl MidiController {
    /// Consecutive controls make one undo step. Scene recall ends a batch.
    /// A successful program or song change supersedes queued controls for the
    /// old board. Earlier notifications remain valid if a later command fails.
    pub fn dispatch(
        &mut self,
        session: &mut Session,
        root: &Path,
        mode: MidiMode<'_>,
        events: impl IntoIterator<Item = Message>,
        notify: impl FnMut(MidiChange),
    ) -> Result<()> {
        self.run(session, Some(root), mode, events, notify)?;
        Ok(())
    }

    /// Like dispatch, but yield at the first recall so a graphical client can
    /// prepare files off-thread. Resume with the same iterator after applying it.
    pub fn dispatch_until_recall(
        &mut self,
        session: &mut Session,
        mode: MidiMode<'_>,
        events: &mut impl Iterator<Item = Message>,
        notify: impl FnMut(MidiChange),
    ) -> Result<Option<MidiRecall>> {
        self.run(session, None, mode, events, notify)
    }

    fn run(
        &mut self,
        session: &mut Session,
        root: Option<&Path>,
        mut mode: MidiMode<'_>,
        events: impl IntoIterator<Item = Message>,
        mut notify: impl FnMut(MidiChange),
    ) -> Result<Option<MidiRecall>> {
        let pending = &mut self.pending;
        pending.clear();
        for event in events {
            let pressed = match event {
                Message::Control { number, value } => self.switches.press(number, value),
                Message::Program(_) => false,
            };
            if matches!(mode, MidiMode::Suspended) {
                continue;
            }
            let (number, value) = match event {
                Message::Control { number, value } => (number, value),
                Message::Program(pc) => {
                    self.learn = None;
                    let Some(root) = root else {
                        return Ok(Some(MidiRecall::Program(pc)));
                    };
                    if let Some(program) = Program::load(root, pc)? {
                        session.recall_from(program.board, program.entry.clone())?;
                        pending.clear();
                        notify(MidiChange::Program(program.entry));
                    }
                    continue;
                }
            };
            let board = session.board();
            // Explicit scene and effect bindings take priority over shortcuts.
            if (90..=94).contains(&number)
                && board.scene_cc_available(0, number)
                && !board.scene_cc.contains(&Some(number))
            {
                match (&mut mode, number) {
                    (MidiMode::Looper, 90..=92) => {
                        if pressed {
                            let action = [Action::Record, Action::Stop, Action::Undo]
                                [usize::from(number - 90)];
                            session.loop_action(action)?;
                        }
                        continue;
                    }
                    (MidiMode::Setlist { songs, selected }, 93..=94) => {
                        if pressed && !songs.is_empty() {
                            let song = if number == 93 {
                                Song::Previous
                            } else {
                                Song::Next
                            };
                            if root.is_none() {
                                return Ok(Some(MidiRecall::Song(
                                    song.index(*selected, songs.len())?,
                                )));
                            }
                            *selected = session.recall_song(songs, *selected, song)?;
                            pending.clear();
                            notify(MidiChange::Song(*selected));
                        }
                        continue;
                    }
                    _ => {}
                }
            }
            if let Some(target) = self.learn.take() {
                let bind = Edit::Bind { target, number };
                if matches!(target, Binding::Scene(_)) {
                    // The next message can already address the new scene switch.
                    notify(MidiChange::Edited(session.edit(bind)?));
                    continue;
                }
                pending.push(bind);
            } else if let Some(i) = board.scene_cc.iter().position(|&n| n == Some(number)) {
                if pressed {
                    flush(session, pending, &mut notify)?;
                    if root.is_none() {
                        return Ok(Some(MidiRecall::Scene(i)));
                    }
                    session.recall_scene(i)?;
                    notify(MidiChange::Scene(i));
                }
                continue;
            }
            pending.push(Edit::Control { number, value });
        }
        flush(session, pending, &mut notify)?;
        Ok(None)
    }
}

fn flush(
    session: &mut Session,
    pending: &mut Vec<Edit>,
    notify: &mut impl FnMut(MidiChange),
) -> Result<()> {
    if !pending.is_empty() {
        let feedback = session.edit_many(pending.drain(..))?;
        if feedback != Feedback::Unchanged {
            notify(MidiChange::Edited(feedback));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
