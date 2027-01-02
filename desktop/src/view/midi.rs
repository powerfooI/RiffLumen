//! MIDI input selection and preset-local mappings. Targets can be edited
//! without a controller, including both endpoints of an expression range.
use super::*;
use overlays::{Choice, Form};
use rifflumen::{
    editor::{Binding, ExpressionEnd},
    midi::Message,
};
use ui::MenuEvent;

fn cc_text(target: Binding, r: &crate::rig::Rig) -> String {
    target
        .number(r.session.board())
        .map_or_else(|| "—".into(), |n| format!("CC {n}"))
}

fn panel(short: bool) -> Div {
    ui::panel()
        .min_w_0()
        .flex_1()
        .h_full()
        .gap_3()
        .p(px(if short { 14. } else { 18. }))
}

impl Studio {
    fn midi_dropdown(
        &self,
        choice: Choice,
        entries: Vec<(String, MidiCommand)>,
        selected: usize,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let (names, commands): (Vec<_>, Vec<_>) = entries.into_iter().unzip();
        let id = if choice == Choice::MidiPort {
            "midi-port"
        } else {
            "midi-pedal"
        };
        ui::dropdown(
            id,
            &names.iter().map(String::as_str).collect::<Vec<_>>(),
            selected,
            self.overlays.choice == Some(choice),
            cx.listener(move |s, e: &MenuEvent, _, cx| {
                match *e {
                    MenuEvent::Open => s.overlays.choice = Some(choice),
                    MenuEvent::Close => s.overlays.choice = None,
                    MenuEvent::Select(i) => s.apply(Action::Midi(commands[i]), cx),
                }
                cx.notify();
            }),
        )
    }

    fn midi_header(&self, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mut entries = vec![(
            r.text("Disconnected", "未连接").to_owned(),
            MidiCommand::Connect(None),
        )];
        let mut active = 0;
        for (i, port) in r.midi.ports.iter().enumerate() {
            if Some(port.id) == r.midi.connected() {
                active = i + 1;
            }
            entries.push((port.name.clone(), MidiCommand::Connect(Some(port.id))));
        }
        let info = match r.midi.last {
            Some(Message::Program(pc)) => format!("PC {pc}"),
            Some(Message::Control { number, value }) => format!("CC {number}   →   {value}"),
            None if active > 0 => r.text("Listening", "等待输入").into(),
            None if r.midi.ports.is_empty() => r.text("No inputs found", "未找到输入设备").into(),
            None => r.text("Choose an input", "请选择输入设备").into(),
        };
        row()
            .gap_2()
            .child(ui::heading(
                Icon::Midi,
                r.text("MIDI input", "MIDI 输入"),
                LILAC,
            ))
            .child(
                self.midi_dropdown(Choice::MidiPort, entries, active, cx)
                    .w(gpui::relative(0.34))
                    .min_w_0(),
            )
            .child(mono(info, 12., if active > 0 { MINT } else { DIM }))
            .child(div().flex_1())
            .child(self.toolbar_button(
                "scan-ports",
                Icon::Refresh,
                Action::Midi(MidiCommand::Scan),
                r.text("Refresh MIDI inputs", "刷新 MIDI 输入"),
                None,
                cx,
            ))
            .child(toolbar_divider())
            .child(self.toolbar_button(
                "midi-close",
                Icon::Close,
                Action::Back,
                r.text("Close", "关闭"),
                r.midi.controller.learn.is_none().then_some("Esc"),
                cx,
            ))
    }

