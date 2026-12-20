//! Apply loaded preferences and present recovery decisions to the user.
use super::{Panel, Settings};
use crate::terminal_text::TerminalText;
use rifflumen::{
    persistence::{Access, Restored, Snapshot, Store},
    Result,
};

impl Panel {
    pub(super) fn snapshot(&self) -> Snapshot<'_> {
        Snapshot {
            session: &self.session,
            shelf: &self.tools.shelf,
            language: self.lang,
            compact: self.deck.compact,
        }
    }

    pub(super) fn open_store(&mut self, s: &Settings) -> Store {
        let (store, loaded) = Store::open(&s.home, &mut self.session, s.explicit);
        match loaded {
            Ok(Some(state)) => self.apply_preferences(state),
            Ok(None) => {}
            Err(e) => {
                self.message = self
                    .lang
                    .resume_error(crate::terminal_text::describe(self.lang, e.as_ref()))
            }
        }
        self.deck.recovering = store.needs_recovery();
        match store.access() {
            Access::Busy => self.message = self.lang.session_busy().into(),
            Access::Deferred => self.message = self.lang.recovery_pending().into(),
            Access::Unavailable(e) => self.message = self.lang.home_readonly(e),
            _ => {}
        }
        store
    }

    fn apply_preferences(&mut self, state: Restored) {
        self.lang = state.language.unwrap_or(self.lang);
        self.deck.compact = state.compact;
        self.tools.song = 0;
        self.tools.shelf = state.shelf;
        if state.route_missing {
            self.message = self.lang.route_missing().into();
        }
    }

    pub(super) fn recover(&mut self, store: &mut Store) -> Result<()> {
        let state = store.recover(&mut self.session)?;
        self.apply_preferences(state);
        if matches!(store.access(), Access::Protected) {
            self.message = self.lang.recovery_read_only().into();
        } else if self.message.is_empty() {
            self.message = self.lang.recovered().into();
        }
        Ok(())
    }
}
