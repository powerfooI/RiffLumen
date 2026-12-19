//! Navigation, cursors and dispatch for the terminal workbench.
use super::{KeyCode, KeyEvent, Note, Panel, Settings};
use rifflumen::{editor::AssetTarget, library, Result};
use Page::*;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Board,
    Chain,
    Add,
    Library,
    Jam,
    Looper,
    Setlist,
    Routing,
    Calibrate,
    Compare,
    Performance,
    Scenes,
    Save,
}
#[derive(Default)]
pub(super) struct Tools {
    pub page: Page,
    pub scene: usize,
    pub song: usize,
    pub route_cursor: usize,
    pub chain: super::chain::Chain,
    pub lane: usize,
    pub row: usize,
    pub param: usize,
    pub index: usize,
    pub category: usize,
    pub asset_target: AssetTarget,
    pub catalog: library::Catalog,
    pub shelf: super::state::Shelf,
    pub protect_session: bool,
    pub compare: super::compare::Comparison,
    pub library_return: Page,
    pub query: Option<String>,
    pub save: super::browser::SaveForm,
    pub note: Option<Note>,
    pub jam: usize,
    pub midi: super::midi::Bindings,
}
impl Tools {
    pub fn typing(&self) -> bool {
        self.page == Save || (self.page == Library && self.query.is_some())
    }

    pub fn change_category(&mut self, category: usize) {
        // A replacement slot belongs to the previously selected effect type.
        if self.category != category && matches!(self.asset_target, AssetTarget::Replace(_)) {
            self.asset_target = AssetTarget::Auto;
        }
        self.category = category;
        self.query = None;
        self.shelf.filter = 0;
    }

    pub fn reset_cursor(&mut self) {
        self.chain = Default::default();
        self.asset_target = AssetTarget::Auto;
        self.row = 0;
        self.param = 0;
        self.lane = 0;
    }
    pub fn open(&mut self, page: Page) {
        self.asset_target = AssetTarget::Auto;
        if page == Chain {
            self.param = 0;
        }
        self.page = if self.page == page { Board } else { page };
    }
    pub fn back(&mut self) {
        self.page = match self.page {
            Add => Chain,
            Library if self.asset_target != AssetTarget::Auto => Chain,
            Library => self.library_return,
            Save => self.save.previous,
            _ => Board,
        };
    }
}

impl Panel {
    pub(super) fn tool_key(&mut self, key: KeyEvent, s: &Settings) -> Result<()> {
        match self.tools.page {
            Routing => self.route_key(key.code),
            Setlist
                if key.kind == crossterm::event::KeyEventKind::Repeat
                    && !matches!(key.code, KeyCode::Up | KeyCode::Down) =>
            {
                Ok(())
            }
            Setlist => self.song_key(key.code),
            Chain => self.chain_key(key, s),
            Add => self.add_key(key.code, s),
            Library => self.library_key(key.code, s),
            Jam => self.jam_key(key.code),
            Looper
                if key.kind == crossterm::event::KeyEventKind::Repeat
                    && !matches!(key.code, KeyCode::Left | KeyCode::Right) =>
            {
                Ok(())
            }
            Looper => self.loop_key(key.code, s),
            Compare => match key.code {
                KeyCode::Tab | KeyCode::BackTab => self.swap(),
                KeyCode::Right if !self.session.side_b() => self.swap(),
                KeyCode::Left if self.session.side_b() => self.swap(),
                KeyCode::Char('c' | 'C') => {
                    self.session.end_comparison();
                    self.tools.page = Board;
                    Ok(())
                }
                KeyCode::Char('o' | 'O' | 'y' | 'Y') | KeyCode::Enter => self.jam_key(key.code),
                _ => Ok(()),
            },
            Scenes => self.scene_key(key.code, s),
            Performance => Ok(()),
            Board | Save | Calibrate => Ok(()),
        }
    }
}
