//! A shared, virtualized list for presets, models, cabinets and audio files.
use super::*;
use crate::rig::{PackCommand, PreviewCommand as P};
use gpui::{Entity, KeyDownEvent, ScrollStrategy, UniformListScrollHandle};
use rifflumen::library::Category;

// Preserve the editor space available at the original 1000 px window minimum.
fn library_width(viewport: Pixels, preferred: Option<Pixels>) -> Pixels {
    let minimum = px(214.);
    let maximum = (viewport - px(786.)).clamp(minimum, px(480.));
    preferred
        .unwrap_or_else(|| (viewport * 0.21).min(px(336.)))
        .round()
        .clamp(minimum, maximum)
}

impl Panels {
    pub(super) fn library_width(&self, window: &Window) -> Pixels {
        library_width(window.viewport_size().width, self.preferred_library_width)
    }
}

struct ResizeLibrary;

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
    pub(crate) fn reveal(&mut self, i: usize) {
        self.scroll.scroll_to_item(i, ScrollStrategy::Center);
    }

    pub(crate) fn top(&mut self) {
        self.cursor = 0;
        self.scroll.scroll_to_item(0, ScrollStrategy::Top);
    }
}

impl Studio {
    pub(super) fn library_divider(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        row()
            .id("resize-library")
            .absolute()
            .right(px(-4.))
            .top_0()
            .h_full()
            .w(px(9.))
            .justify_center()
            .cursor_col_resize()
            .group("library-divider")
            .child(
                div()
                    .w(px(3.))
                    .h(px(36.))
                    .rounded_full()
                    .bg(rgb(WIRE))
                    .group_hover("library-divider", |s| s.bg(rgb(GOLD))),
            )
            .when(self.show_hints(), |v| {
                v.tooltip(ui::tooltip(self.rig.text(
                    "Drag to resize, double-click to reset",
                    "拖动调整宽度，双击恢复自动宽度",
                )))
            })
            .on_drag(ResizeLibrary, |_, _, _, cx| cx.new(|_| gpui::Empty))
            .on_drag_move(
                cx.listener(|s, e: &gpui::DragMoveEvent<ResizeLibrary>, w, cx| {
                    let width = library_width(w.viewport_size().width, Some(e.event.position.x));
                    if width != s.panels.library_width(w) {
                        s.panels.preferred_library_width = Some(width);
                        cx.notify();
                    }
                }),
            )
            .on_click(cx.listener(|s, e: &gpui::ClickEvent, _, cx| {
                if e.click_count() == 2 {
                    s.panels.preferred_library_width = None;
                    cx.notify();
                }
            }))
    }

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
                            self.library_action(self.search.cursor.min(self.rig.entries.len() - 1)),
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
                    .when(self.show_hints(), |v| {
                        let hint = if query.is_empty() {
                            r.text("Search library", "搜索资源库").to_owned()
                        } else {
                            query.clone()
                        };
                        v.tooltip(ui::shortcut_tooltip(hint, "⌘F"))
                    })
                    .child(
                        ui::name(
                            if query.is_empty() {
                                r.text("Search library", "搜索资源库").to_owned()
                            } else {
                                query.clone()
                            },
                            13.,
                            if query.is_empty() { DIM } else { GOLD },
                        )
                        .flex_1(),
                    )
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

