//! A shared, virtualized list for presets, models, cabinets and audio files.
use super::*;
use gpui::{Entity, KeyDownEvent, ScrollStrategy, UniformListScrollHandle};
use rifflumen::library::Category;

#[derive(Default)]
pub(crate) struct Search {
    input: Option<Entity<ui::TextInput>>,
    cursor: usize,
    scroll: UniformListScrollHandle,
}
impl Search {
    pub(crate) fn editing(&self) -> bool {
        self.input.is_some()
    }
    pub(crate) fn top(&mut self) {
        self.cursor = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}

impl Studio {
    fn end_search(&mut self, clear: bool, w: &mut Window, cx: &mut Context<Self>) {
        self.search.input = None;
        if clear {
            self.rig.filter(String::new());
            self.search.top();
        }
        self.focus.focus(w);
        cx.notify();
    }
    pub(crate) fn start_search(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.rig.needs_recovery() {
            return;
        }
        let input = cx.new(|cx| ui::TextInput::new(self.rig.browser.query.clone(), w, cx));
        cx.observe(&input, |s, field, cx| {
            if s.search.input.as_ref() != Some(&field) {
                return;
            }
            let value = field.read(cx).value();
            if s.rig.browser.query != value {
                s.rig.filter(value.to_owned());
                s.search.top();
                cx.notify();
            }
        })
        .detach();
        self.search.top();
        self.search.input = Some(input);
        cx.notify();
    }
    pub(crate) fn search_keys(
        &mut self,
        e: &KeyDownEvent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let Some(input) = &self.search.input else {
            return false;
        };
        if !input.read(cx).composing() && !e.is_held {
            match e.keystroke.key.as_str() {
                "up" | "down" if !self.rig.entries.is_empty() => {
                    let last = self.rig.entries.len() - 1;
                    self.search.cursor = if e.keystroke.key == "up" {
                        self.search.cursor.saturating_sub(1)
                    } else {
                        self.search.cursor + 1
                    }
                    .min(last);
                    self.search
                        .scroll
                        .scroll_to_item(self.search.cursor, ScrollStrategy::Center);
                    cx.notify();
                }
                "escape" => self.end_search(true, w, cx),
                "enter" => {
                    self.end_search(false, w, cx);
                    if !self.rig.entries.is_empty() {
                        self.apply(
                            Action::Open(self.search.cursor.min(self.rig.entries.len() - 1)),
                            cx,
                        );
                    }
                }
                _ => {}
            }
        }
        true
    }

    fn filter_bar(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let query = &r.browser.query;
        let mut bar = row().h(px(40.)).gap_1();
        if let Some(input) = self.search.input.clone() {
            bar = bar.child(
                col()
                    .id("editing-search")
                    .flex_1()
                    .min_w_0()
                    .child(input)
                    .on_mouse_down_out(cx.listener(|s, _, w, cx| s.end_search(false, w, cx))),
            );
        } else {
            bar = bar.child(
                row()
                    .id("search")
                    .flex_1()
                    .min_w_0()
                    .px_2()
                    .gap_1()
                    .h(px(31.))
                    .bg(rgb(WELL))
                    .gap_2()
                    .child(Icon::Search.draw(SOFT))
                    .rounded_md()
                    .cursor_text()
                    .hover(|s| s.bg(rgb(TILE)))
                    .child(
                        label(
                            if query.is_empty() {
                                r.text("Search library", "搜索资源库").to_owned()
                            } else {
                                query.clone()
                            },
                            13.,
                            if query.is_empty() { DIM } else { GOLD },
                        )
                        .truncate()
                        .min_w_0()
                        .flex_1(),
                    )
                    .when(query.is_empty(), |v| v.child(ui::keycap("⌘F")))
                    .on_click(cx.listener(|s, _, w, cx| s.start_search(w, cx))),
            );
        }
        bar.when(!query.is_empty(), |v| {
            v.child(ui::button(
                "clear-search",
                Icon::Close,
                DIM,
                true,
                cx.listener(|s, _, w, cx| s.end_search(true, w, cx)),
            ))
        })
    }

