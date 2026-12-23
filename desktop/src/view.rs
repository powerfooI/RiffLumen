//! GPUI layout and navigation. Audio work is delegated to the shared Session.
mod assets;
pub(crate) mod bank;
mod cabinet;
mod chain;
pub(crate) mod diagnostics;
mod eq;
mod instruments;
mod keys;
pub(crate) mod library;
mod midi;
mod monitor;
pub(crate) mod overlays;
mod parameters;
pub(crate) mod practice;
mod programs;
mod routing;
mod setup;
mod stage;
use super::{
    art,
    rig::{Action, LoopCommand, MidiCommand, Page, Tab},
    Meters, Studio, Tuner,
};
use gpui::{div, prelude::*, px, rgb, Context, Div, Stateful, Window};
use rifflumen::{
    editor::Slot,
    i18n::Language,
    library::Entry,
    preset::{Kind, FACTORY, LANES},
};

use rifflumen_ui::{self as ui, col, label, mono, row, strong, theme::*, ButtonLabel, Icon};

fn status_label(text: &'static str, tint: u32) -> Div {
    row()
        .gap_1()
        .child(div().size(px(6.)).rounded_full().bg(rgb(tint)))
        .child(label(text, 12., tint))
}

fn button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<ButtonLabel>,
    color: u32,
    action: Action,
    cx: &mut Context<Studio>,
) -> Stateful<Div> {
    action_button(id, label, color, action, true, cx)
}

fn action_button(
    id: impl Into<gpui::ElementId>,
    label: impl Into<ButtonLabel>,
    color: u32,
    action: Action,
    enabled: bool,
    cx: &mut Context<Studio>,
) -> Stateful<Div> {
    ui::button(
        id,
        label,
        color,
        enabled,
        cx.listener(move |s, _, _, cx| s.apply(action, cx)),
    )
}

