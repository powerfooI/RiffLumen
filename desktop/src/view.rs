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
mod live;

enum BackingTarget {
    Open,
    Resume,
    Project(usize),
}
mod midi;
mod monitor;
pub(crate) mod overlays;
mod packs;
mod parameters;
pub(crate) mod practice;
mod programs;
mod routing;
mod setup;
mod stage;
mod studio;
pub(crate) mod tuner;
use super::{
    art,
    rig::{Action, Command, LoopCommand, MidiCommand, Page, Panel as HubPanel, Tab},
    Meters, Studio,
};
use gpui::{div, prelude::*, px, rgb, Context, Div, Pixels, Stateful, Window};
use overlays::More;
use rifflumen::{
    editor::Slot,
    i18n::Language,
    library::Entry,
    preset::{Kind, FACTORY, LANES},
};

use rifflumen_ui::{self as ui, col, label, mono, row, strong, theme::*, ButtonLabel, Icon};

impl Page {
    // Only pages that edit the current preset own its toolbar.
    fn shows_preset_heading(self) -> bool {
        matches!(
            self,
            Self::Parameters
                | Self::Add(_)
                | Self::Replace(_)
                | Self::Asset(..)
                | Self::Routing
                | Self::Slots
                | Self::Scenes
                | Self::Midi
        )
    }
}

impl Studio {
    fn audio_format(&self, format: rifflumen::Format, size: f32, tint: u32) -> Div {
        row()
            .gap_3()
            .child(mono(
                format!("{} kHz", format.rate as f32 / 1000.),
                size,
                tint,
            ))
            .child(mono(
                format!("{} {}", format.size, self.rig.text("frames", "帧")),
                size,
                tint,
            ))
    }
}

fn toolbar_divider() -> Div {
    div().w(px(1.)).h(px(14.)).bg(rgb(EDGE))
}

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
    fn toolbar_button(
        &self,
        id: &'static str,
        icon: Icon,
        action: Action,
        title: &'static str,
        key: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        button(id, icon, DIM, action, cx)
            .size(px(28.))
            .bg(gpui::transparent_black())
            .when(self.show_hints(), |v| match key {
                Some(key) => v.tooltip(ui::shortcut_tooltip(title, key)),
                None => v.tooltip(ui::tooltip(title)),
            })
    }

    fn close_button(&self, id: &'static str, cx: &mut Context<Self>) -> Stateful<Div> {
        self.toolbar_button(
            id,
            Icon::Close,
            Action::Back,
            self.rig.text("Close", "关闭"),
            Some("Esc"),
            cx,
        )
    }

    fn tone_context(&self, caption: &'static str) -> Div {
        let session = &self.rig.session;
        let name = &session.board().name;
        row()
            .min_w_0()
            .gap_2()
            .child(label(caption, 12., DIM).flex_shrink_0())
            .when(session.alternate().is_some(), |v| {
                v.child(mono(if session.side_b() { "B" } else { "A" }, 12., GOLD))
            })
            .child(
                ui::name(name.clone(), 12., SILVER)
                    .id("current-tone")
                    .when(self.show_hints(), |v| v.tooltip(ui::tooltip(name.clone()))),
            )
    }

    fn preset_heading(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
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
            action_button(id, icon, FG, action, enabled, cx)
                .bg(gpui::transparent_black())
                .when(self.show_hints(), |v| {
                    v.tooltip(ui::shortcut_tooltip(title, key))
                })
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
            .when(r.session.alternate().is_some(), |v| {
                v.child(self.comparison_status(cx))
            })
            .when(r.loading(), |v| {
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
            .child(self.more_button(More::Preset, cx))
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

const HEADER_HEIGHT: f32 = 55.;

pub(crate) fn traffic_light_position() -> gpui::Point<Pixels> {
    // Center the 14 pt native buttons above the header's bottom border.
    gpui::point(px(18.), px((HEADER_HEIGHT - 1. - 14.) / 2.))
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
            header: cache(
                style().w_full().h(px(HEADER_HEIGHT)).flex_shrink_0(),
                Studio::header,
            ),
            library: cache(style().size_full(), |s, w, cx| {
                s.sidebar(w.viewport_size().height < px(790.), cx)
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
        let with_board = |inspector: Div, cx: &mut Context<Self>| {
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
        };
        let page = self.rig.page;
        let content = match page {
            Page::Live => unreachable!("Stage mode owns the full window"),
            Page::Parameters => with_board(self.inspector(narrow, cx), cx),
            Page::Add(lane) | Page::Replace(Slot { lane, .. }) => {
                with_board(self.palette(lane, narrow, cx), cx)
            }
            Page::Asset(slot, replace) => {
                if let Some(draft) = &self.rig.cab {
                    self.cabinet_page(draft, short, cx)
                } else {
                    with_board(self.asset_panel(slot, replace, cx), cx)
                }
            }
            Page::Compare | Page::ToneMatch | Page::Scenes | Page::Setlist => {
                self.stage_page(short, cx)
            }
            Page::Locks | Page::Audio | Page::Instruments => self.setup_page(short, cx),
            Page::Routing => self.route_page(short, cx),
            Page::Slots => self.slot_page(short, cx),
            Page::Packs => self.pack_page(short, cx),
            Page::Looper => self.looper_page(short, cx),
            Page::Midi => self.midi_page(short, cx),
            Page::Hub(panel) => self.hub_view(panel, short, cx),
            Page::Practice => self.practice_page(short, narrow, cx),
            Page::Diagnostics => self.diagnostics_page(short, cx),
            Page::Tuner => self.tuner_page(cx),
        };
        let editor = col().size_full();
        if page.shows_preset_heading() {
            editor.child(self.preset_heading(narrow, cx))
        } else {
            editor.pt_4()
        }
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
            .map(|root| {
                if self.rig.page == Page::Live || self.rig.stage.live_tuner {
                    return root.child(self.live_view(window, cx));
                }
                root.child(self.panels.header.clone())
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
            })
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_preset_editors_show_the_preset_heading() {
        let slot = Slot { lane: 0, index: 0 };
        for page in [
            Page::Parameters,
            Page::Add(0),
            Page::Replace(slot),
            Page::Asset(slot, false),
            Page::Asset(slot, true),
            Page::Routing,
            Page::Slots,
            Page::Scenes,
            Page::Midi,
        ] {
            assert!(page.shows_preset_heading());
        }
        for page in [
            Page::Packs,
            Page::Tuner,
            Page::Locks,
            Page::Audio,
            Page::Instruments,
            Page::Diagnostics,
            Page::Practice,
            Page::Looper,
            Page::Compare,
            Page::ToneMatch,
            Page::Setlist,
            Page::Hub(HubPanel::Settings),
            Page::Hub(HubPanel::Setup),
            Page::Hub(HubPanel::Latency),
            Page::Hub(HubPanel::Mixer),
            Page::Hub(HubPanel::Recovery),
            Page::Hub(HubPanel::Projects),
        ] {
            assert!(!page.shows_preset_heading());
        }
    }
}
