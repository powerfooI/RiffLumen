//! Catalog and asset browser presentation.
use super::{
    pages::{input_text, window},
    *,
};
use crate::tui::workbench::Tools;
use rifflumen::{
    editor::AssetTarget,
    library::{Category, Entry},
    preset::LANES,
};

impl Screen<'_> {
    pub(super) fn library(&mut self, t: &Tools, s: &Settings, area: Rect) {
        let folder = Category::ALL[t.category].folder();
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let dir = s.home.join(folder);
        let tabs = if w < 58 {
            ["PRE", "NAM", "IR", "JAM", "REC"]
        } else {
            ["PRESETS", "NAM", "IR", "TRACKS", "TAKES"]
        };
        for (i, label) in tabs.iter().enumerate() {
            let slot = Rect::new(x + w / 5 * i as u16, y, w / 5 - 1, 1);
            self.hits.push((slot, Hit::Category(i)));
            let selected = i == t.category;
            self.paint(slot, if selected { KEY } else { BAR });
            self.center(slot, label, bold(if selected { JADE } else { DIM }));
        }
        let destination = match t.asset_target {
            AssetTarget::Auto => LANES[t.lane].to_owned(),
            AssetTarget::Insert(i) => self.lang.insert_at(LANES[t.lane], i + 1),
            AssetTarget::Replace(i) => self.lang.replace_at(LANES[t.lane], i + 1),
        };
        if let Some(q) = &t.query {
            self.text(
                x,
                y + 1,
                w,
                &input_text(
                    &format!(
                        "{destination}  ·  {}     / {q}",
                        self.lang.results(t.catalog.len())
                    ),
                    w,
                ),
                JADE,
            );
        } else if t.category == 0 {
            self.text(
                x,
                y + 1,
                w,
                &format!(
                    "{}    ·    / {}",
                    self.lang.results(t.catalog.len()),
                    self.lang.search_label()
                ),
                DIM,
            );
        } else {
            self.text(
                x,
                y + 1,
                w,
                &format!(
                    "{destination}  ·  {}   {}",
                    self.lang.results(t.catalog.len()),
                    dir.display()
                ),
                DIM,
            );
        }
        let collections = t.category <= 2;
        if collections {
            let labels = [
                self.lang.shelf_all(),
                self.lang.shelf_fav(),
                self.lang.shelf_recent(),
            ];
            for (i, label) in labels.iter().enumerate() {
                let item = Rect::new(x + i as u16 * (w / 3), y + 2, w / 3 - 1, 1);
                let selected = t.shelf.filter == i;
                self.paint(item, if selected { AMBER } else { TILE });
                self.center(item, label, bold(if selected { BG } else { DIM }));
                self.hits.push((item, Hit::Collection(i)));
            }
        }
        if t.catalog.is_empty() {
            self.text(
                x,
                y + 3,
                w,
                if t.query.is_some() {
                    self.lang.no_results()
                } else if collections && t.shelf.filter == 1 {
                    self.lang.no_favorites()
                } else if collections && t.shelf.filter == 2 {
                    self.lang.no_recent()
                } else {
                    self.lang.empty_dir()
                },
                INK,
            );
        }
        let offset = if collections && h >= 12 { 4 } else { 3 };
        let list = Rect::new(x, y + offset, w, h - offset);
        for (row, i) in window(t.index, t.catalog.len(), list.height as usize).enumerate() {
            let mut line = list;
            if collections {
                let star = Rect::new(x, list.y + row as u16, 3, 1);
                let marked = t
                    .catalog
                    .get(i)
                    .is_some_and(|entry| t.shelf.favorites.contains(entry));
                self.paint(star, if i == t.index { KEY } else { BAR });
                self.center(
                    star,
                    if marked { "★" } else { "☆" },
                    bold(if marked { AMBER } else { DIM }),
                );
                self.hits.push((star, Hit::Favorite(i)));
                line.x += 3;
                line.width -= 3;
            }
            match t.catalog.get(i) {
                Some(Entry::File(path)) => {
                    let display = path.strip_prefix(&dir).unwrap_or(path).to_string_lossy();
                    self.item(line, row, i, i == t.index, &display);
                }
                Some(&Entry::Factory(index)) => {
                    let name = FACTORY[index];
                    let descriptions = [
                        self.lang.clean(),
                        self.lang.crunch(),
                        self.lang.lead(),
                        self.lang.space_preset(),
                        self.lang.strike(),
                        self.lang.bass(),
                        self.lang.glass(),
                        self.lang.heavy(),
                        self.lang.swell(),
                        self.lang.dual(),
                    ];
                    let title = format!(
                        "{}    {:10}   {}",
                        (index + 1) % 10,
                        name,
                        descriptions[index]
                    );
                    self.item(line, row, i, i == t.index, &title);
                }
                None => break,
            }
        }
    }
}
