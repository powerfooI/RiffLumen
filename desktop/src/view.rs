//! GPUI layout and navigation. Audio work is delegated to the shared Session.
mod assets;
pub(crate) mod bank;
mod cabinet;
mod chain;
pub(crate) mod devices;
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
mod studio;
use super::{
    art,
    rig::{Action, Command, LoopCommand, MidiCommand, Page, Panel as HubPanel, Tab},
    Meters, Studio, Tuner,
};
use gpui::{div, prelude::*, px, rgb, Context, Div, Pixels, Stateful, Window};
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
    fn close_button(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        button(
            id,
            ui::shortcut(self.rig.text("Close", "关闭"), "Esc"),
            DIM,
            Action::Back,
            cx,
        )
    }

    fn heading(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let (undo, redo) = r.session.history();
        let current = r.entry();
        let starred = current
            .as_ref()
            .is_some_and(|e| r.shelf.favorites().contains(e));
        let history = |id: &'static str,
                       icon: Icon,
                       title: &'static str,
                       key: &'static str,
                       action,
                       enabled,
                       cx: &mut Context<Self>| {
            if narrow {
                action_button(id, icon, FG, action, enabled, cx)
                    .w_auto()
                    .px_1p5()
                    .gap_1()
                    .child(
                        ui::keycap(key)
                            .bg(rgb(RECESSED))
                            .when(!enabled, |v| v.text_color(rgb(INACTIVE))),
                    )
                    .when(self.show_hints(), |v| {
                        v.tooltip(ui::shortcut_tooltip(title, key))
                    })
            } else {
                action_button(id, icon.shortcut(title, key), FG, action, enabled, cx)
            }
        };
        row()
            .h(px(65.))
            .flex_shrink_0()
            .px_5()
            .gap(px(if narrow { 6. } else { 12. }))
            .child(
                ui::name_block(board.name.clone(), if narrow { 20. } else { 23. }, FG)
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .id("board-name")
                    .when(self.show_hints(), |v| {
                        v.tooltip(ui::tooltip(board.name.clone()))
                    }),
            )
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
                let edited = r.text("Edited", "已调整");
                if narrow && r.session.alternate().is_some() {
                    v.child(
                        div()
                            .id("edited")
                            .size(px(7.))
                            .rounded_full()
                            .bg(rgb(GOLD))
                            .tooltip(ui::tooltip(edited)),
                    )
                } else {
                    v.child(status_label(edited, GOLD))
                }
            })
            .child(div().flex_1())
            .child(self.stage_nav(narrow, cx))
            .when(r.loading() && r.page != Page::ToneMatch, |v| {
                v.child(mono(r.text("Loading…", "加载中…"), 12., GOLD))
            })
            .child(history(
                "undo",
                Icon::Undo,
                r.text("Undo", "撤销"),
                "⌘Z",
                Action::Undo,
                undo > 0,
                cx,
            ))
            .child(history(
                "redo",
                Icon::Redo,
                r.text("Redo", "重做"),
                "⇧⌘Z",
                Action::Redo,
                redo > 0,
                cx,
            ))
            .child(self.save_controls(cx))
    }

    fn recovery_dialog(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut content = ui::dialog_panel()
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
    preferred_library_width: Option<Pixels>,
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
            header: cache(style().w_full().h(px(65.)).flex_shrink_0(), |s, w, cx| {
                s.header(s.panels.library_width(w), cx)
            }),
            library: cache(style().size_full(), |s, w, cx| {
                s.sidebar(
                    w.viewport_size().height < px(790.),
                    s.panels.library_width(w) < px(250.),
                    cx,
                )
            }),
            editor: cache(style().h_full().flex_1().min_w_0(), Studio::editor),
            preferred_library_width: None,
        }
    }
}

impl Studio {
    fn editor(&self, window: &Window, cx: &mut Context<Self>) -> Div {
        let size = window.viewport_size();
        let short = self.rig.hub.prefs.compact || size.height < px(790.);
        let narrow = size.width - self.panels.library_width(window) < px(976.);
        let inspector = match self.rig.page {
            Page::Hub(_)
            | Page::Locks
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
            Page::Tuner => Some(self.tuner_panel(cx)),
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
        } else if let Page::Hub(panel) = self.rig.page {
            self.hub_view(panel, short, cx)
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
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let width = self.panels.library_width(window);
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
                    .child(
                        div()
                            .relative()
                            .w(width)
                            .h_full()
                            .flex_shrink_0()
                            .child(self.panels.library.clone())
                            .when(window.viewport_size().width > px(1000.), |v| {
                                v.child(self.library_divider(cx))
                            }),
                    )
                    .child(self.panels.editor.clone()),
            )
            .child(self.footer(width, cx))
            .map(|root| self.draw_overlays(root, cx))
            .when(self.help, |s| s.child(self.key_guide(cx)))
            .when(self.rig.audition.is_some(), |s| {
                s.child(self.audition_dialog(cx))
            })
            .map(|root| {
                if self.rig.needs_recovery() {
                    root.child(self.recovery_dialog(cx))
                } else if let Some(picker) = &self.device_picker {
                    root.child(picker.dialog(&self.rig, cx))
                } else {
                    root
                }
            })
    }
}
