//! Plugin programs have their own save targets. A slot write must not move
//! the preset's save point, and an unreadable slot must never be overwritten.
use super::*;
use rifflumen::{library::PLUGIN_SLOTS, preset::Preset, session::PreparedTone};
use std::path::Path;

#[derive(Default)]
pub enum ProgramSlot {
    #[default]
    Empty,
    Occupied(Box<Preset>),
    Unavailable,
}

impl ProgramSlot {
    fn read(home: &Path, n: usize) -> Self {
        match home.join("plugin").join(format!("{n}.json")).try_exists() {
            Ok(false) => Self::Empty,
            Ok(true) => library::slot(home, n)
                .map(|p| Self::Occupied(Box::new(p)))
                .unwrap_or(Self::Unavailable),
            Err(_) => Self::Unavailable,
        }
    }
}

impl Rig {
    pub(super) fn slots(&mut self) -> Result<()> {
        let home = self.home.clone();
        self.set_page(Page::Slots);
        self.prepare(
            move |_| Ok(std::array::from_fn(|i| ProgramSlot::read(&home, i + 1))),
            |r, slots: [ProgramSlot; PLUGIN_SLOTS]| {
                r.slots = slots;
                Ok(())
            },
        )
    }

    pub(super) fn read_slot(&mut self, n: usize) -> Result<()> {
        let home = self.home.clone();
        self.prepare(
            move |format| PreparedTone::new(library::slot(&home, n)?, format),
            |r, tone| {
                r.session.recall_prepared(tone, None)?;
                r.recall_entry(None);
                Ok(())
            },
        )
    }

    pub fn write_slot(&mut self, n: usize, replace: bool) -> Result<()> {
        if self.page != Page::Slots
            || self.loading()
            || self.needs_recovery()
            || !(1..=PLUGIN_SLOTS).contains(&n)
        {
            return Err("Invalid slot".into());
        }
        match (&self.slots[n - 1], replace) {
            (ProgramSlot::Occupied(old), true) if library::slot(&self.home, n)? == **old => {}
            (ProgramSlot::Empty, false) => {}
            _ => return Err(rifflumen::Diagnostic::PresetChanged.into()),
        }
        let name = self.session.board().name.clone();
        match self
            .session
            .save_as(&self.home, &name, SaveTarget::Slot(n), replace)?
        {
            SaveOutcome::NeedsConfirmation => {
                return Err(rifflumen::Diagnostic::PresetChanged.into())
            }
            SaveOutcome::Written(_) => self.slots[n - 1] = ProgramSlot::read(&self.home, n),
        }
        self.message = format!(
            "{} {n:02}",
            self.text("Saved to user slot", "已保存到用户槽位")
        );
        Ok(())
    }
}
