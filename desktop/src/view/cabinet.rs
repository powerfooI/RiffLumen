use super::*;
use crate::rig::{Action::Cabinet as Cab, CabCommand as C, CabDraft};

impl Studio {
    pub(super) fn cabinet_page(&self, d: &CabDraft, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let mix = &d.mix;
        let mut cards = row().gap_3().flex_1().min_h_0();
        for (i, m) in mix.mics.iter().enumerate() {
            let color = [MINT, LILAC][i];
            let name = m
                .file
                .as_ref()
                .and_then(|p| p.file_name())
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_else(|| r.text("Choose from library", "从左侧资源库选择").into());
            let mut card = col()
                .flex_1()
                .min_w_0()
                .h_full()
                .bg(rgb(SURFACE))
                .rounded_xl()
                .border_1()
                .border_color(rgb(if i == d.selected { color } else { EDGE }))
                .p_3()
                .justify_between()
                .child(
                    row()
                        .gap_2()
                        .child(strong(["IR A", "IR B"][i], 16., color))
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
                        .child(strong(name, 13., FG).flex_1().min_w_0().truncate()),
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
                    .child(strong(r.text("Dual IR", "双 IR 箱体"), 19., FG))
                    .child(mono(format!("{} Hz", r.session.format().rate), 12., DIM))
                    .child(div().flex_1())
                    .child(ui::button(
                        "cab-import",
                        r.text("Import…", "导入文件…"),
                        FG,
                        !r.loading(),
                        cx.listener(|s, _, _, cx| s.import_asset(cx)),
                    ))
                    .child(button(
                        "cab-close",
                        Icon::Left.before(r.text("Back", "返回")),
                        DIM,
                        Cab(C::Close),
                        cx,
                    )),
            )
            .child(cards)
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
                            r.text(
                                "Select A or B, then choose an IR in the library.",
                                "选中 A 或 B，再从左侧选择 IR。",
                            ),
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
