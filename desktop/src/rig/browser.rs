//! One directory scan at a time. Searches and shelf changes filter the cached
//! index. A late scan for a different category can never replace the current list.
use super::*;
use rifflumen::library::Catalog;
use std::thread::{self, JoinHandle};

type Index = (Catalog, Vec<packs::Pack>);

pub struct Browser {
    pub category: Category,
    pub query: String,
    catalog: Catalog,
    scan: Option<JoinHandle<Result<Index>>>,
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
        b.catalog.filter_tagged(&b.query, collection, |e| match e {
            Entry::File(p) => self
                .shelf
                .model_tags
                .get(p)
                .map(|t| t.to_lowercase())
                .unwrap_or_default(),
            _ => String::new(),
        });
        self.entries = (0..b.catalog.len())
            .filter_map(|i| b.catalog.get(i))
            .filter(|e| self.tab != Tab::Local || matches!(e, Entry::File(_)))
            .filter(|e| self.packs.matches(e))
            .cloned()
            .collect();
        if b.category == Category::Recording && self.tab == Tab::Local {
            self.entries.reverse();
        }
    }

    pub(super) fn browse(&mut self, tab: Tab) -> Result<()> {
        self.packs.active = false;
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
        if matches!(self.page, Page::Asset(..) | Page::Routing | Page::Packs) {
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
                .spawn(move || {
                    let catalog = Catalog::open(&home, category)?;
                    let packs = if category == Category::Preset {
                        packs::Packs::scan(&home)?
                    } else {
                        Vec::new()
                    };
                    Ok((catalog, packs))
                })?,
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
            let (catalog, list) = result.map_err(|_| "Library scan stopped")??;
            self.browser.catalog = catalog;
            self.packs.list = list;
            if self
                .packs
                .selected
                .as_ref()
                .is_some_and(|name| !self.packs.list.iter().any(|p| &p.name == name))
            {
                self.packs.selected = None;
            }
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
        if self.page == Page::Live {
            self.follow_song();
        }
        if !matches!(
            self.page,
            Page::Practice
                | Page::Instruments
                | Page::Looper
                | Page::Midi
                | Page::Compare
                | Page::Scenes
                | Page::Live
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
                    self.select_asset(path);
                }
                Category::Backing | Category::Recording => {
                    // Only an explicit comparison needs to process the take again.
                    let dry = self.page == Page::Compare
                        && self.browser.category == Category::Recording
                        && path.to_string_lossy().to_lowercase().ends_with("-dry.wav");
                    self.load_audio(&path, dry)?;
                }
            },
        }
        Ok(())
    }
}

impl Rig {
    pub fn model_info(&self) -> Option<&library::model::ModelInfo> {
        self.browser.catalog.model(self.asset.as_ref()?)
    }
    pub fn tags(&self) -> &str {
        self.asset
            .as_ref()
            .and_then(|p| self.shelf.model_tags.get(p))
            .map_or("", String::as_str)
    }
    pub fn tag_model(&mut self, tags: &str) -> Result<()> {
        if self.browser.kind() != Some(Kind::Nam)
            || self.loading()
            || !matches!(self.page, Page::Asset(..))
        {
            return Ok(());
        }
        let path = self.asset.clone().ok_or("No model")?;
        let tags = tags.trim();
        if tags.chars().count() > 96 || tags.chars().any(char::is_control) {
            return Err(self
                .text("Use up to 96 characters.", "标签不能超过 96 个字符。")
                .into());
        }
        if tags.is_empty() {
            self.shelf.model_tags.remove(&path);
        } else if self.shelf.model_tags.len() >= 1024 && !self.shelf.model_tags.contains_key(&path)
        {
            return Err("Model tag list is full".into());
        } else {
            self.shelf.model_tags.insert(path, tags.into());
        }
        self.refilter();
        self.checkpoint(true)
    }
    pub(super) fn step_model(&mut self, forward: bool) -> Result<()> {
        if self.browser.kind() != Some(Kind::Nam) || !matches!(self.page, Page::Asset(..)) {
            return Ok(());
        }
        let n = self.entries.len();
        if n == 0 {
            return Ok(());
        }
        let current = self
            .entries
            .iter()
            .position(|e| matches!(e, Entry::File(p) if Some(p)==self.asset.as_ref()));
        let start = current.unwrap_or(if forward { n - 1 } else { 0 });
        for step in 1..=n {
            let i = if forward {
                (start + step) % n
            } else {
                (start + n - step) % n
            };
            let Entry::File(path) = &self.entries[i] else {
                continue;
            };
            if self.audition.is_some() {
                if Some(i) == current
                    || self.browser.catalog.model(path).is_some_and(|m| {
                        m.sample_rate
                            .is_some_and(|rate| rate != self.session.format().rate as f64)
                    })
                {
                    continue;
                }
                return self.apply_asset(true, Some(path.clone()));
            }
            self.asset = Some(path.clone());
            return Ok(());
        }
        Err(self
            .text("No other compatible model.", "暂无其他兼容的模型。")
            .into())
    }
}
