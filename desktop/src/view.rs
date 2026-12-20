//! GPUI layout and navigation. Audio work is delegated to the shared Session.
mod chain;
pub(crate) mod diagnostics;
mod monitor;
pub(crate) mod overlays;
mod parameters;
pub(crate) mod practice;
use super::{
    art,
    rig::{Action, Page, Tab},
    Meters, Studio, Tuner,
};
use gpui::{div, prelude::*, px, rgb, Context, Div, Stateful, Window};
use rifflumen::{
    editor::Slot,
    i18n::Language,
    library::Entry,
    preset::{Kind, FACTORY, LANES},
};

use rifflumen_ui::{self as ui, col, label, mono, row, strong, theme::*};

fn button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    color: u32,
    action: Action,
    cx: &mut Context<Studio>,
) -> Stateful<Div> {
    action_button(id, text, color, action, true, cx)
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    text: impl Into<gpui::SharedString>,
    color: u32,
    action: Action,
    enabled: bool,
    cx: &mut Context<Studio>,
) -> Stateful<Div> {
    ui::button(
        id,
        text,
        color,
        enabled,
        cx.listener(move |s, _, _, cx| s.apply(action, cx)),
    )
}

impl Studio {
    fn sidebar(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let lang = r.language;
        let mut tabs = row().p_1().rounded_lg().bg(rgb(BG)).gap_1();
        for (i, (tab, title)) in [
            (Tab::Factory, r.text("Factory", "出厂")),
            (Tab::Local, r.text("Saved", "本地")),
            (Tab::Favorites, r.text("Stars", "收藏")),
        ]
        .into_iter()
        .enumerate()
        {
            let active = r.tab == tab;
            tabs = tabs.child(
                button(
                    ("tab", i),
                    title,
                    if active { FG } else { DIM },
                    Action::Browse(tab),
                    cx,
                )
                .px_0()
                .flex_1()
                .h(px(28.))
                .bg(rgb(if active { EDGE } else { BG })),
            );
        }
        let mut list = col()
            .id("presets")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .gap_1();
        let current = r.entry();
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
        for (i, entry) in r.entries.iter().enumerate() {
            let selected = current.as_ref() == Some(entry);
            let (name, number, detail) = match entry {
                Entry::Factory(n) => (
                    FACTORY.get(*n).unwrap_or(&"—").to_string(),
                    format!("{:02}", n + 1),
                    *subs.get(*n).unwrap_or(&""),
                ),
                Entry::File(p) => (
                    p.file_stem()
                        .unwrap_or_default()
                        .to_string_lossy()
                        .to_string(),
                    format!("{:02}", i + 1),
                    lang.local_library(),
                ),
            };
            list = list.child(
                row()
                    .id(("preset", i))
                    .h(px(if short { 32. } else { 44. }))
                    .flex_shrink_0()
                    .gap_3()
                    .px_3()
                    .cursor_pointer()
                    .rounded_md()
                    .when(selected, |s| s.bg(rgb(WARM)))
                    .hover(|s| s.bg(rgb(EDGE)))
                    .child(mono(number, 12., if selected { GOLD } else { SOFT }))
                    .child(
                        col()
                            .min_w_0()
                            .flex_1()
                            .child(strong(name, 13., if selected { GOLD } else { FG }).truncate())
                            .when(!short, |c| {
                                c.child(
                                    label(detail, 11., if selected { WARM_TEXT } else { DIM })
                                        .truncate(),
                                )
                            }),
                    )
                    .when(r.shelf.favorites().contains(entry), |s| {
                        s.child(label("★", 13., GOLD))
                    })
                    .on_click(cx.listener(move |s, _, _, cx| s.apply(Action::Open(i), cx))),
            );
        }
        if r.entries.is_empty() {
            let hint = if r.tab == Tab::Favorites {
                r.text(
                    "Star a preset to pin it here.",
                    "点击音色旁的星标加入收藏。",
                )
            } else {
                r.text(
                    "Save a copy to start your library.",
                    "保存副本后，音色会出现在这里。",
                )
            };
            list = list.child(
                div()
                    .px_3()
                    .py_4()
                    .text_size(px(13.))
                    .text_color(rgb(DIM))
                    .child(hint),
            );
        }
        col()
            .w(px(214.))
            .flex_shrink_0()
            .h_full()
            .border_r_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .child(
                row()
                    .justify_between()
                    .px_5()
                    .h(px(52.))
                    .flex_shrink_0()
                    .child(strong(lang.library(), 15., FG))
                    .child(mono(format!("{:02}", r.entries.len()), 12., SOFT)),
            )
            .child(
                col()
                    .px_3()
                    .gap_3()
                    .flex_1()
                    .min_h_0()
                    .child(tabs)
                    .child(list),
            )
            .child(
                row()
                    .justify_between()
                    .p_4()
                    .flex_shrink_0()
                    .border_t_1()
                    .border_color(rgb(EDGE))
                    .child(mono(concat!("v", env!("CARGO_PKG_VERSION")), 11., SOFT))
                    .child(button(
                        "lang",
                        r.text("中文", "English"),
                        DIM,
                        Action::Language,
                        cx,
                    )),
            )
    }

