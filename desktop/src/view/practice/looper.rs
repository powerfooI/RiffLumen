//! Only the tape counter and beat indicators move between transport changes.
use super::*;
use rifflumen::{
    practice::{
        drum_pattern,
        looper::{Action as Tape, Mode, Status, MAX_SECONDS},
    },
    session::{LoopControl, MonitorStatus},
};

#[derive(Default, PartialEq)]
pub(super) struct TapeDisplay {
    status: Status,
    rate: u32,
    lang: Language,
    live: bool,
}

impl Render for TapeDisplay {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        use Mode::*;
        let state = self.status;
        let lang = self.lang;
        let (name, tint) = match state.mode {
            Empty if !self.live => (
                if lang == Language::Chinese {
                    "监听已关闭"
                } else {
                    "Monitor off"
                },
                DIM,
            ),
            Empty => (lang.loop_empty(), MINT),
            Recording => (lang.loop_record(), RED),
            Armed => (lang.loop_armed(), GOLD),
            Closing => (lang.loop_closing(), GOLD),
            Playing => (lang.loop_play(), MINT),
            Overdub => (lang.loop_dub(), RED),
            Stopped => (lang.loop_stop(), LILAC),
        };
        let length = state.frames as f32 / self.rate.max(1) as f32;
        let (position, total) = if matches!(state.mode, Empty | Armed | Recording | Closing) {
            (length, MAX_SECONDS as f32)
        } else {
            (length * f32::from(state.progress) / 1000., length)
        };
        let fraction = if total > 0. { position / total } else { 0. };
        col()
            .gap_2()
            .rounded_md()
            .bg(rgb(WELL))
            .p_3()
            .child(
                row()
                    .justify_between()
                    .child(
                        row()
                            .gap_2()
                            .child(Icon::Dot.draw(tint))
                            .child(strong(name, 16., tint)),
                    )
                    .child(
                        row()
                            .gap_3()
                            .child(mono(format!("{position:05.2} s"), 15., FG))
                            .child(row().gap_1().child(Icon::Clock.draw(DIM)).child(mono(
                                format!("{total:05.2} s"),
                                13.,
                                DIM,
                            ))),
                    ),
            )
            .child(
                row()
                    .w_full()
                    .h(px(10.))
                    .gap(px(2.))
                    .children((0..48).map(|i| {
                        div().h_full().flex_1().rounded(px(1.5)).bg(rgb(
                            if (i as f32) < fraction * 48. {
                                tint
                            } else if i % 12 == 0 {
                                WIRE
                            } else {
                                EDGE
                            },
                        ))
                    })),
            )
    }
}

#[derive(Default, PartialEq)]
pub(super) struct Kit {
    pattern: u8,
    beat: u8,
    beats: u8,
    lang: Language,
}
impl Render for Kit {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let names = if self.lang == Language::Chinese {
            ["底鼓", "军鼓", "踩镲"]
        } else {
            ["Kick", "Snare", "Hi-hat"]
        };
        let mut grid = col().bg(rgb(WELL)).rounded_md().p_3().gap_2();
        for (i, mask) in drum_pattern(self.pattern).into_iter().enumerate() {
            let tint = [GOLD, BLUE, MINT][i];
            let mut lane = row().gap_1().child(label(names[i], 12., DIM).w(px(48.)));
            for n in 0..self.beats {
                let mut pair = row().flex_1().gap(px(2.));
                for off in 0..2 {
                    let hit = mask & (1 << ((n * 2 + off) % 8)) != 0;
                    pair = pair.child(
                        div()
                            .flex_1()
                            .h(px(17.))
                            .rounded(px(2.))
                            .bg(rgb(if hit { tint } else { EDGE }))
                            .when(self.beat == n + 1, |cell| {
                                cell.border_1().border_color(rgb(FG))
                            }),
                    );
                }
                lane = lane.child(pair);
            }
            grid = grid.child(lane);
        }
        grid
    }
}

