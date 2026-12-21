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
            p.file
                .as_ref()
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

fn band(chain: &[Pedal], name: &str, tint: u32, share: u8) -> Div {
    row()
        .px_3()
        .gap_2()
        .h(px(36.))
        .rounded_md()
        .bg(rgb(TILE))
        .child(mono(name.to_owned(), 12., tint))
        .child(
            strong(chain_text(chain), 13., FG)
                .flex_1()
                .min_w_0()
                .truncate(),
        )
        .child(mono(format!("{share}%"), 12., tint))
}

impl Studio {
    fn routing_diagram(&self, b: &Preset) -> Div {
        let r = &self.rig;
        let n = b.shared_slots();
        let split = b.routing.hz > 0;
        let end = |title: &str, chain: &[Pedal]| {
            col()
                .flex_1()
                .min_w_0()
                .gap_1()
                .px_3()
                .justify_center()
                .h(px(62.))
                .rounded_md()
                .bg(rgb(SURFACE))
                .child(mono(
                    format!("{}  ·  {:02}", title, chain.len()),
                    11.,
                    LILAC,
                ))
                .child(strong(chain_text(chain), 13., FG).truncate())
        };
        row()
            .bg(rgb(RECESSED))
            .rounded_lg()
            .px_4()
            .flex_1()
            .min_h(px(88.))
            .child(end(r.text("IN › Shared", "IN › 共享"), &b.lanes[0][..n]))
            .child(junction(true))
            .child(
                col()
                    .w(gpui::relative(0.48))
                    .gap(px(10.))
                    .child(band(
                        &b.lanes[0][n..],
                        if split { "A   LP" } else { "A" },
                        MINT,
                        100 - b.blend,
                    ))
                    .child(band(
                        &b.lanes[1],
                        if split { "B   HP" } else { "B" },
                        BLUE,
                        b.blend,
                    )),
            )
            .child(junction(false))
            .child(end("POST › OUT", &b.lanes[2]))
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
                    "{} smp   ·   {:.2} ms",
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
            .child(strong(r.text("Parallel routing", "并联路由"), 18., FG))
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
                r.text("Esc   Cancel", "Esc   取消"),
                DIM,
                Action::Back,
                cx,
            ))
            .child(
                action_button(
                    "apply-routing",
                    r.text("Apply", "应用"),
                    if changed { BG } else { DIM },
                    Action::ApplyRoute,
                    changed,
                    cx,
                )
                .when(changed, |v| v.bg(rgb(GOLD))),
            );
        let mut panel = col()
            .mx_5()
            .mb_4()
            .min_h_0()
            .flex_1()
            .gap(px(gap))
            .child(title);
        if !active {
            return panel.child(
                col()
                    .flex_1()
                    .items_center()
                    .justify_center()
                    .rounded_xl()
                    .bg(rgb(SURFACE))
                    .gap_4()
                    .child(strong(
                        r.text("Path B is empty", "B 路尚未添加效果器"),
                        18.,
                        FG,
                    ))
                    .child(label(
                        r.text(
                            "Add a pedal to B to split the signal before POST.",
                            "为 B 路添加一个效果器即可启用并联路由。",
                        ),
                        14.,
                        DIM,
                    ))
                    .child(button(
                        "add-b",
                        Icon::Plus.before(r.text("Add to B", "添加到 B 路")),
                        BLUE,
                        Action::Add(1),
                        cx,
                    )),
            );
        }
        panel = panel
            .child(self.routing_diagram(b))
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
                        "Both paths receive the full signal. Apply to hear the new routing.",
                        "两路均接收全频信号。点击应用后听取新路由。",
                    )
                },
                12.,
                DIM,
            ));
        panel
    }
}
