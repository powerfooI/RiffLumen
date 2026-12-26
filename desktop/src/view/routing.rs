//! Preview split and merge placement in the draft. Structural edits are
//! prepared once, when Apply is pressed, rather than on every pointer event.
use super::*;
use rifflumen::{
    editor::{Bus, Change, RouteControl},
    preset::{Pedal, Preset},
};
use RouteControl::*;

fn chain_text(chain: &[Pedal]) -> String {
    if chain.is_empty() {
        return "—".into();
    }
    chain
        .iter()
        .map(|p| {
            p.display_file()
                .and_then(|path| path.file_stem())
                .and_then(|name| name.to_str())
                .unwrap_or(p.kind.name())
        })
        .collect::<Vec<_>>()
        .join("  ›  ")
}

fn junction(split: bool) -> Div {
    let line = || div().h(px(2.)).flex_1().bg(rgb(WIRE));
    let fork = div()
        .h(px(46.))
        .w(px(13.))
        .border_color(rgb(WIRE))
        .border_t_2()
        .border_b_2()
        .when(split, |v| v.border_l_2().rounded_l_md())
        .when(!split, |v| v.border_r_2().rounded_r_md());
    row().w(px(26.)).flex_shrink_0().map(|v| {
        if split {
            v.child(line()).child(fork)
        } else {
            v.child(fork).child(line())
        }
    })
}

fn band(text: String, name: &str, tint: u32, share: u8) -> Div {
    row()
        .px_3()
        .gap_2()
        .h(px(36.))
        .rounded_md()
        .bg(rgb(TILE))
        .child(mono(name.to_owned(), 12., tint))
        .child(
            ui::name(text, 13., FG)
                .flex_1()
                .font_weight(gpui::FontWeight::SEMIBOLD),
        )
        .child(mono(format!("{share}%"), 12., tint))
}

impl Studio {
    fn routing_diagram(&self, b: &Preset, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let n = b.shared_slots();
        let active = !b.lanes[1].is_empty();
        let split = active && b.routing.hz > 0;
        let end = |title: &str, chain: &[Pedal], direct: &str| {
            let (caption, text) = if chain.is_empty() {
                (title.to_owned(), direct.to_owned())
            } else {
                (
                    format!("{}  |  {:02}", title, chain.len()),
                    chain_text(chain),
                )
            };
            col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .px_3()
                .justify_center()
                .h(px(62.))
                .rounded_md()
                .bg(rgb(SURFACE))
                .child(mono(caption, 11., LILAC))
                .child(ui::name_block(text, 13., FG).font_weight(gpui::FontWeight::SEMIBOLD))
        };
        row()
            .bg(rgb(RECESSED))
            .rounded_lg()
            .px_4()
            .flex_1()
            .min_h(px(88.))
            .child(end(
                if n == 0 {
                    "IN"
                } else {
                    r.text("IN › Shared", "IN › 共享")
                },
                &b.lanes[0][..n],
                r.text("Instrument input", "乐器输入"),
            ))
            .child(junction(true))
            .child(
                col()
                    .w(gpui::relative(0.48))
                    .gap(px(10.))
                    .child(band(
                        if !active && b.lanes[0].len() > n {
                            r.text("Current effects", "当前效果链").to_owned()
                        } else {
                            chain_text(&b.lanes[0][n..])
                        },
                        if split { "A   LP" } else { "A" },
                        MINT,
                        if active { 100 - b.blend } else { 100 },
                    ))
                    .map(|v| {
                        if active {
                            v.child(band(
                                chain_text(&b.lanes[1]),
                                if split { "B   HP" } else { "B" },
                                BLUE,
                                b.blend,
                            ))
                        } else {
                            v.child(
                                button(
                                    "add-b",
                                    Icon::Plus.before(
                                        r.text("Add an effect to path B", "给 B 路添加效果"),
                                    ),
                                    BLUE,
                                    Action::Add(1),
                                    cx,
                                )
                                .h(px(36.))
                                .w_full()
                                .bg(rgb(RECESSED))
                                .border_1()
                                .border_color(rgb(BLUE)),
                            )
                        }
                    }),
            )
            .child(junction(false))
            .child(end(
                "POST › OUT",
                &b.lanes[2],
                r.text("Direct output", "直接输出"),
            ))
    }