    fn midi_targets(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let current = r.midi_target();
        let mut entries = vec![];
        let mut active = 0;
        for (lane, path) in board.lanes.iter().enumerate() {
            for (index, fx) in path.iter().enumerate() {
                let slot = Slot { lane, index };
                if Some(slot) == r.selected {
                    active = entries.len();
                }
                let target = if fx.kind.parameters().is_empty() {
                    Binding::Switch(slot)
                } else {
                    Binding::Parameter { slot, parameter: 0 }
                };
                entries.push((
                    format!("{}  {:02}   {}", LANES[lane], index + 1, fx.kind.name()),
                    MidiCommand::Target(target),
                ));
            }
        }
        let mut list = col()
            .id("cc-targets")
            .flex_1()
            .min_h_0()
            .gap_1()
            .overflow_y_scroll();
        if let Some(slot) = r.selected {
            if let Some(fx) = slot.pedal(board) {
                let switch = (r.text("Effect switch", "效果器开关"), Binding::Switch(slot));
                let params = fx
                    .kind
                    .parameters()
                    .iter()
                    .enumerate()
                    .map(|(parameter, p)| (p.name, Binding::Parameter { slot, parameter }));
                for (i, (name, target)) in std::iter::once(switch).chain(params).enumerate() {
                    let selected = current == Some(target);
                    let tint = if selected { GOLD } else { FG };
                    list = list.child(
                        row()
                            .id(("cc-row", i))
                            .h(px(if short { 28. } else { 36. }))
                            .flex_shrink_0()
                            .px_3()
                            .justify_between()
                            .rounded_md()
                            .bg(rgb(if selected { SELECTED } else { WELL }))
                            .hover(|s| s.bg(rgb(HOVER)))
                            .cursor_pointer()
                            .child(label(name, 13., tint))
                            .child(mono(
                                cc_text(target, r),
                                12.,
                                if selected { GOLD } else { DIM },
                            ))
                            .on_click(cx.listener(move |s, _, _, cx| {
                                s.apply(Action::Midi(MidiCommand::Target(target)), cx)
                            })),
                    );
                }
            }
        } else {
            list = list.child(label(
                r.text(
                    "Add an effect to assign a controller.",
                    "添加效果器后即可分配控制器。",
                ),
                13.,
                DIM,
            ));
        }
        let mut scenes = row().gap_1();
        for (i, scene) in board.scenes.iter().enumerate() {
            let target = Binding::Scene(i);
            let selected = current == Some(target);
            scenes = scenes.child(
                action_button(
                    ("midi-scene", i),
                    format!("{:02}  {}", i + 1, cc_text(target, r)),
                    if selected { GOLD } else { LILAC },
                    Action::Midi(MidiCommand::Target(target)),
                    scene.is_some(),
                    cx,
                )
                .flex_1()
                .px_1()
                .when(selected, |s| s.bg(rgb(WARM))),
            );
        }
        panel(short)
            .child(
                self.midi_dropdown(Choice::MidiPedal, entries, active, cx)
                    .w_full()
                    .flex_shrink_0(),
            )
            .child(list)
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(
                        Icon::Double,
                        r.text("Scene switches", "场景脚踏开关"),
                        LILAC,
                    ))
                    .child(
                        button(
                            "midi-scenes",
                            ui::shortcut(r.text("Scenes", "场景"), "V"),
                            LILAC,
                            Action::Stage(crate::rig::Cue::Scenes),
                            cx,
                        )
                        .h(px(26.)),
                    ),
            )
            .child(scenes)
    }

    fn midi_mapping(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let Some(target) = r.midi_target() else {
            return panel(short).items_center().justify_center().child(label(
                r.text("Select an effect or scene.", "请选择效果器或场景。"),
                14.,
                DIM,
            ));
        };
        let learning = r.midi.controller.learn == Some(target);
        let name = match target {
            Binding::Parameter { slot, parameter } => slot.pedal(board).unwrap().kind.parameters()
                [parameter]
                .name
                .to_owned(),
            Binding::Switch(_) => r.text("Effect switch", "效果器开关").into(),
            Binding::Scene(i) => format!("{} {:02}", r.text("Scene", "场景"), i + 1),
        };
        let assigned = target.number(board).is_some();
        let title = if learning {
            ui::shortcut(r.text("Cancel", "取消学习"), "Esc")
        } else {
            ui::shortcut(r.text("MIDI Learn", "学习控制器"), "Z")
        };
        let mut detail = panel(short)
            .justify_between()
            .child(
                row()
                    .justify_between()
                    .child(ui::heading(Icon::Sliders, name, BLUE))
                    .child(mono(cc_text(target, r), 18., GOLD)),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        action_button(
                            "learn",
                            title,
                            if learning { GOLD } else { MINT },
                            Action::Midi(MidiCommand::Learn),
                            r.midi.connected().is_some(),
                            cx,
                        )
                        .flex_1()
                        .px_1()
                        .when(learning, |s| s.bg(rgb(WARM))),
                    )
                    .child(
                        ui::button(
                            "assign-cc",
                            r.text("Set CC…", "设置 CC…"),
                            BLUE,
                            true,
                            cx.listener(move |s, _, w, cx| {
                                s.open_prompt(Form::MidiCc(target), w, cx)
                            }),
                        )
                        .flex_1()
                        .px_1(),
                    )
                    .child(
                        action_button(
                            "unbind",
                            r.text("Unassign", "解除映射"),
                            RED,
                            Action::Midi(MidiCommand::Assign(target, None)),
                            assigned,
                            cx,
                        )
                        .flex_1()
                        .px_1(),
                    ),
            )
            .child(
                label(
                    if learning {
                        r.text(
                            "Move a controller or press a footswitch…",
                            "请移动控制器或踩下脚踏开关…",
                        )
                    } else if r.midi.connected().is_none() {
                        r.text(
                            "Set a CC manually or connect an input to learn.",
                            "可手动设置 CC，或连接输入后学习。",
                        )
                    } else {
                        r.text(
                            "Save the preset to keep these assignments.",
                            "保存预设即可保留映射。",
                        )
                    },
                    12.,
                    if learning { GOLD } else { DIM },
                )
                .truncate(),
            )
            .child(div().h(px(1.)).bg(rgb(EDGE)));
        if let Binding::Parameter { slot, parameter } = target {
            let fx = slot.pedal(board).unwrap();
            let spec = fx.kind.parameters()[parameter];
            let value = fx.values[parameter];
            let range = fx.expression[parameter].unwrap_or([spec.min, spec.max]);
            let display = |v: i16| {
                if fx.kind.off_value(parameter) == Some(v) {
                    return "OFF".to_owned();
                }
                fx.kind
                    .choices(parameter)
                    .get(v as usize)
                    .map(|name| name.to_string())
                    .unwrap_or_else(|| format!("{v} {}", spec.unit))
            };
            detail = detail
                .child(
                    ui::slider(("cc-value", parameter))
                        .label(r.text("Current value", "当前值"))
                        .value(value)
                        .display(display(value))
                        .range(spec.min..=spec.max)
                        .step(spec.step)
                        .default_value(spec.default)
                        .accent(BLUE)
                        .on_change(cx.listener(move |s, &v, _, cx| {
                            s.apply(Action::SetValue(parameter, v), cx)
                        }))
                        .on_gesture(cx.listener(move |s, &on, _, cx| {
                            s.apply(Action::Gesture(parameter, on), cx)
                        })),
                )
                .child(
                    row().gap_2().children(
                        [
                            (ExpressionEnd::Heel, r.text("Heel", "跟端")),
                            (ExpressionEnd::Toe, r.text("Toe", "趾端")),
                        ]
                        .into_iter()
                        .enumerate()
                        .map(|(i, (end, title))| {
                            action_button(
                                ("capture", i),
                                format!("{title}   {}", display(range[i])),
                                LILAC,
                                Action::Midi(MidiCommand::Capture(end)),
                                assigned,
                                cx,
                            )
                            .flex_1()
                            .px_1()
                        }),
                    ),
                )
                .child(
                    label(
                        r.text(
                            "Move the slider, then click Heel or Toe to store it.",
                            "移动滑块，点击跟端或趾端保存当前位置。",
                        ),
                        12.,
                        DIM,
                    )
                    .truncate(),
                );
        } else {
            let (left, right) = if matches!(target, Binding::Switch(_)) {
                (r.text("Bypass", "旁通"), r.text("Enable", "启用"))
            } else {
                (r.text("Release", "松开"), r.text("Recall", "调用"))
            };
            detail = detail
                .child(
                    row()
                        .gap_2()
                        .children(
                            [("0 – 63", left), ("64 – 127", right)].map(|(range, title)| {
                                col()
                                    .flex_1()
                                    .items_center()
                                    .gap_2()
                                    .p_4()
                                    .rounded_lg()
                                    .bg(rgb(RECESSED))
                                    .child(mono(range, 15., LILAC))
                                    .child(strong(title, 14., FG))
                            }),
                        ),
                )
                .child(label(
                    r.text(
                        "Explicit mappings take priority over MIDI shortcuts.",
                        "自定义映射优先于 MIDI 快捷操作。",
                    ),
                    12.,
                    DIM,
                ));
        }
        detail
    }

    pub(super) fn midi_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let binding = |cc, en, zh| {
            row()
                .gap_1p5()
                .child(mono(format!("CC {cc}"), 12., SILVER))
                .child(label(r.text(en, zh), 12., DIM))
        };
        col()
            .mx_5()
            .mb_4()
            .flex_1()
            .min_h_0()
            .gap_3()
            .child(self.midi_header(cx))
            .child(
                row()
                    .flex_1()
                    .min_h_0()
                    .gap_3()
                    .child(self.midi_targets(short, cx))
                    .child(self.midi_mapping(short, cx)),
            )
            .child(
                row()
                    .gap_3()
                    .child(strong(r.text("Looper", "循环页"), 12., DIM))
                    .child(binding(90, "Record", "录制"))
                    .child(binding(91, "Stop", "停止"))
                    .child(binding(92, "Undo", "撤销"))
                    .child(strong(r.text("Setlist", "曲目页"), 12., DIM).ml_3())
                    .child(binding(93, "Previous", "上一首"))
                    .child(binding(94, "Next", "下一首")),
            )
    }
}
