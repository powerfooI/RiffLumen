use super::*;
use crate::rig::{Action::Cabinet as Cab, CabCommand as C, CabDraft};

impl Studio {
    pub(super) fn cabinet_page(&self, d: &CabDraft, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mix = &d.mix;
        let mut cards = row().gap_3().flex_1().min_h_0();
        for (i, m) in mix.mics.iter().enumerate() {
            let color = [MINT, LILAC][i];
            let name = if let Some(p) = m.model {
                format!(
                    "{}  |  {}  |  {} cm",
                    CABS[p.cabinet as usize], MICS[p.mic as usize], p.cm
                )
            } else {
                m.file
                    .as_ref()
                    .and_then(|p| p.file_name())
                    .map(|s| s.to_string_lossy().into_owned())
                    .unwrap_or_else(|| r.text("Choose from library", "从左侧资源库选择").into())
            };
            let mut card = ui::panel()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(rgb(if i == d.selected { RAISED } else { SURFACE }))
                .border_color(rgb(if i == d.selected { color } else { LINE }))
                .p_3()
                .justify_between()
                .child(
                    row()
                        .gap_2()
                        .child(ui::heading(Icon::Wave, ["IR A", "IR B"][i], color))
                        .child(div().flex_1())
                        .child(button(
                            ("mute-ir", i),
                            r.text("Mute", "静音"),
                            if m.mute { RED } else { DIM },
                            Cab(C::Mute(i)),
                            cx,
                        ))
                        .child(button(
                            ("solo-ir", i),
                            r.text("Solo", "独听"),
                            if mix.solo == Some(i) { GOLD } else { DIM },
                            Cab(C::Solo(i)),
                            cx,
                        ))
                        .child(button(
                            ("flip-ir", i),
                            "Ø",
                            if m.invert { GOLD } else { DIM },
                            Cab(C::Invert(i)),
                            cx,
                        )),
                )
                .child(
                    row()
                        .gap_2()
                        .child(button(
                            ("pick-ir", i),
                            if d.selected == i {
                                r.text("Selected", "已选中")
                            } else {
                                r.text("Select", "选择")
                            },
                            color,
                            Cab(C::Select(i)),
                            cx,
                        ))
                        .child(
                            ui::name(name.clone(), 13., FG)
                                .font_weight(gpui::FontWeight::SEMIBOLD)
                                .flex_1()
                                .id(("ir-title", i))
                                .when(self.show_hints(), |v| v.tooltip(ui::tooltip(name))),
                        ),
                );
            for (j, (name, value, range, unit)) in [
                (r.text("Level", "电平"), m.db, -48..=12, "dB"),
                (r.text("Pan", "声像"), m.pan, -100..=100, "%"),
                (
                    r.text("Delay", "延迟"),
                    m.delay,
                    0..=2048,
                    r.text("samples", "采样点"),
                ),
            ]
            .into_iter()
            .enumerate()
            {
                card = card.child(
                    ui::slider(("cab-control", i * 3 + j))
                        .label(name)
                        .value(value)
                        .default_value(0)
                        .range(range)
                        .display(format!("{value} {unit}"))
                        .accent(color)
                        .on_change(cx.listener(move |s, &v, _, cx| {
                            s.apply(
                                Cab(match j {
                                    0 => C::Level(i, v),
                                    1 => C::Pan(i, v),
                                    _ => C::Delay(i, v),
                                }),
                                cx,
                            )
                        })),
                );
            }
            cards = cards.child(card);
        }
        let live = r.session.is_monitoring() && !r.session.muted() && !r.session.bypassed();
        col()
            .flex_1()
            .min_h_0()
            .px_5()
            .pb_4()
            .gap(px(if short { 8. } else { 14. }))
            .child(
                row()
                    .gap_2()
                    .child(ui::heading(
                        Icon::Speaker,
                        r.text("Dual IR", "双 IR 箱体"),
                        GOLD,
                    ))
                    .child(mono(format!("{} Hz", r.session.format().rate), 12., DIM))
                    .child(div().flex_1())
                    .child(
                        ui::segments().children(
                            [r.text("Mixer", "混音"), r.text("Microphones", "麦克风")]
                                .into_iter()
                                .enumerate()
                                .map(|(index, title)| {
                                    let active = d.visual == (index == 1);
                                    ui::button(
                                        ("cabinet-tab", index),
                                        title,
                                        if active { GOLD } else { DIM },
                                        true,
                                        cx.listener(move |s, _, _, cx| {
                                            if !active {
                                                s.apply(Cab(C::Visual), cx)
                                            }
                                        }),
                                    )
                                    .h(px(27.))
                                    .bg(rgb(if active {
                                        EDGE
                                    } else {
                                        WELL
                                    }))
                                })
                                .collect::<Vec<_>>(),
                        ),
                    )
                    .child(ui::button(
                        "cab-import",
                        Icon::Folder.before(r.text("Import…", "导入文件…")),
                        FG,
                        !r.loading(),
                        cx.listener(|s, _, _, cx| s.import_asset(cx)),
                    ))
                    .child(button(
                        "cab-close",
                        Icon::Left.shortcut(r.text("Back", "返回"), "Esc"),
                        DIM,
                        Action::Back,
                        cx,
                    )),
            )
            .child(if d.visual {
                self.microphones(d, short, cx)
            } else {
                cards
            })
            .child(
                row()
                    .gap_4()
                    .child(button(
                        "align",
                        r.text("Align peaks", "峰值对齐"),
                        if mix.align { MINT } else { DIM },
                        Cab(C::Align),
                        cx,
                    ))
                    .child(
                        col().flex_1().child(
                            ui::slider("cab-blend")
                                .label(r.text("Blend", "混合比例"))
                                .value(mix.blend)
                                .range(0..=100)
                                .default_value(50)
                                .display(format!("A {}%   B {}%", 100 - mix.blend, mix.blend))
                                .accent(GOLD)
                                .on_change(
                                    cx.listener(|s, &v, _, cx| s.apply(Cab(C::Blend(v)), cx)),
                                ),
                        ),
                    ),
            )
            .child(
                row()
                    .gap_2()
                    .child(
                        label(
                            if d.visual {
                                r.text(
                                    "Drag the mic. Arrows select a fixed IR.",
                                    "拖动麦克风。左右箭头切换固定 IR。",
                                )
                            } else {
                                r.text(
                                    "Select A or B, then choose an IR in the library.",
                                    "选中 A 或 B，再从左侧选择 IR。",
                                )
                            },
                            12.,
                            DIM,
                        )
                        .flex_1()
                        .min_w_0()
                        .truncate(),
                    )
                    .child(button(
                        "export-ir",
                        r.text("Export WAV", "导出 WAV"),
                        BLUE,
                        Cab(C::Export),
                        cx,
                    ))
                    .child(action_button(
                        "cab-listen",
                        r.text("Audition", "试听"),
                        MINT,
                        Action::UseAsset(true),
                        live,
                        cx,
                    ))
                    .child(button(
                        "cab-apply",
                        r.text("Apply", "应用"),
                        GOLD,
                        Action::UseAsset(false),
                        cx,
                    )),
            )
    }
}

