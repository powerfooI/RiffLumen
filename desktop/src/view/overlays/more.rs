//! Regional menus share the board's actions and only advertise applicable shortcuts.
use super::*;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::view) enum More {
    Tools,
    Practice,
    Preset,
    Sidebar,
    Audio,
}

impl More {
    pub(super) fn opens_above(self) -> bool {
        matches!(self, Self::Sidebar | Self::Audio)
    }

    fn actions(self, r: &Rig) -> Vec<(&'static str, &'static str, Action)> {
        match self {
            Self::Tools => vec![
                (
                    if r.page == Page::Practice {
                        r.text("Close practice", "关闭练习")
                    } else if matches!(r.page, Page::Hub(panel) if panel.is_practice()) {
                        r.text("Back to practice", "返回练习室")
                    } else {
                        r.text("Practice", "练习")
                    },
                    "J",
                    Action::Practice,
                ),
                (
                    r.text("Stage mode", "演奏模式"),
                    "F2",
                    Action::Stage(Cue::Live),
                ),
            ],
            Self::Practice => vec![
                (
                    r.text("Practice projects", "练习存档"),
                    "",
                    Action::Hub(Command::Show(HubPanel::Projects)),
                ),
                (
                    r.text("Recording recovery & trash", "录音恢复与回收站"),
                    "",
                    Action::Hub(Command::Show(HubPanel::Recovery)),
                ),
            ],
            Self::Preset => vec![
                (
                    if r.page == Page::Compare {
                        r.text("Hide A/B", "收起对比")
                    } else {
                        r.text("Compare A/B", "A/B 对比")
                    },
                    if r.page == Page::Practice { "" } else { "A" },
                    Action::Stage(Cue::Compare),
                ),
                (r.text("Scenes", "场景"), "V", Action::Stage(Cue::Scenes)),
                (
                    r.text("Setlist", "曲目"),
                    if matches!(r.page, Page::Scenes | Page::Looper) {
                        ""
                    } else {
                        "D"
                    },
                    Action::Stage(Cue::Setlist),
                ),
            ],
            Self::Sidebar => vec![
                ("MIDI", "F5", Action::Midi(MidiCommand::Panel)),
                (
                    r.text("Keyboard shortcuts", "键盘快捷键"),
                    "F1",
                    Action::Help,
                ),
                (r.text("中文", "English"), "F6", Action::Language),
            ],
            Self::Audio => vec![
                (
                    r.text("Level diagnostics", "电平诊断"),
                    "F9",
                    Action::Diagnostics,
                ),
                (r.text("Audio format", "音频格式"), "", Action::Audio),
                (
                    r.text("Latency", "延迟校准"),
                    "",
                    Action::Hub(Command::Show(HubPanel::Latency)),
                ),
            ],
        }
    }

    fn enabled(action: Action, r: &Rig) -> bool {
        match action {
            Action::Stage(_) | Action::Midi(_) => r.can_save(),
            Action::Language => true,
            _ => !r.loading(),
        }
    }

    fn can_open_track(r: &Rig) -> bool {
        !r.loading() && !r.session.transport().decoding()
    }

    pub(super) fn accepts(self, key: &str, r: &Rig) -> bool {
        if self == Self::Tools && key == "l" {
            return Self::can_open_track(r);
        }
        self.actions(r).into_iter().any(|(_, hint, action)| {
            !hint.is_empty() && key.eq_ignore_ascii_case(hint) && Self::enabled(action, r)
        })
    }
}

impl Studio {
    pub(in crate::view) fn more_button(&self, group: More, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let expanded = matches!(self.overlays.menu, Some(Menu::More(current)) if current == group);
        let (id, hint, active) = match group {
            More::Tools => (
                "tools",
                r.text("Practice and backing tracks", "练习与伴奏"),
                r.page == Page::Practice
                    || matches!(r.page, Page::Hub(panel) if panel.is_practice()),
            ),
            More::Practice => (
                "practice-actions",
                r.text("Projects and recording recovery", "练习存档与录音恢复"),
                false,
            ),
            More::Preset => (
                "preset-actions",
                r.text("Compare, scenes and setlist", "对比、场景与曲目"),
                matches!(
                    r.page,
                    Page::Compare | Page::ToneMatch | Page::Scenes | Page::Setlist
                ),
            ),
            More::Sidebar => (
                "sidebar-actions",
                r.text("MIDI, shortcuts and language", "MIDI、快捷键与语言"),
                r.page == Page::Midi,
            ),
            More::Audio => (
                "audio-actions",
                r.text("Audio diagnostics and settings", "音频诊断与设置"),
                matches!(
                    r.page,
                    Page::Diagnostics | Page::Audio | Page::Hub(HubPanel::Latency)
                ),
            ),
        };
        let reamp = group == More::Tools && r.session.transport().reamp() && r.playing();
        let label = match group {
            More::Tools => Icon::vertical(expanded).after(if reamp {
                r.text("Reamp", "干声重放")
            } else {
                r.text("Tools", "工具")
            }),
            More::Audio => Icon::vertical(!expanded).into(),
            _ => Icon::More.into(),
        };
        let tint = if reamp || (group == More::Sidebar && r.midi.connected().is_some()) {
            MINT
        } else if expanded || active {
            GOLD
        } else if group == More::Practice {
            DIM
        } else {
            FG
        };
        // Outside presses dismiss on mouse-down. Give the closed trigger its
        // own click state so the same mouse-up cannot immediately reopen it.
        let trigger = ui::button(
            (id, usize::from(expanded)),
            label,
            tint,
            group != More::Preset || r.can_save(),
            cx.listener(move |s, _, _, cx| {
                s.overlays.close_menus();
                if !expanded {
                    s.overlays.menu = Some(Menu::More(group));
                }
                cx.notify();
            }),
        )
        .when(group == More::Tools, |v| v.h(px(36.)))
        .when(group == More::Practice, |v| {
            v.size(px(28.)).bg(gpui::transparent_black())
        })
        .when(expanded || active, |v| v.bg(rgb(WARM)))
        .when(self.show_hints(), |v| v.tooltip(ui::tooltip(hint)));
        row()
            .relative()
            .flex_shrink_0()
            .child(trigger)
            .when(expanded, |v| {
                v.child(
                    div()
                        .absolute()
                        .right_0()
                        .map(|v| {
                            if group.opens_above() {
                                v.top(px(-4.))
                            } else {
                                v.bottom(px(-4.))
                            }
                        })
                        .child(self.popup(Menu::More(group), cx)),
                )
            })
    }

    pub(super) fn more_items(&self, group: More, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut items = col();
        for (i, (title, key, action)) in group.actions(r).into_iter().enumerate() {
            items = items.child(ui::menu_item(
                ("more-option", i),
                title,
                key,
                More::enabled(action, r),
                false,
                cx.listener(move |s, _, _, cx| s.apply(action, cx)),
            ));
        }
        if group == More::Tools {
            items = items.child(ui::menu_item(
                "open-backing",
                r.text("Open backing track…", "打开伴奏…"),
                "L",
                More::can_open_track(r),
                false,
                cx.listener(|s, _, _, cx| {
                    s.overlays.close_menus();
                    cx.notify();
                    s.choose_track(cx);
                }),
            ));
        }
        items
    }
}
