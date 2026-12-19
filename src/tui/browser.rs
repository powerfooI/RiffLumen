//! Preset browser, asset selection and the Save As dialog.
use super::{
    cycle, library, Category, KeyCode,
    Page::{self, *},
    Panel, Settings, Tools,
};
use rifflumen::{
    editor::{load_asset_with_info, AssetTarget},
    preset::Kind,
    session::{SaveOutcome, SaveTarget},
    Result,
};

#[derive(Default)]
pub(super) struct SaveForm {
    pub name: String,
    pub confirm: bool,
    pub slot: usize,
    pub previous: Page,
}

impl Tools {
    pub fn begin_save(&mut self, title: &str) {
        self.save.previous = self.page;
        self.save.name = title
            .chars()
            .filter(|c| SaveTarget::allows_name_char(*c))
            .take(36)
            .collect();
        self.save.confirm = false;
        self.save.slot = 0;
        self.page = Save;
    }
    pub fn refresh(&mut self, s: &Settings) -> Result<()> {
        self.index = 0;
        self.query = None;
        self.catalog = library::Catalog::default();
        self.catalog = library::Catalog::open(&s.home, Category::ALL[self.category])?;
        self.refilter();
        Ok(())
    }
    pub fn visit(&mut self, entry: library::Entry) {
        self.shelf.visit(entry);
        if self.page == Library && self.shelf.filter == 2 {
            self.refilter();
        }
    }
    pub fn refilter(&mut self) {
        let section = if self.category <= 2 {
            self.shelf.section()
        } else {
            None
        };
        self.catalog
            .filter_collection(self.query.as_deref().unwrap_or_default(), section);
        self.index = self.index.min(self.catalog.len().saturating_sub(1));
    }
    pub fn filter_key(&mut self, code: KeyCode) -> bool {
        let Some(query) = &mut self.query else {
            return false;
        };
        match code {
            KeyCode::Esc => self.query = None,
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char('*') if self.category <= 2 => return false,
            KeyCode::Char(c) if !c.is_control() && query.len() < 128 => query.push(c),
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Enter
            | KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Left
            | KeyCode::Right => return false,
            _ => return true,
        }
        self.refilter();
        self.index = 0;
        true
    }
}
impl Panel {
    pub(super) fn save_key(&mut self, key: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match key {
            KeyCode::Esc => t.back(),
            KeyCode::Tab | KeyCode::BackTab => {
                t.save.slot = cycle(t.save.slot, library::PLUGIN_SLOTS + 1, key == KeyCode::Tab);
                t.save.confirm = false;
            }
            KeyCode::Backspace => {
                t.save.name.pop();
                t.save.confirm = false;
            }
            KeyCode::Delete => {
                t.save.name.clear();
                t.save.confirm = false;
            }
            KeyCode::Char(c)
                if SaveTarget::allows_name_char(c) && t.save.name.chars().count() < 36 =>
            {
                t.save.name.push(c);
                t.save.confirm = false;
            }
            KeyCode::Enter => {
                let target = if t.save.slot == 0 {
                    SaveTarget::Preset
                } else {
                    SaveTarget::Slot(t.save.slot)
                };
                let SaveOutcome::Written(path) =
                    self.session
                        .save_as(&s.home, &t.save.name, target, t.save.confirm)?
                else {
                    t.save.confirm = true;
                    return Ok(());
                };
                t.back();
                if t.save.slot == 0 {
                    t.shelf.visit(library::Entry::File(path.clone()));
                    self.message = self.lang.saved(path.display());
                } else {
                    self.message = self.lang.saved_slot(t.save.slot);
                }
                if t.page == Library {
                    t.refresh(s)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn browse(&mut self, s: &Settings) -> Result<()> {
        if self.tools.page == Library {
            self.tools.back();
        } else {
            if self.tools.page == Compare {
                self.tools.change_category(0);
            }
            self.tools.library_return = if self.tools.page == Compare {
                Compare
            } else {
                Board
            };
            self.tools.open(Library);
            self.tools.refresh(s)?;
        }
        Ok(())
    }
    pub(super) fn library_key(&mut self, k: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match k {
            KeyCode::Right | KeyCode::Left | KeyCode::Tab | KeyCode::BackTab => {
                t.change_category(cycle(
                    t.category,
                    Category::ALL.len(),
                    matches!(k, KeyCode::Right | KeyCode::Tab),
                ));
                t.refresh(s)?;
            }
            KeyCode::Char('v' | 'V') => {
                t.asset_target = AssetTarget::Auto;
                t.lane = cycle(t.lane, 3, true);
                t.row = 0;
                t.param = 0;
            }
            KeyCode::Char('f' | 'F') if t.category <= 2 => {
                t.shelf.filter = cycle(t.shelf.filter, 3, true);
                t.index = 0;
                t.refilter();
            }
            KeyCode::Char('*') if t.category <= 2 => {
                if let Some(entry) = t.catalog.get(t.index).cloned() {
                    t.shelf.toggle(entry);
                    t.refilter();
                }
            }
            KeyCode::Char('u' | 'U') => t.refresh(s)?,
            KeyCode::Char('/') => t.query = Some(String::new()),
            KeyCode::Up | KeyCode::Down if !t.catalog.is_empty() => {
                t.index = cycle(t.index, t.catalog.len(), k == KeyCode::Down)
            }
            KeyCode::Enter => {
                let path = match t.catalog.get(t.index).ok_or(self.lang.no_file())? {
                    library::Entry::Factory(i) => {
                        let i = *i;
                        let preset = super::factory(i);
                        self.recall(preset)?;
                        self.tools.visit(library::Entry::Factory(i));
                        self.tools.page = self.tools.library_return;
                        return Ok(());
                    }
                    library::Entry::File(path) => path.clone(),
                };
                let kind = Category::ALL[t.category];
                match kind {
                    Category::Preset => {
                        let next = library::load(&path)?;
                        self.recall(next)?;
                        self.tools.visit(library::Entry::File(path));
                        self.tools.page = self.tools.library_return;
                    }
                    Category::Cabinet | Category::Model => {
                        let mut next = self.session.board().clone();
                        let kind = if kind == Category::Model {
                            Kind::Nam
                        } else {
                            Kind::Ir
                        };
                        let target = t.asset_target;
                        let (trim, info) = load_asset_with_info(
                            &mut next,
                            t.lane,
                            target,
                            kind,
                            path.canonicalize()?,
                            s.rate,
                        )?;
                        self.apply(next)?;
                        self.tools.param = 0;
                        self.tools.visit(library::Entry::File(path));
                        self.message = self.lang.loaded(kind.name(), trim);
                        if let Some(ir) = info.filter(|ir| ir.period < ir.taps) {
                            self.message
                                .push_str(&self.lang.repeated_ir(ir.taps / ir.period, ir.period));
                        }
                        match target {
                            AssetTarget::Auto => self.tools.row = 0,
                            AssetTarget::Insert(i) | AssetTarget::Replace(i) => {
                                self.tools.row = i + 1;
                                self.tools.page = Chain;
                                self.tools.asset_target = AssetTarget::Auto;
                            }
                        }
                    }
                    Category::Backing | Category::Recording => {
                        let reamp = kind == Category::Recording
                            && path.to_string_lossy().ends_with("-dry.wav");
                        let comparing = t.library_return == Compare;
                        self.load_track(path, reamp)?;
                        if comparing {
                            self.tools.page = Compare;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
}
