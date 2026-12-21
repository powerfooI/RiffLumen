use super::*;
use rifflumen_ui::{pedal_icon, Pedal};

#[derive(Clone, Copy)]
enum Drag {
    Pedal(Slot, Kind),
    New(Kind),
}
impl Drag {
    fn place(self, at: Slot) -> Action {
        match self {
            Self::Pedal(from, _) => Action::Move(from, at),
            Self::New(k) => Action::Insert(k, at),
        }
    }
}
impl Render for Drag {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        let (Self::Pedal(_, k) | Self::New(k)) = *self;
        col()
            .p_2()
            .rounded_lg()
            .bg(rgb(TILE))
            .items_center()
            .child(pedal_icon(art::shape(k), art::family(k).1, true))
            .child(strong(k.name(), 12., FG))
    }
}
fn destination(item: Stateful<Div>, at: Slot, cx: &mut Context<Studio>) -> Stateful<Div> {
    item.drag_over::<Drag>(|s, _, _, _| s.bg(rgb(WARM)).border_color(rgb(GOLD)))
        .on_drop(cx.listener(move |s, drag: &Drag, _, cx| s.apply(drag.place(at), cx)))
}
fn gap(at: Slot, narrow: bool, page: Page, cx: &mut Context<Studio>) -> Stateful<Div> {
    let target = matches!(page, Page::Asset(slot, false) if slot == at);
    row()
        .id(("gap", at.lane * 64 + at.index))
        .w(px(if narrow { 8. } else { 17. }))
        .flex_shrink_0()
        .h(px(45.))
        .rounded_sm()
        .justify_center()
        .when(target, |gap| {
            gap.child(div().w(px(3.)).h_full().rounded_full().bg(rgb(GOLD)))
        })
        .when(!target, |gap| {
            gap.child(div().w_full().h(px(2.)).bg(rgb(WIRE)))
        })
        .drag_over::<Drag>(|s, _, _, _| s.bg(rgb(GOLD)))
        .on_drop(cx.listener(move |s, drag: &Drag, _, cx| s.apply(drag.place(at), cx)))
}
impl Studio {
    fn effect_slot(
        &self,
        slot: Slot,
        pedal: &rifflumen::preset::Pedal,
        short: bool,
        narrow: bool,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let r = &self.rig;
        let key = slot.lane * 64 + slot.index;
        let chosen = matches!(r.page,Page::Asset(target,true) if target==slot)
            || r.selected == Some(slot) && matches!(r.page, Page::Parameters | Page::Replace(_));
        let k = pedal.kind;
        let (category, color) = art::family(k);
        let tile = Pedal {
            title: k.name().into(),
            category: category.into(),
            shape: art::shape(k),
            tint: color,
            enabled: pedal.enabled,
            selected: chosen,
        }
        .tile(
            ("effect", key),
            short,
            narrow,
            cx.listener(move |s, _, _, cx| s.apply(Action::Toggle(slot), cx)),
        )
        .on_click(cx.listener(move |s, _, _, cx| s.apply(Action::Select(slot), cx)))
        .on_mouse_down(
            gpui::MouseButton::Right,
            cx.listener(move |s, e: &gpui::MouseDownEvent, _, cx| {
                cx.stop_propagation();
                s.effect_menu(slot, e.position, cx)
            }),
        )
        .when(self.show_hints(), |s| {
            s.tooltip(ui::tooltip(
                r.text("Right-click for effect actions", "右键打开效果器菜单"),
            ))
        })
        .on_drag(Drag::Pedal(slot, k), |info, _, _, cx| cx.new(|_| *info));
        destination(tile, slot, cx)
    }

    fn path(&self, lane: usize, short: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let chain = &r.session.board().lanes[lane];
        let accent = [MINT, BLUE, LILAC][lane];
        let mut list = row()
            .id(("chain", lane))
            .min_w_0()
            .flex_1()
            .overflow_x_scroll();
        for (index, pedal) in chain.iter().enumerate() {
            let slot = Slot { lane, index };
            list = list
                .child(gap(slot, narrow, r.page, cx))
                .child(self.effect_slot(slot, pedal, short, narrow, cx));
        }
        let at = Slot {
            lane,
            index: chain.len(),
        };
        let empty = chain.is_empty();
        let add = row()
            .id(("add", lane))
            .h(px(43.))
            .flex_shrink_0()
            .px_3()
            .gap_2()
            .justify_center()
            .cursor_pointer()
            .rounded_lg()
            .border_1()
            .border_color(rgb(if r.page == Page::Add(lane) {
                GOLD
            } else {
                EDGE
            }))
            .bg(rgb(if r.page == Page::Add(lane) {
                WARM
            } else {
                SURFACE
            }))
            .hover(|s| s.border_color(rgb(accent)))
            .child(Icon::Plus.draw(if empty { accent } else { DIM }))
            .when(empty, |s| {
                s.child(label(r.text("Add effect", "添加效果"), 13., DIM))
            })
            .on_click(cx.listener(move |s, _, _, cx| s.apply(Action::Add(lane), cx)));
        list = list
            .child(gap(at, narrow, r.page, cx))
            .child(destination(add, at, cx))
            .child(div().min_w(px(14.)).flex_1().h(px(1.)).bg(rgb(EDGE)));
        row()
            .w_full()
            .min_h(px(if short { 55. } else { 98. }))
            .flex_1()
            .child(
                row()
                    .w(px(48.))
                    .h(px(26.))
                    .rounded_md()
                    .justify_center()
                    .bg(rgb(TILE))
                    .child(mono(LANES[lane], 12., accent)),
            )
            .child(list)
            .child(Icon::Right.draw(SOFT))
    }