    fn heading(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let (undo, redo) = r.session.history();
        let current = r.entry();
        let starred = current
            .as_ref()
            .is_some_and(|e| r.shelf.favorites().contains(e));
        row()
            .h(px(65.))
            .flex_shrink_0()
            .px_6()
            .gap_3()
            .child(strong(board.name.clone(), 24., FG).truncate().min_w_0())
            .when(current.is_some(), |v| {
                v.child(
                    button(
                        "star",
                        if starred { "★" } else { "☆" },
                        if starred { GOLD } else { DIM },
                        Action::Favorite,
                        cx,
                    )
                    .bg(rgb(BG))
                    .px_2(),
                )
            })
            .when(r.session.dirty(), |v| {
                v.child(label(r.text("• Edited", "• 已调整"), 12., GOLD))
            })
            .child(div().flex_1())
            .child(action_button(
                "undo",
                r.text("↶  Undo", "↶  撤销"),
                FG,
                Action::Undo,
                undo > 0,
                cx,
            ))
            .child(action_button(
                "redo",
                r.text("↷  Redo", "↷  重做"),
                FG,
                Action::Redo,
                redo > 0,
                cx,
            ))
            .child(self.save_controls(cx))
    }

    fn dialog(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut content = ui::dialog_panel();
        if r.needs_recovery() {
            content = content
                .child(strong(r.language.recovery_title(), 18., FG))
                .child(label(r.language.recovery_note(), 14., DIM))
                .child(
                    row()
                        .gap_2()
                        .child(button(
                            "restore",
                            r.text("Restore", "恢复编辑"),
                            MINT,
                            Action::Recover(true),
                            cx,
                        ))
                        .child(button(
                            "discard",
                            r.text("Discard copy", "丢弃恢复副本"),
                            RED,
                            Action::Recover(false),
                            cx,
                        ))
                        .child(label(r.text("⌘W to defer", "⌘W 暂不处理"), 12., DIM)),
                );
            if !r.message.is_empty() {
                content = content.child(div().text_color(rgb(GOLD)).child(r.message.clone()));
            }
        } else if let Some(input) = self.routing {
            let (devices, selection) = if input {
                (r.session.inputs(), r.session.input())
            } else {
                (r.session.outputs(), r.session.output())
            };
            content = content.child(
                row()
                    .justify_between()
                    .child(strong(
                        if input {
                            r.text("Audio input", "音频输入")
                        } else {
                            r.text("Audio output", "音频输出")
                        },
                        18.,
                        FG,
                    ))
                    .child(
                        row()
                            .id("close")
                            .cursor_pointer()
                            .p_2()
                            .child(label("✕  Esc", 13., DIM))
                            .on_click(cx.listener(|s, _, _, cx| {
                                s.routing = None;
                                cx.notify()
                            })),
                    ),
            );
            let mut list = col().id("routes").overflow_y_scroll().min_h_0().gap_1();
            if devices.is_empty() {
                list = list.child(label(r.language.no_device(), 14., DIM));
            }
            for (device, d) in devices.iter().enumerate() {
                let n = if input {
                    d.channels
                } else {
                    d.channels.div_ceil(2)
                };
                for channel in 0..n {
                    let active = (device, channel) == (selection.index, selection.channel);
                    list = list.child(
                        row()
                            .id(("route", device * 65536 + channel))
                            .px_3()
                            .h(px(39.))
                            .gap_2()
                            .flex_shrink_0()
                            .rounded_md()
                            .justify_between()
                            .cursor_pointer()
                            .bg(rgb(if active { WARM } else { TILE }))
                            .hover(|s| s.bg(rgb(EDGE)))
                            .child(
                                label(d.name.clone(), 14., if active { GOLD } else { FG })
                                    .min_w_0()
                                    .truncate(),
                            )
                            .child(mono(
                                monitor::channel_label(input, channel, d.channels),
                                13.,
                                if active { GOLD } else { DIM },
                            ))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.routing = None;
                                s.apply(Action::Route(input, device, channel), cx)
                            })),
                    );
                }
            }
            content = content.child(list);
        }
        ui::dialog(content)
    }
}

impl Render for Studio {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let size = window.viewport_size();
        let short = size.height < px(790.);
        let narrow = size.width < px(1190.);
        let inspector = match self.rig.page {
            Page::Practice | Page::Diagnostics => None,
            Page::Parameters => Some(self.inspector(cx)),
            Page::Add(lane) | Page::Replace(Slot { lane, .. }) => Some(self.palette(lane, cx)),
            Page::Tuner => Some(col().size_full().child(self.tuner.clone())),
        };
        let content = if let Some(inspector) = inspector {
            col()
                .flex_1()
                .min_h_0()
                .child(self.board(short, narrow, cx))
                .child(
                    col()
                        .flex_shrink_0()
                        .h(px(if short { 208. } else { 224. }))
                        .mx_5()
                        .mb_4()
                        .mt_2()
                        .overflow_hidden()
                        .bg(rgb(SURFACE))
                        .rounded_xl()
                        .border_1()
                        .border_color(rgb(EDGE))
                        .child(inspector),
                )
        } else if self.rig.page == Page::Practice {
            self.practice_page(short, narrow, cx)
        } else {
            self.diagnostics_page(short, cx)
        };
        col()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e, w, cx| s.keys(e, w, cx)))
            .child(self.header(cx))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.sidebar(short, cx))
                    .child(
                        col()
                            .h_full()
                            .flex_1()
                            .min_w_0()
                            .child(self.heading(cx))
                            .child(content),
                    ),
            )
            .child(self.footer(cx))
            .map(|root| self.draw_overlays(root, cx))
            .when(self.rig.needs_recovery() || self.routing.is_some(), |s| {
                s.child(self.dialog(cx))
            })
    }
}