    fn library_action(&self, index: usize) -> Action {
        if self.rig.page == Page::Packs {
            Action::Preview(P::Inspect(index))
        } else {
            Action::Open(index)
        }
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
                let detail = match r.browser.category {
                    Category::Backing => r.text("Backing track", "伴奏").to_owned(),
                    Category::Recording => r.text("Recording", "录音").to_owned(),
                    _ => p
                        .parent()
                        .and_then(|v| v.file_name())
                        .unwrap_or_default()
                        .to_string_lossy()
                        .into_owned(),
                };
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
        // Blind listening should not single out the active tone in the library.
        let selected = selected
            && !(r.page == Page::ToneMatch && r.listening().is_some_and(|l| l.open && l.blind));
        let preview = r.preview.entry.as_ref() == Some(entry);
        let detail = r
            .packs
            .tags(entry)
            .map_or(detail, |tags| self.tone_tags(tags));
        let starred = r.shelf.favorites().contains(entry);
        let weight = if selected {
            gpui::FontWeight::SEMIBOLD
        } else {
            gpui::FontWeight::MEDIUM
        };
        let hint = match entry {
            Entry::File(path) => path.to_string_lossy().into_owned(),
            _ => name.clone(),
        };
        let focused = self.search.editing()
            && self.search.cursor.min(r.entries.len().saturating_sub(1)) == index;
        // UniformList needs one height across factory and file entries in mixed tabs.
        let height = match (r.tab, short) {
            (Tab::Factory, true) => 30.,
            (Tab::Factory, false) => 41.,
            (_, true) => 37.,
            (_, false) => 45.,
        };
        div().h(px(height)).pb(px(1.)).child(
            row()
                .id(("library-row", index))
                .group("result")
                .size_full()
                .gap_1()
                .pl(px(1.))
                .pr_1()
                .cursor_pointer()
                .rounded(px(5.))
                .when(selected, |v| v.bg(rgb(SELECTED)))
                .when(preview, |v| v.bg(rgb(MINT_BG)))
                .when(focused, |v| v.bg(rgb(EDGE)))
                .hover(|v| v.bg(rgb(TILE)))
                .child(
                    div()
                        .w(px(3.))
                        .h(px(if short { 19. } else { 25. }))
                        .rounded_sm()
                        .when(selected, |v| v.bg(rgb(GOLD)))
                        .when(preview, |v| v.bg(rgb(MINT)))
                        .when(focused, |v| v.bg(rgb(BLUE))),
                )
                .map(|v| match entry {
                    _ if r.preview_allowed() => {
                        let icon = if preview && r.preview.preparing() {
                            Icon::More
                        } else if preview && r.preview.playing() {
                            Icon::Stop
                        } else {
                            Icon::Play
                        };
                        v.child(
                            button(
                                ("library-preview", index),
                                icon,
                                if preview { MINT } else { DIM },
                                Action::Preview(P::Play(index)),
                                cx,
                            )
                            .size(px(24.))
                            .bg(gpui::transparent_black())
                            .tooltip(ui::tooltip(
                                if preview && r.preview.playing() {
                                    r.text("Stop preview", "停止试听")
                                } else {
                                    r.text("Preview without loading", "试听，保留当前编辑")
                                },
                            )),
                        )
                    }
                    Entry::Factory(n) => v.child(mono(
                        format!("{:02}", n + 1),
                        11.,
                        if selected { GOLD } else { SOFT },
                    )),
                    Entry::File(_) => v,
                })
                .child({
                    let tint = if preview {
                        MINT
                    } else if selected {
                        GOLD
                    } else {
                        FG
                    };
                    let title = match (entry, short) {
                        (Entry::Factory(_), true) => ui::name(name, BODY, tint),
                        (Entry::File(_), true) => ui::name_block(name, BODY, tint),
                        (_, false) => ui::name_with_detail(
                            name,
                            tint,
                            detail,
                            if selected { WARM_TEXT } else { DIM },
                        ),
                    };
                    title.font_weight(weight).flex_1()
                })
                .child(
                    button(
                        ("library-favorite", index),
                        Icon::Star { filled: starred },
                        if starred { GOLD } else { SOFT },
                        Action::Star(index),
                        cx,
                    )
                    .size(px(25.))
                    .when(!starred && !selected && !focused && !preview, |v| {
                        v.opacity(0.).group_hover("result", |s| s.opacity(1.))
                    })
                    .bg(gpui::transparent_black()),
                )
                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(hint)))
                .on_click(cx.listener(move |s, _, _, cx| s.apply(s.library_action(index), cx))),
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
        } else if r.packs.active && r.packs.list.is_empty() {
            r.text("Import a ZIP to get started.", "导入 ZIP 后即可浏览音色。")
        } else if !r.browser.query.is_empty() || r.packs.active {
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
                            .child(
                                if r.loading()
                                    && !r.page.shows_preset_heading()
                                    && r.page != Page::ToneMatch
                                {
                                    mono(r.text("Loading…", "加载中…"), 12., GOLD)
                                } else {
                                    mono(format!("{:02}", r.entries.len()), 12., SOFT)
                                },
                            )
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
                        row()
                            .gap_1()
                            .flex_shrink_0()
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
                                .flex_1()
                                .min_w_0()
                                .h(px(31.))
                                .bg(rgb(TILE))
                                .border_0(),
                            )
                            .when(presets, |v| {
                                v.child(
                                    button(
                                        "show-packs",
                                        Icon::Folder.before(r.text("Packs", "音色包")),
                                        if r.packs.active { GOLD } else { BLUE },
                                        if r.page == Page::Packs {
                                            Action::Browse(Tab::Local)
                                        } else {
                                            Action::Packs(PackCommand::Show)
                                        },
                                        cx,
                                    )
                                    .px_2()
                                    .h(px(31.))
                                    .when(r.packs.active, |v| v.bg(rgb(WARM)))
                                    .tooltip(ui::tooltip(
                                        r.text("Manage preset packs", "管理音色包"),
                                    )),
                                )
                            }),
                    )
                    .child(self.filter_bar(cx))
                    .when(self.search.editing(), |v| {
                        v.child(
                            row()
                                .gap_1()
                                .justify_between()
                                .child(ui::keycap("↑↓"))
                                .child(label(r.text("Select", "选择"), 11., DIM))
                                .child(ui::keycap("↵"))
                                .child(label(r.text("Open", "打开"), 11., DIM))
                                .child(ui::keycap("Esc")),
                        )
                    })
                    .child(tabs)
                    .when_some(
                        r.browser
                            .kind()
                            .filter(|_| !matches!(r.page, Page::Asset(..))),
                        |v, kind| {
                            v.child(button(
                                "asset-picker",
                                r.text("Choose or import…", "选择或导入…"),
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
            .when(r.page != Page::Packs && r.preview.entry.is_some(), |v| {
                v.child(self.preview_dock(cx))
            })
            .child(self.library_actions(cx))
    }

    fn library_actions(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let looping = r.session.transport().drums() > 0
            || r.session.loop_status().mode != rifflumen::practice::looper::Mode::Empty;
        let title = r.text("Looper", "循环录音");
        let active = r.page == Page::Looper;
        let looper = button(
            "looper",
            Icon::Repeat.shortcut(title, "U"),
            if active {
                GOLD
            } else if looping {
                MINT
            } else {
                FG
            },
            Action::Loop(LoopCommand::Panel),
            cx,
        )
        .flex_1()
        .when(active, |s| s.bg(rgb(WARM)));
        row()
            .border_t_1()
            .border_color(rgb(LINE))
            .flex_shrink_0()
            .px_3()
            .py_2()
            .gap_2()
            .child(looper)
            .child(self.more_button(More::Sidebar, cx))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn automatic_width_keeps_the_regular_editor_at_the_default_window_size() {
        assert_eq!(library_width(px(1000.), None), px(214.));
        assert_eq!(library_width(px(1240.), None), px(260.));
        assert_eq!(library_width(px(1440.), None), px(302.));
        assert_eq!(library_width(px(2560.), None), px(336.));
    }

    #[test]
    fn drag_limits_protect_both_panes_and_preserve_the_requested_width() {
        let preferred = Some(px(420.));
        assert_eq!(library_width(px(1440.), Some(px(0.))), px(214.));
        assert_eq!(library_width(px(1440.), Some(px(2000.))), px(480.));
        assert_eq!(library_width(px(1120.), preferred), px(334.));
        assert_eq!(library_width(px(1000.), preferred), px(214.));
        assert_eq!(library_width(px(1440.), preferred), px(420.));
    }
}