    pub(super) fn board(&self, short: bool, narrow: bool, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let board = r.session.board();
        let parallel = !board.lanes[1].is_empty();
        col()
            .flex_1()
            .min_h_0()
            .mx_5()
            .pb_1()
            .child(
                row()
                    .justify_between()
                    .h(px(27.))
                    .mb_1()
                    .child(
                        row()
                            .gap_3()
                            .child(strong(r.text("Signal chain", "信号链"), 14., DIM))
                            .child(
                                button(
                                    "routing",
                                    r.text("W   Routing", "W   路由"),
                                    BLUE,
                                    Action::Routing,
                                    cx,
                                )
                                .h(px(25.)),
                            )
                            .child(mono(format!("{:02} FX", board.pedals().count()), 11., SOFT)),
                    )
                    .when(!parallel, |s| {
                        s.child(label(
                            r.text(
                                "Drag to reorder  ·  Right-click for actions",
                                "拖动调整顺序  ·  点击指示灯旁通  ·  右键更多操作",
                            ),
                            12.,
                            SOFT,
                        ))
                    })
                    .when(parallel, |s| {
                        s.child(
                            row()
                                .gap_2()
                                .child(
                                    button("minus_b", Icon::Minus, BLUE, Action::Blend(-5), cx)
                                        .h(px(23.)),
                                )
                                .child(mono(
                                    format!("A {}%   B {}%", 100 - board.blend, board.blend),
                                    12.,
                                    BLUE,
                                ))
                                .child(
                                    button("plus_b", Icon::Plus, BLUE, Action::Blend(5), cx)
                                        .h(px(23.)),
                                ),
                        )
                    }),
            )
            .child(
                col()
                    .id("tracks")
                    .min_h_0()
                    .overflow_y_scroll()
                    .flex_1()
                    .px_4()
                    .rounded_xl()
                    .bg(rgb(RECESSED))
                    .border_1()
                    .border_color(rgb(EDGE))
                    .child(self.path(0, short, narrow, cx))
                    .child(div().h(px(1.)).bg(rgb(DIVIDER)))
                    .child(self.path(1, short, narrow, cx))
                    .child(div().h(px(1.)).bg(rgb(DIVIDER)))
                    .child(self.path(2, short, narrow, cx)),
            )
    }

    pub(super) fn palette(&self, lane: usize, cx: &mut Context<Self>) -> Div {
        let r = &self.rig;
        let at = Slot {
            lane,
            index: r.session.board().lanes[lane].len(),
        };
        let replace = if let Page::Replace(slot) = r.page {
            Some(slot)
        } else {
            None
        };
        let mut choices = row()
            .id("choices")
            .items_start()
            .flex_wrap()
            .overflow_y_scroll()
            .min_h_0()
            .gap(px(5.));
        for (i, &kind) in Kind::ALL.iter().enumerate() {
            let (family, color) = art::family(kind);
            let action =
                replace.map_or(Action::Insert(kind, at), |slot| Action::Replace(kind, slot));
            choices = choices.child(
                row()
                    .id(("new", i))
                    .px_2()
                    .gap_2()
                    .h(px(27.))
                    .rounded_md()
                    .bg(rgb(TILE))
                    .cursor_pointer()
                    .hover(|s| s.bg(rgb(EDGE)))
                    .child(mono(family, 11., color))
                    .child(strong(kind.name(), 13., FG))
                    .on_click(cx.listener(move |s, _, _, cx| s.apply(action, cx)))
                    .when(replace.is_none(), |s| {
                        s.on_drag(Drag::New(kind), |d, _, _, cx| cx.new(|_| *d))
                    }),
            );
        }
        col()
            .size_full()
            .px_5()
            .pb_3()
            .child(
                row()
                    .h(px(51.))
                    .flex_shrink_0()
                    .gap_4()
                    .child(strong(
                        format!(
                            "{}   /   {}",
                            LANES[lane],
                            if let Some(fx) = replace.and_then(|s| s.pedal(r.session.board())) {
                                format!("{} {}", r.text("Replace", "替换"), fx.kind.name())
                            } else {
                                r.text("Effect bank", "效果器库").to_owned()
                            }
                        ),
                        16.,
                        FG,
                    ))
                    .child(label(
                        if replace.is_some() {
                            r.text(
                                "Choose a new effect for this slot",
                                "选择一个新效果器替换当前模块",
                            )
                        } else {
                            r.text(
                                "Click to append or drag onto the chain",
                                "点击添加至末尾，或拖到链中指定位置",
                            )
                        },
                        13.,
                        DIM,
                    ))
                    .child(div().flex_1())
                    .child(button(
                        "back",
                        Icon::Close.before("Esc"),
                        DIM,
                        Action::Back,
                        cx,
                    )),
            )
            .child(choices)
    }
}