const CABS: [&str; 3] = ["1×12", "2×12", "4×12"];
const MICS: [&str; 4] = ["Dynamic", "Ribbon", "Condenser", "Room"];
impl Studio {
    fn microphones(&self, d: &CabDraft, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mic = &d.mix.mics[d.selected];
        let p = mic.model.unwrap_or_default();
        let color = [MINT, LILAC][d.selected];
        let mut types = ui::segments();
        for (i, label) in MICS.into_iter().enumerate() {
            let active = mic.model.is_some() && i == p.mic as usize;
            types = types.child(
                button(
                    ("mic-kind", i),
                    label,
                    if active { color } else { DIM },
                    Cab(C::Mic(i as u8)),
                    cx,
                )
                .h(px(27.))
                .flex_1()
                .px_1()
                .bg(rgb(if active { EDGE } else { WELL })),
            );
        }
        let mut boxes = ui::segments();
        for (i, label) in CABS.into_iter().enumerate() {
            let active = mic.model.is_some() && i == p.cabinet as usize;
            boxes = boxes.child(
                button(
                    ("driver", i),
                    label,
                    if active { color } else { DIM },
                    Cab(C::Model(i as u8)),
                    cx,
                )
                .h(px(27.))
                .flex_1()
                .px_1()
                .bg(rgb(if active { EDGE } else { WELL })),
            );
        }
        let mut knobs = col()
            .flex_1()
            .justify_between()
            .min_w_0()
            .h_full()
            .child(
                row()
                    .gap_1()
                    .child(button(
                        "mic-a",
                        "IR A",
                        if d.selected == 0 { MINT } else { DIM },
                        Cab(C::Select(0)),
                        cx,
                    ))
                    .child(button(
                        "mic-b",
                        "IR B",
                        if d.selected == 1 { LILAC } else { DIM },
                        Cab(C::Select(1)),
                        cx,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        "prev-wav",
                        Icon::Left,
                        FG,
                        Cab(C::FileStep(false)),
                        cx,
                    ))
                    .child(button(
                        "next-wav",
                        Icon::Right,
                        FG,
                        Cab(C::FileStep(true)),
                        cx,
                    )),
            )
            .child(boxes)
            .child(types);
        if mic.model.is_some() {
            for (i, (title, v, max, unit)) in [
                (r.text("Center → edge", "中心 → 边缘"), p.position, 100, "%"),
                (r.text("Distance", "距离"), p.cm, 40, "cm"),
            ]
            .into_iter()
            .enumerate()
            {
                knobs = knobs.child(
                    ui::slider(("placement", i))
                        .label(title)
                        .range(0..=max)
                        .value(i16::from(v))
                        .display(format!("{v} {unit}"))
                        .accent(color)
                        .on_change(cx.listener(move |s, &v, _, cx| {
                            s.apply(
                                Cab(C::Place(if i == 0 {
                                    [v as u8, p.cm]
                                } else {
                                    [p.position, v as u8]
                                })),
                                cx,
                            )
                        })),
                );
            }
        } else {
            let name = mic
                .file
                .as_ref()
                .and_then(|s| s.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| r.text("Choose a cabinet", "请选择箱体").into());
            knobs = knobs.child(ui::name(name, 14., color)).child(label(
                r.text(
                    "Choose a size to model mic placement.",
                    "选择箱体规格即可调整麦克风位置。",
                ),
                12.,
                DIM,
            ));
        }
        let preview = if mic.model.is_some() {
            ui::speaker(
                ("cabinet", d.selected),
                p.cabinet,
                p.position,
                p.cm,
                color,
                cx.listener(|s, &pos, _, cx| s.apply(Cab(C::Place(pos)), cx)),
            )
            .into_any_element()
        } else {
            col()
                .size_full()
                .items_center()
                .justify_center()
                .child(strong(r.text("Fixed IR", "固定脉冲响应"), 18., DIM))
                .into_any_element()
        };
        let plot = if d.curve.is_empty() {
            label(
                r.text(
                    "Set both sources or solo one for a response.",
                    "请设置两路声源，或独听一路以查看频响。",
                ),
                12.,
                DIM,
            )
            .into_any_element()
        } else {
            ui::Curve::new(
                "mix-plot",
                d.curve.iter().map(|db| 1. + db / 48.).collect(),
                vec![],
                0,
                |_, _, _| {},
            )
            .into_any_element()
        };
        col()
            .flex_1()
            .min_h_0()
            .gap_2()
            .child(
                row()
                    .gap_4()
                    .flex_1()
                    .min_h_0()
                    .child(div().h_full().flex_1().child(preview))
                    .child(knobs),
            )
            .child(
                row()
                    .gap_2()
                    .h(px(if short { 55. } else { 86. }))
                    .child(
                        col()
                            .child(mono("MIX", 11., GOLD))
                            .child(mono("20 Hz", 11., DIM)),
                    )
                    .child(plot)
                    .child(
                        col()
                            .child(mono("0 dB", 11., DIM))
                            .child(mono("20 kHz", 11., DIM)),
                    ),
            )
    }
}