impl Studio {
    pub(super) fn refresh_loop(&mut self, status: Option<MonitorStatus>, cx: &mut Context<Self>) {
        let tape = status.map(|s| s.tape).unwrap_or_default();
        if tape.mode != self.practice.mode {
            self.practice.mode = tape.mode;
            cx.notify();
        }
        if self.rig.page != Page::Looper {
            return;
        }
        let session = &self.rig.session;
        let lang = self.rig.language;
        let next = TapeDisplay {
            status: tape,
            rate: session.format().rate,
            lang,
            live: status.is_some(),
        };
        if self.practice.tape.read(cx) != &next {
            self.practice.tape.update(cx, |display, cx| {
                *display = next;
                cx.notify();
            });
        }
        let kit = Kit {
            pattern: session.transport().drums(),
            beat: status.map_or(0, |m| m.beat),
            beats: session.transport().mix().beats,
            lang,
        };
        if self.practice.kit.read(cx) != &kit {
            self.practice.kit.update(cx, |display, cx| {
                *display = kit;
                cx.notify();
            });
        }
    }

    pub(crate) fn clear_loop(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.rig.session.loop_status().mode != Mode::Empty {
            self.open_prompt(overlays::Form::ClearLoop, w, cx);
        }
    }

    fn tape_controls(&self, short: bool, cx: &mut Context<Self>) -> Div {
        use Mode::*;
        let r = &self.rig;
        let live = r.session.is_monitoring();
        let mode = r.session.loop_status().mode;
        let o = r.session.transport().loop_options();
        let blocked = mode == Playing && (o.half || o.reverse);
        let (title, accent) = match mode {
            Empty => (Icon::Dot.shortcut(r.text("Record", "录制"), "↵"), RED),
            Armed => (Icon::Close.shortcut(r.text("Cancel", "取消"), "↵"), GOLD),
            Recording | Stopped => (Icon::Play.shortcut(r.text("Play", "播放"), "↵"), MINT),
            Closing => (Icon::Dot.shortcut(r.text("Continue", "继续录制"), "↵"), RED),
            Playing | Overdub => (Icon::Plus.shortcut(r.text("Overdub", "叠录"), "↵"), RED),
        };
        let mut options = col().gap_2();
        for (index, controls) in [
            [LoopControl::Wet, LoopControl::Quantize],
            [LoopControl::Reverse, LoopControl::HalfSpeed],
        ]
        .into_iter()
        .enumerate()
        {
            let mut buttons = row().gap_2();
            for (j, control) in controls.into_iter().enumerate() {
                let (name, key, active, color) = match control {
                    LoopControl::Wet => (
                        if o.wet {
                            r.text("Record wet", "录制湿声")
                        } else {
                            r.text("Record dry", "录制干声")
                        },
                        "F",
                        o.wet,
                        BLUE,
                    ),
                    LoopControl::Quantize => {
                        (r.text("Bar sync", "小节同步"), "I", o.quantize, MINT)
                    }
                    LoopControl::Reverse => (r.text("Reverse", "反向播放"), "Z", o.reverse, LILAC),
                    LoopControl::HalfSpeed => {
                        (r.text("Half speed", "半速播放"), "O", o.half, LILAC)
                    }
                    LoopControl::Drums => unreachable!(),
                };
                let enabled = !matches!(control, LoopControl::Wet) || mode == Empty;
                buttons = buttons.child(
                    action_button(
                        ("loop-option", index * 2 + j),
                        ui::shortcut(name, key),
                        if active { color } else { DIM },
                        Action::Loop(LoopCommand::Toggle(control)),
                        enabled,
                        cx,
                    )
                    .flex_1()
                    .px_1()
                    .when(active, |b| b.bg(rgb(EDGE))),
                );
            }
            options = options.child(buttons);
        }
        let note = if !live {
            r.text(
                "Press Space to start monitoring, then Enter to record.",
                "按空格开启监听，再按回车录制。",
            )
        } else if blocked {
            r.language.loop_normal()
        } else if mode == Overdub {
            r.text(
                "One pass per overdub. Y cancels this pass.",
                "每次叠录一圈，按 Y 取消本次叠录。",
            )
        } else if mode == Empty {
            r.text(
                "Dry loops feed the chain. Wet loops keep the tone.",
                "干声循环经过效果链，湿声循环保留录制音色。",
            )
        } else {
            r.text(
                "Stop with P, then export before turning monitoring off.",
                "按 P 停止循环，关闭监听前请先导出。",
            )
        };
        panel(short)
            .flex_1()
            .h_full()
            .justify_between()
            .child(self.practice.tape.clone())
            .child(
                row()
                    .gap_2()
                    .child(
                        action_button(
                            "loop-record",
                            title,
                            accent,
                            Action::Loop(LoopCommand::Tape(Tape::Record)),
                            live && !blocked && mode != Overdub,
                            cx,
                        )
                        .px_1()
                        .gap_1()
                        .flex_1()
                        .h(px(38.))
                        .when(live && accent == RED && !blocked && mode != Overdub, |b| {
                            b.bg(rgb(DANGER_BG))
                        }),
                    )
                    .child(
                        action_button(
                            "loop-stop",
                            Icon::Stop.shortcut(r.language.loop_pause(), "P"),
                            FG,
                            Action::Loop(LoopCommand::Tape(Tape::Stop)),
                            !matches!(mode, Empty | Stopped),
                            cx,
                        )
                        .px_1()
                        .gap_1()
                        .flex_1()
                        .h(px(38.)),
                    )
                    .child(
                        action_button(
                            "loop-undo",
                            ui::shortcut(
                                if mode == Overdub {
                                    r.text("Cancel", "取消")
                                } else {
                                    r.language.loop_undo()
                                },
                                "Y",
                            ),
                            BLUE,
                            Action::Loop(LoopCommand::Tape(Tape::Undo)),
                            matches!(mode, Playing | Stopped | Overdub),
                            cx,
                        )
                        .px_1()
                        .gap_1()
                        .flex_1()
                        .h(px(38.)),
                    ),
            )
            .child(options)
            .when(live, |v| {
                v.child(self.tone_context(r.text("Live tone", "现场音色")))
            })
            .child(label(note, 12., DIM).truncate())
    }