    fn route_field(
        &self,
        b: &Preset,
        control: RouteControl,
        color: u32,
        cx: &mut Context<Self>,
    ) -> Div {
        let r = &self.rig;
        let value = control.value(b);
        let spec = control.spec(b);
        let id = RouteControl::ALL
            .iter()
            .position(|v| *v == control)
            .unwrap();
        let (name, display) = match control {
            Shared => (
                r.text("Shared from A", "A 共享前段"),
                format!("{} / {}", value, spec.max),
            ),
            Crossover => (
                r.text("Crossover", "分频点"),
                if value == 0 {
                    r.text("Full", "全频").to_owned()
                } else {
                    format!("{value} Hz")
                },
            ),
            Blend => (r.text("B mix", "B 混合"), format!("{value}%")),
            Level(_) => (r.text("Level", "增益"), format!("{value:+} dB")),
            Pan(_) => (
                r.text("Pan", "声像"),
                match value.cmp(&0) {
                    std::cmp::Ordering::Equal => "C".to_owned(),
                    std::cmp::Ordering::Less => format!("L {}", -value),
                    std::cmp::Ordering::Greater => format!("R {value}"),
                },
            ),
            Delay(_) => (
                r.text("Delay", "延时"),
                format!(
                    "{} smp ({:.2} ms)",
                    value,
                    value as f32 * 1000. / r.session.format().rate as f32
                ),
            ),
            Phase(_) => unreachable!(),
        };
        let mut field =
            ui::slider(("route-control", id))
                .label(name)
                .range(spec.min..=spec.max)
                .value(value)
                .default_value(spec.default)
                .display(display)
                .accent(color)
                .on_change(cx.listener(move |s, &n, _, cx| {
                    s.apply(Action::Draft(control, Change::Set(n)), cx)
                }))
                .on_edit(cx.listener(move |s, _, w, cx| {
                    s.open_prompt(overlays::Form::Route(control), w, cx)
                }));
        if control == Crossover && value == 0 {
            field = field.disabled(true);
        }
        col().flex_1().min_w_0().child(field)
    }

    fn return_panel(&self, b: &Preset, bus: Bus, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let tint = if bus == Bus::A { MINT } else { BLUE };
        let index = bus as usize;
        let phase = Phase(bus);
        col()
            .flex_1()
            .min_w_0()
            .h_full()
            .justify_between()
            .rounded_lg()
            .bg(rgb(SURFACE))
            .p(px(if short { 12. } else { 18. }))
            .border_1()
            .border_color(rgb(EDGE))
            .child(
                row()
                    .justify_between()
                    .child(strong(
                        format!("{}   {}", LANES[index], r.text("Return", "返回")),
                        15.,
                        tint,
                    ))
                    .child(
                        row()
                            .gap_2()
                            .child(label(r.text("Invert polarity", "反转极性"), 12., DIM))
                            .child(ui::switch(
                                ("phase", index),
                                phase.value(b) != 0,
                                tint,
                                cx.listener(move |s, &on: &bool, _, cx| {
                                    s.apply(Action::Draft(phase, Change::Set(on.into())), cx)
                                }),
                            )),
                    ),
            )
            .children(
                [Level(bus), Pan(bus), Delay(bus)]
                    .map(|control| row().child(self.route_field(b, control, tint, cx))),
            )
    }

