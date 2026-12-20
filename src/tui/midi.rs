//! Map terminal focus to shared MIDI shortcuts and update visual selections.
use super::{Page, Panel, Settings};
use rifflumen::{
    midi::Message,
    session::{MidiChange, MidiMode},
    Result,
};

impl Panel {
    pub(super) fn midi_events(
        &mut self,
        events: impl IntoIterator<Item = Message>,
        s: &Settings,
    ) -> Result<()> {
        let mode = match self.tools.page {
            Page::Save => MidiMode::Suspended,
            Page::Looper => MidiMode::Looper,
            Page::Setlist => MidiMode::Setlist {
                songs: self.tools.shelf.setlist(),
                selected: self.tools.song,
            },
            _ => MidiMode::Performance,
        };
        let mut changes = Vec::new();
        let result = self
            .tools
            .midi
            .dispatch(&mut self.session, &s.home, mode, events, |change| {
                changes.push(change)
            });
        // Earlier events in the burst may have succeeded before a later error.
        for change in changes {
            match change {
                MidiChange::Edited(feedback) => self.after_edit(feedback),
                MidiChange::Program(entry) => {
                    self.after_recall();
                    if let Some(entry) = entry {
                        self.tools.visit(entry);
                    }
                }
                MidiChange::Song(i) => {
                    self.tools.song = i;
                    self.tools.reset_cursor();
                }
                MidiChange::Scene(i) => self.after_scene(i),
            }
        }
        result
    }
}