impl Studio {
    fn heading(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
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
            .px_5()
            .gap(px(if narrow { 6. } else { 12. }))
            .child(strong(board.name.clone(), 24., FG).truncate().min_w_0())
            .when(current.is_some(), |v| {
                v.child(
                    button(
                        "star",
                        Icon::Star { filled: starred },
                        if starred { GOLD } else { DIM },
                        Action::Favorite,
                        cx,
                    )
                    .bg(rgb(BG)),
                )
            })
            .when(r.session.dirty(), |v| {
                v.child(status_label(r.text("Edited", "已调整"), GOLD))
            })
            .child(div().flex_1())
            .child(self.stage_nav(narrow, cx))
            .when(r.loading(), |v| {
                v.child(mono(r.text("Loading…", "加载中…"), 12., GOLD))
            })
            .child(action_button(
                "undo",
                Icon::Undo.before(r.text("Undo", "撤销")),
                FG,
                Action::Undo,
                undo > 0,
                cx,
            ))
            .child(action_button(
                "redo",
                Icon::Redo.before(r.text("Redo", "重做")),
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
                        ui::button(
                            "close",
                            Icon::Close.before("Esc"),
                            DIM,
                            true,
                            cx.listener(|s, _, _, cx| {
                                s.routing = None;
                                cx.notify()
                            }),
                        )
                        .bg(rgb(SURFACE)),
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

// A meter update needs a new frame, but does not change the library,
// controls or signal chain. Reuse their layout and paint until Studio
// notifies, the window changes, or a child view (e.g. the tuner) updates.
struct Panel {
    studio: gpui::WeakEntity<Studio>,
    build: fn(&Studio, &Window, &mut Context<Studio>) -> Div,
}

impl Render for Panel {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.studio
            .update(cx, |s, cx| (self.build)(s, window, cx))
            .unwrap_or_else(|_| div())
    }
}

pub(crate) struct Panels {
    header: gpui::AnyView,
    library: gpui::AnyView,
    editor: gpui::AnyView,
}

impl Panels {
    pub(crate) fn new(cx: &mut Context<Studio>) -> Self {
        let studio = cx.entity();
        let mut cache = |style, build| {
            let panel = cx.new(|cx| {
                cx.observe(&studio, |_, _, cx| cx.notify()).detach();
                Panel {
                    studio: studio.downgrade(),
                    build,
                }
            });
            gpui::AnyView::from(panel).cached(style)
        };
        let style = gpui::StyleRefinement::default;
        Self {
            header: cache(style().w_full().h(px(65.)).flex_shrink_0(), |s, _, cx| {
                s.header(cx)
            }),
            library: cache(style().w(px(214.)).h_full().flex_shrink_0(), |s, w, cx| {
                s.sidebar(w.viewport_size().height < px(790.), cx)
            }),
            editor: cache(style().h_full().flex_1().min_w_0(), Studio::editor),
        }
    }
}

impl Studio {
    fn editor(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let size = window.viewport_size();
        let short = size.height < px(790.);
        let narrow = size.width < px(1190.);
        let inspector = match self.rig.page {
            Page::Locks
            | Page::Instruments
            | Page::Audio
            | Page::Practice
            | Page::Diagnostics
            | Page::Looper
            | Page::Midi => None,
            Page::Asset(..) if self.rig.cab.is_some() => None,
            Page::Asset(slot, replace) => Some(self.asset_panel(slot, replace, cx)),
            Page::Routing
            | Page::Slots
            | Page::Compare
            | Page::ToneMatch
            | Page::Scenes
            | Page::Setlist => None,
            Page::Parameters => Some(self.inspector(narrow, cx)),
            Page::Add(lane) | Page::Replace(Slot { lane, .. }) => {
                Some(self.palette(lane, narrow, cx))
            }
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
                        .h(px(
                            if self.rig.page == Page::Parameters
                                && self
                                    .rig
                                    .selected
                                    .and_then(|s| s.pedal(self.rig.session.board()))
                                    .is_some_and(|p| p.kind == Kind::Peq)
                            {
                                if short {
                                    220.
                                } else {
                                    232.
                                }
                            } else if short {
                                208.
                            } else {
                                224.
                            },
                        ))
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
        } else if let Some(draft) = &self.rig.cab {
            self.cabinet_page(draft, short, cx)
        } else if matches!(
            self.rig.page,
            Page::Compare | Page::ToneMatch | Page::Scenes | Page::Setlist
        ) {
            self.stage_page(short, cx)
        } else if matches!(self.rig.page, Page::Locks | Page::Audio | Page::Instruments) {
            self.setup_page(short, cx)
        } else if self.rig.page == Page::Routing {
            self.route_page(short, cx)
        } else if self.rig.page == Page::Slots {
            self.slot_page(short, cx)
        } else if self.rig.page == Page::Looper {
            self.looper_page(short, cx)
        } else if self.rig.page == Page::Midi {
            self.midi_page(short, cx)
        } else if self.rig.page == Page::Practice {
            self.practice_page(short, narrow, cx)
        } else {
            self.diagnostics_page(short, cx)
        };
        col()
            .size_full()
            .child(self.heading(narrow, cx))
            .child(content)
    }
}

impl Render for Studio {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        col()
            .relative()
            .size_full()
            .overflow_hidden()
            .bg(rgb(BG))
            .text_color(rgb(FG))
            .text_size(px(14.))
            .track_focus(&self.focus)
            .on_key_down(cx.listener(|s, e, w, cx| s.keys(e, w, cx)))
            .child(self.panels.header.clone())
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .w_full()
                    .child(self.panels.library.clone())
                    .child(self.panels.editor.clone()),
            )
            .child(self.footer(cx))
            .map(|root| self.draw_overlays(root, cx))
            .when(self.help, |s| s.child(self.key_guide(cx)))
            .when(self.rig.audition.is_some(), |s| {
                s.child(self.audition_dialog(cx))
            })
            .when(self.rig.needs_recovery() || self.routing.is_some(), |s| {
                s.child(self.dialog(cx))
            })
    }
}
