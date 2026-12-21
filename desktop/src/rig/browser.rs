//! One directory scan at a time. Searches and shelf changes filter the cached
//! index. A late scan for a different category can never replace the current list.
use super::*;
use rifflumen::library::Catalog;
use std::thread::{self, JoinHandle};

pub struct Browser {
    pub category: Category,
    pub query: String,
    catalog: Catalog,
    scan: Option<JoinHandle<Result<Catalog>>>,
    rescan: bool,
}

impl Default for Browser {
    fn default() -> Self {
        Self {
            category: Category::Preset,
            query: String::new(),
            catalog: Catalog::default(),
            scan: None,
            rescan: false,
        }
    }
}

impl Browser {
    pub fn scanning(&self) -> bool {
        self.scan.is_some()
    }

    pub fn kind(&self) -> Option<Kind> {
        match self.category {
            Category::Model => Some(Kind::Nam),
            Category::Cabinet => Some(Kind::Ir),
            _ => None,
        }
    }
}

impl Rig {
    pub fn filter(&mut self, query: String) {
        self.browser.query = query;
        self.refilter();
    }

    pub(crate) fn refilter(&mut self) {
        let b = &mut self.browser;
        if self.tab == Tab::Factory {
            let q = b.query.to_lowercase();
            self.entries = FACTORY
                .iter()
                .enumerate()
                .filter(|(_, name)| {
                    let name = name.to_lowercase();
                    q.split_whitespace().all(|s| name.contains(s))
                })
                .map(|(i, _)| Entry::Factory(i))
                .collect();
            return;
        }
        let collection = match self.tab {
            Tab::Favorites => Some(self.shelf.favorites()),
            Tab::Recent => Some(self.shelf.recent()),
            _ => None,
        };
        b.catalog.filter_collection(&b.query, collection);
        self.entries = (0..b.catalog.len())
            .filter_map(|i| b.catalog.get(i))
            .filter(|e| self.tab != Tab::Local || matches!(e, Entry::File(_)))
            .cloned()
            .collect();
        if b.category == Category::Recording && self.tab == Tab::Local {
            self.entries.reverse();
        }
    }

    pub(super) fn browse(&mut self, tab: Tab) -> Result<()> {
        self.tab = tab;
        self.refilter();
        if tab != Tab::Factory {
            self.rescan()?;
        }
        Ok(())
    }

    pub(super) fn change_category(&mut self, category: Category, tab: Tab) -> Result<()> {
        if self.browser.category != category {
            self.browser.category = category;
            self.browser.catalog = Catalog::default();
            self.browser.query.clear();
            self.asset = None;
            if self.browser.scanning() {
                self.browser.rescan = true;
            }
        }
        self.browse(tab)
    }

    pub(super) fn show_saved(&mut self) -> Result<()> {
        if matches!(self.page, Page::Asset(..) | Page::Routing) {
            self.set_page(Page::Parameters);
        }
        self.browser.query.clear();
        self.change_category(Category::Preset, Tab::Local)
    }

    pub(super) fn rescan(&mut self) -> Result<()> {
        let b = &mut self.browser;
        if b.scanning() {
            b.rescan = true;
            return Ok(());
        }
        let home = self.home.clone();
        let category = b.category;
        b.scan = Some(
            thread::Builder::new()
                .name("library-index".into())
                .spawn(move || Catalog::open(&home, category))?,
        );
        Ok(())
    }

    pub(super) fn poll_index(&mut self) -> Result<bool> {
        if !self
            .browser
            .scan
            .as_ref()
            .is_some_and(JoinHandle::is_finished)
        {
            return Ok(false);
        }
        let result = self.browser.scan.take().unwrap().join();
        if std::mem::take(&mut self.browser.rescan) {
            self.rescan()?;
        } else {
            self.browser.catalog = result.map_err(|_| "Library scan stopped")??;
            self.refilter();
        }
        Ok(true)
    }

    pub(super) fn recall_entry(&mut self, entry: Option<Entry>) {
        if let Some(entry) = entry {
            self.shelf.visit(entry);
        }
        self.select_first();
        self.follow_scene();
        if !matches!(
            self.page,
            Page::Practice
                | Page::Looper
                | Page::Midi
                | Page::Compare
                | Page::Scenes
                | Page::Setlist
        ) {
            self.set_page(Page::Parameters);
        }
        self.refilter();
    }

    pub(super) fn open_entry(&mut self, i: usize) -> Result<()> {
        let Some(entry) = self.entries.get(i).cloned() else {
            return Ok(());
        };
        match entry {
            Entry::Factory(n) => {
                self.session.recall_from(factory(n), Some(entry.clone()))?;
                self.recall_entry(Some(entry));
            }
            Entry::File(path) => match self.browser.category {
                Category::Preset => self.load_preset(path)?,
                Category::Cabinet | Category::Model => {
                    if !matches!(self.page, Page::Asset(..)) {
                        self.pick_asset(self.browser.kind().unwrap(), None)?;
                    }
                    self.asset = Some(path);
                }
                Category::Backing | Category::Recording => {
                    let dry = self.browser.category == Category::Recording
                        && path.to_string_lossy().to_lowercase().ends_with("-dry.wav");
                    self.load_audio(&path, dry)?;
                }
            },
        }
        Ok(())
    }
}