    pub(super) fn route_page(&self, short: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let Some(b) = r.draft.as_ref() else {
            return col();
        };
        let active = !b.lanes[1].is_empty();
        let changed = b != r.session.board() && active && !r.loading();
        let split = b.routing.hz > 0;
        let gap = if short { 8. } else { 12. };
        let title = row()
            .gap_3()
            .child(ui::heading(
                Icon::Double,
                r.text("Parallel routing", "并联路由"),
                LILAC,
            ))
            .child(div().flex_1())
            .when(active, |v| {
                v.child(label(r.text("Move merge", "移动合流点"), 12., DIM))
                    .child(action_button(
                        "earlier",
                        Icon::Left,
                        LILAC,
                        Action::Merge(true),
                        b.lanes[0].len() > b.shared_slots(),
                        cx,
                    ))
                    .child(action_button(
                        "later",
                        Icon::Right,
                        LILAC,
                        Action::Merge(false),
                        !b.lanes[2].is_empty(),
                        cx,
                    ))
            })
            .child(button(
                "route-close",
                ui::shortcut(
                    if active {
                        r.text("Cancel", "取消")
                    } else {
                        r.text("Back", "返回")
                    },
                    "Esc",
                ),
                DIM,
                Action::Back,
                cx,
            ))
            .when(active, |v| {
                v.child(
                    action_button(
                        "apply-routing",
                        r.text("Apply", "应用"),
                        if changed { BG } else { DIM },
                        Action::ApplyRoute,
                        changed,
                        cx,
                    )
                    .when(changed, |v| v.bg(rgb(GOLD))),
                )
            });
        let mut panel = col()
            .mx_5()
            .mb_4()
            .min_h_0()
            .flex_1()
            .gap(px(gap))
            .child(title);
        if !active {
            return panel.child(
                ui::panel()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .px_5()
                    .gap_4()
                    .child(strong(
                        r.text("Mix two effect chains", "让两条效果链同时发声"),
                        18.,
                        FG,
                    ))
                    .child(label(
                        r.text(
                            "Only A is in use. Add an effect to B to mix the two paths before POST.",
                            "当前只使用 A 路。给 B 路添加效果后，两路会混合，再一起经过 POST。",
                        ),
                        14.,
                        DIM,
                    ))
                    .child(self.routing_diagram(b, cx).flex_none().w_full().h(px(134.)))
                    .child(label(
                        r.text(
                            "Try distortion on A and a clean amp on B. Use B mix to bring in the clean tone.",
                            "例如，A 路用失真，B 路用清音音箱。调高「B 混合」就能听到更多清音。",
                        ),
                        13.,
                        DIM,
                    )),
            );
        }
        panel = panel
            .child(self.routing_diagram(b, cx))
            .child(
                row()
                    .gap_5()
                    .bg(rgb(SURFACE))
                    .rounded_lg()
                    .px_4()
                    .h(px(if short { 74. } else { 90. }))
                    .flex_shrink_0()
                    .child(self.route_field(b, Shared, LILAC, cx))
                    .child(div().w(px(1.)).h(px(32.)).bg(rgb(EDGE)))
                    .child(ui::switch(
                        "split-mode",
                        split,
                        GOLD,
                        cx.listener(|s, &on: &bool, _, cx| {
                            s.apply(
                                Action::Draft(
                                    Crossover,
                                    if on { Change::Steps(1) } else { Change::Reset },
                                ),
                                cx,
                            )
                        }),
                    ))
                    .child(self.route_field(b, Crossover, GOLD, cx))
                    .child(div().w(px(1.)).h(px(32.)).bg(rgb(EDGE)))
                    .child(self.route_field(b, Blend, BLUE, cx)),
            )
            .child(
                row()
                    .gap(px(gap))
                    .h(px(if short { 208. } else { 248. }))
                    .flex_shrink_0()
                    .child(self.return_panel(b, Bus::A, short, cx))
                    .child(self.return_panel(b, Bus::B, short, cx)),
            )
            .child(label(
                if split {
                    r.text(
                        "A carries lows and B carries highs. Apply to hear the new routing.",
                        "低频进入 A，高频进入 B。点击应用后听取新路由。",
                    )
                } else {
                    r.text(
                        "B mix sets the balance between A and B. Click Apply to hear your changes.",
                        "用「B 混合」调节两路比例，数值越大，B 路占比越高。点击「应用」试听。",
                    )
                },
                12.,
                DIM,
            ));
        panel
    }
}