    fn library_row(&self, index: usize, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let lang = r.language;
        let Some(entry) = r.entries.get(index) else {
            return div();
        };
        let (name, detail, selected) = match entry {
            Entry::Factory(i) => {
                let subs = [
                    lang.clean(),
                    lang.crunch(),
                    lang.lead(),
                    lang.space_preset(),
                    lang.strike(),
                    lang.bass(),
                    lang.glass(),
                    lang.heavy(),
                    lang.swell(),
                    lang.dual(),
                ];
                (
                    FACTORY[*i].to_owned(),
                    subs[*i].to_owned(),
                    r.session.source() == Some(entry),
                )
            }
            Entry::File(p) => {
                let selected = match r.browser.category {
                    Category::Preset => r.session.source() == Some(entry),
                    Category::Model | Category::Cabinet => r.asset.as_ref() == Some(p),
                    _ => r.session.transport().path() == Some(p),
                };
                let detail = p
                    .parent()
                    .and_then(|v| v.file_name())
                    .unwrap_or_default()
                    .to_string_lossy()
                    .into_owned();
                (
                    p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                    detail,
                    selected,
                )
            }
        };
        let starred = r.shelf.favorites().contains(entry);
        let number = if let Entry::Factory(n) = entry {
            *n + 1
        } else {
            index + 1
        };
        let hint = match entry {
            Entry::File(path) => path.to_string_lossy().into_owned(),
            _ => name.clone(),
        };
        let focused = self.search.editing()
            && self.search.cursor.min(r.entries.len().saturating_sub(1)) == index;
        div().h(px(if short { 30. } else { 41. })).pb(px(1.)).child(
            row()
                .id(("library-row", index))
                .group("result")
                .size_full()
                .gap_2()
                .pl(px(1.))
                .pr_1()
                .cursor_pointer()
                .rounded(px(5.))
                .when(selected, |v| v.bg(rgb(SELECTED)))
                .when(focused, |v| v.bg(rgb(EDGE)))
                .hover(|v| v.bg(rgb(TILE)))
                .child(
                    div()
                        .w(px(3.))
                        .h(px(if short { 19. } else { 25. }))
                        .rounded_sm()
                        .when(selected, |v| v.bg(rgb(GOLD)))
                        .when(focused, |v| v.bg(rgb(BLUE))),
                )
                .child(mono(
                    format!("{number:02}"),
                    11.,
                    if selected { GOLD } else { SOFT },
                ))
                .child(
                    col()
                        .flex_1()
                        .min_w_0()
                        .child(
                            label(name, 13., if selected { GOLD } else { FG })
                                .font_weight(if selected {
                                    gpui::FontWeight::SEMIBOLD
                                } else {
                                    gpui::FontWeight::MEDIUM
                                })
                                .truncate(),
                        )
                        .when(!short, |v| {
                            v.child(
                                label(detail, 11., if selected { WARM_TEXT } else { DIM })
                                    .truncate(),
                            )
                        }),
                )
                .child(
                    button(
                        ("library-favorite", index),
                        Icon::Star { filled: starred },
                        if starred { GOLD } else { SOFT },
                        Action::Star(index),
                        cx,
                    )
                    .size(px(25.))
                    .when(!starred && !selected && !focused, |v| {
                        v.opacity(0.).group_hover("result", |s| s.opacity(1.))
                    })
                    .bg(gpui::transparent_black()),
                )
                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(hint)))
                .on_click(cx.listener(move |s, _, _, cx| s.apply(Action::Open(index), cx))),
        )
    }

    pub(super) fn sidebar(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let cat = r.browser.category;
        let presets = cat == Category::Preset;
        let categories = [
            r.text("Presets", "预设音色"),
            r.text("NAM models", "NAM 模型"),
            r.text("Cabinet IRs", "箱体 IR"),
            r.text("Backing tracks", "伴奏"),
            r.text("Recordings", "录音"),
        ];
        let mut tabs = row()
            .gap_1()
            .h(px(28.))
            .flex_shrink_0()
            .border_b_1()
            .border_color(rgb(LINE));
        for (i, tab) in [Tab::Factory, Tab::Local, Tab::Favorites, Tab::Recent]
            .into_iter()
            .enumerate()
        {
            if !presets && tab == Tab::Factory {
                continue;
            }
            let active = r.tab == tab;
            tabs = tabs.child(
                row()
                    .id(("tab", i))
                    .flex_grow()
                    .justify_center()
                    .h_full()
                    .cursor_pointer()
                    .border_b_2()
                    .border_color(gpui::transparent_black())
                    .when(active, |v| v.border_color(rgb(GOLD)))
                    .hover(|s| s.bg(rgb(TILE)))
                    .map(|v| {
                        let tint = if active { GOLD } else { DIM };
                        match tab {
                            Tab::Factory => v.child(strong(r.text("Factory", "出厂"), 12., tint)),
                            Tab::Local => v.child(strong(r.text("Local", "本地"), 12., tint)),
                            Tab::Favorites => v.child(Icon::Star { filled: true }.draw(tint)),
                            Tab::Recent => v.child(Icon::Clock.draw(tint)),
                        }
                    })
                    .tooltip(ui::tooltip(match tab {
                        Tab::Factory => r.text("Factory presets", "出厂预设"),
                        Tab::Local => r.text("Local files", "本地文件"),
                        Tab::Favorites => r.text("Favorites", "收藏"),
                        Tab::Recent => r.text("Recently used", "最近使用"),
                    }))
                    .on_click(cx.listener(move |s, _, _, cx| s.apply(Action::Browse(tab), cx))),
            );
        }
        let scan = r.browser.scanning();
        let hint = if scan {
            r.text("Scanning…", "正在扫描…")
        } else if !r.browser.query.is_empty() {
            r.text("No matches", "没有匹配的项目")
        } else if r.tab == Tab::Favorites {
            r.text("Click ☆ to add a favorite.", "点击 ☆ 添加收藏。")
        } else if r.tab == Tab::Recent {
            r.text("No recent items", "暂无最近使用记录")
        } else if r.browser.kind().is_some() {
            r.text("Use Import to add a file.", "点击导入，添加文件。")
        } else if presets {
            r.text(
                "Save a copy to start your library.",
                "保存副本后，音色会出现在这里。",
            )
        } else {
            r.text("Open Practice to add audio.", "打开练习室添加音频。")
        };
        col()
            .size_full()
            .border_r_1()
            .border_color(rgb(LINE))
            .bg(rgb(RAIL))
            .child(
                row()
                    .justify_between()
                    .px_4()
                    .h(px(42.))
                    .flex_shrink_0()
                    .child(row().gap_2().child(Icon::Library.draw(DIM)).child(strong(
                        r.text("Library", "资源库"),
                        14.,
                        FG,
                    )))
                    .child(
                        row()
                            .gap_2()
                            .child(mono(format!("{:02}", r.entries.len()), 12., SOFT))
                            .child(
                                button(
                                    "reload",
                                    if scan { Icon::More } else { Icon::Refresh },
                                    DIM,
                                    Action::Refresh,
                                    cx,
                                )
                                .size(px(26.))
                                .bg(gpui::transparent_black())
                                .tooltip(ui::tooltip(r.text("Rescan library", "重新扫描资源库"))),
                            ),
                    ),
            )
            .child(
                col()
                    .flex_1()
                    .min_h_0()
                    .px_3()
                    .gap_1()
                    .child(
                        ui::dropdown(
                            "category",
                            &categories,
                            Category::ALL.iter().position(|c| *c == cat).unwrap(),
                            self.overlays.choice == Some(overlays::Choice::Library),
                            cx.listener(|s, event, _, cx| {
                                match *event {
                                    ui::MenuEvent::Open => {
                                        s.overlays.choice = Some(overlays::Choice::Library)
                                    }
                                    ui::MenuEvent::Close => s.overlays.choice = None,
                                    ui::MenuEvent::Select(i) => {
                                        s.apply(Action::Category(Category::ALL[i]), cx)
                                    }
                                }
                                cx.notify();
                            }),
                        )
                        .w_full()
                        .h(px(31.))
                        .bg(rgb(TILE))
                        .border_0()
                        .flex_shrink_0(),
                    )
                    .child(self.filter_bar(cx))
                    .child(tabs)
                    .when_some(
                        r.browser
                            .kind()
                            .filter(|_| !matches!(r.page, Page::Asset(..))),
                        |v, kind| {
                            v.child(button(
                                "asset-picker",
                                r.text("Choose / Import…", "选择或导入…"),
                                BLUE,
                                Action::PickAsset(kind, None),
                                cx,
                            ))
                        },
                    )
                    .child(
                        col()
                            .mt_1()
                            .flex_1()
                            .min_h_0()
                            .when(r.entries.is_empty(), |v| {
                                v.child(
                                    div()
                                        .p_2()
                                        .text_color(rgb(DIM))
                                        .text_size(px(13.))
                                        .child(hint),
                                )
                            })
                            .when(!r.entries.is_empty(), |v| {
                                v.child(
                                    gpui::uniform_list(
                                        "library",
                                        r.entries.len(),
                                        cx.processor(
                                            move |s, range: std::ops::Range<usize>, _, cx| {
                                                range.map(|i| s.library_row(i, short, cx)).collect()
                                            },
                                        ),
                                    )
                                    .track_scroll(self.search.scroll.clone())
                                    .size_full(),
                                )
                            }),
                    ),
            )
            .child(
                row()
                    .px_3()
                    .border_t_1()
                    .border_color(rgb(LINE))
                    .py_1()
                    .gap_2()
                    .flex_shrink_0()
                    .child(
                        button(
                            "looper",
                            Icon::Repeat.before(r.text("Looper", "循环录音")),
                            if r.page == Page::Looper {
                                GOLD
                            } else if r.session.transport().drums() > 0
                                || r.session.loop_status().mode
                                    != rifflumen::practice::looper::Mode::Empty
                            {
                                MINT
                            } else {
                                FG
                            },
                            Action::Loop(LoopCommand::Panel),
                            cx,
                        )
                        .flex_1()
                        .px_1()
                        .bg(gpui::transparent_black())
                        .tooltip(ui::tooltip(r.text("Looper   U", "循环录音   U")))
                        .when(r.page == Page::Looper, |s| s.bg(rgb(WARM))),
                    )
                    .child(
                        button(
                            "midi",
                            Icon::Midi.before("MIDI"),
                            if r.page == Page::Midi {
                                GOLD
                            } else if r.midi.connected().is_some() {
                                MINT
                            } else {
                                FG
                            },
                            Action::Midi(MidiCommand::Panel),
                            cx,
                        )
                        .w(px(72.))
                        .bg(gpui::transparent_black())
                        .tooltip(ui::tooltip(r.text("MIDI input   F5", "MIDI 输入   F5")))
                        .when(r.page == Page::Midi, |s| s.bg(rgb(WARM))),
                    ),
            )
            .child(
                row()
                    .justify_between()
                    .px_3()
                    .pb_1()
                    .flex_shrink_0()
                    .child(
                        button(
                            "help",
                            Icon::Help.before(r.text("Keys", "快捷键")),
                            DIM,
                            Action::Help,
                            cx,
                        )
                        .px_2()
                        .bg(gpui::transparent_black()),
                    )
                    .child(
                        button(
                            "lang",
                            Icon::Language.before(r.text("中文", "English")),
                            DIM,
                            Action::Language,
                            cx,
                        )
                        .px_2()
                        .bg(gpui::transparent_black()),
                    ),
            )
    }
}