    fn drum_controls(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let t = r.session.transport();
        let mut buttons = ui::segments();
        for (n, title) in [r.text("Off", "关闭"), "Rock", "Dance", "Funk"]
            .into_iter()
            .enumerate()
        {
            let active = n == t.drums() as usize;
            buttons = buttons.child(
                button(
                    ("drums", n),
                    title,
                    if active { GOLD } else { DIM },
                    Action::Loop(LoopCommand::Pattern(n as u8)),
                    cx,
                )
                .px_1()
                .flex_1()
                .bg(rgb(if active { EDGE } else { WELL })),
            );
        }
        panel(short)
            .h_full()
            .w(gpui::relative(0.43))
            .justify_between()
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(
                        Icon::Drum,
                        r.text("Drum machine", "鼓机"),
                        GOLD,
                    ))
                    .child(mono(format!("{} BPM", t.mix().bpm), 13., GOLD)),
            )
            .child(buttons)
            .child(self.practice.kit.clone())
            .child(
                row()
                    .justify_between()
                    .child(label(r.text("Metronome sync", "跟随节拍器"), 12., DIM))
                    .child(
                        button(
                            "cycle-pattern",
                            ui::shortcut(r.text("Next pattern", "切换节奏"), "D"),
                            DIM,
                            Action::Loop(LoopCommand::Toggle(LoopControl::Drums)),
                            cx,
                        )
                        .h(px(26.)),
                    ),
            )
    }

    pub(in crate::view) fn looper_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mode = r.session.loop_status().mode;
        col()
            .mx_5()
            .mb_4()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(
                row()
                    .gap_2()
                    .child(ui::heading(
                        Icon::Repeat,
                        r.text("Phrase looper", "循环录音"),
                        MINT,
                    ))
                    .child(mono(format!("{MAX_SECONDS} s"), 11., SOFT))
                    .child(mono("STEREO", 11., SOFT))
                    .child(div().flex_1())
                    .child(action_button(
                        "loop-export",
                        ui::shortcut(r.text("Export WAV", "导出 WAV"), "W"),
                        BLUE,
                        Action::Loop(LoopCommand::Export),
                        mode == Mode::Stopped,
                        cx,
                    ))
                    .child(ui::button(
                        "loop-clear",
                        ui::shortcut(r.text("Clear…", "清空…"), "Delete"),
                        RED,
                        mode != Mode::Empty,
                        cx.listener(|s, _, w, cx| s.clear_loop(w, cx)),
                    ))
                    .child(toolbar_divider())
                    .child(self.close_button("loop-close", cx)),
            )
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(self.tape_controls(short, cx))
                    .child(self.drum_controls(short, cx)),
            )
            .child(self.metronome(short, cx))
    }
}
