use crate::{
    col,
    drawing::{fade, Pen},
    mono, row, strong,
    theme::*,
};
use gpui::{
    canvas, div, prelude::*, px, rgb, App, ClickEvent, Div, ElementId, SharedString, Stateful,
    Window,
};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PedalShape {
    Amp,
    Cabinet,
    Expression,
    Stomp,
}

pub fn pedal_icon(shape: PedalShape, tint: u32, enabled: bool) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            let color = if enabled { tint } else { 0x6c7380 };
            let dark = 0x101318;
            let rim = 0x505662;
            match shape {
                PedalShape::Amp => {
                    p.rect([13., 4., 38., 10.], 3., rgb(0x080a0d));
                    p.rect([16., 6., 32., 7.], 2., rgb(0x31323a));
                    p.rect([0., 10., 64., 40.], 5., rgb(0x08090c));
                    p.rect([1., 10., 62., 37.], 4., fade(0x4c4d50, 0x17181d));
                    p.rect([4., 13., 56., 31.], 3., rgb(dark));
                    for i in 0..8 {
                        p.rect([7., 15. + i as f32 * 2., 50., 1.], 0., rgb(0x2e3035));
                    }
                    p.line(
                        [
                            (21., 26.),
                            (25., 20.),
                            (27., 25.),
                            (33., 19.),
                            (34., 24.),
                            (43., 21.),
                        ],
                        1.7,
                        0xffebc7,
                    );
                    p.rect([5., 33., 54., 10.], 1., rgb(color));
                    for i in 0..6 {
                        let x = 17. + i as f32 * 7.;
                        p.disk(x, 38., 2.4, rgb(dark));
                        p.disk(x, 37., 0.7, rgb(0xefdfa9));
                    }
                    p.disk(10., 38., 2., rgb(0x912b20));
                }
                PedalShape::Cabinet => {
                    p.rect([7., 1., 50., 51.], 4., rgb(0x080b0e));
                    p.rect([8., 1., 48., 49.], 4., fade(0x796852, 0x453a32));
                    p.rect([11., 4., 42., 43.], 2., rgb(dark));
                    for x in [22., 42.] {
                        for y in [15., 35.] {
                            p.disk(x, y, 9.2, rgb(rim));
                            p.disk(x, y, 8.1, rgb(0x191b1e));
                            p.disk(x, y, 6.7, fade(0x121419, 0x44464b));
                            p.disk(x, y, 3., rgb(0x16181a));
                        }
                    }
                    p.rect([25., 23., 14., 5.], 1., rgb(color));
                }
                PedalShape::Expression => {
                    p.rect([14., 2., 36., 50.], 4., rgb(dark));
                    p.rect([15., 1., 34., 48.], 4., fade(color, 0x383d46));
                    p.rect([18., 3., 28., 41.], 3., rgb(0x17191e));
                    for i in 0..10 {
                        p.rect([21., 6. + i as f32 * 3.7, 22., 1.5], 0.5, rgb(rim));
                    }
                    p.rect([26., 46., 12., 1.5], 0.8, rgb(color));
                }
                PedalShape::Stomp => {
                    p.rect([12., 3., 40., 50.], 5., rgb(0x090b10));
                    p.rect([12., 1., 40., 49.], 4., fade(color, 0x474c53));
                    p.rect([13., 1., 38., 46.], 3., rgb(color));
                    p.rect([16., 5., 32., 13.], 2., rgb(0x22242a));
                    for i in 0..3 {
                        let x = 21. + 11. * i as f32;
                        p.disk(x, 11.5, 4., rgb(0x07090e));
                        p.disk(x, 11., 3.5, fade(0xa1a4a9, 0x333840));
                        p.line([(x, 11.), (x - 1. + i as f32, 8.)], 1., 0xffffff);
                    }
                    p.disk(32., 23., 2., rgb(dark));
                    if enabled {
                        p.disk(32., 23., 1.25, rgb(0xf0fff4));
                    }
                    p.rect([17., 28., 30., 15.], 2., rgb(0x25282e));
                    p.disk(32., 35.5, 6., rgb(0x11141a));
                    p.disk(32., 35., 5., fade(0xfefefe, 0x606771));
                    p.disk(32., 35., 3.4, fade(0x8c929a, 0xf3f3ef));
                }
            }
        },
    )
    .w(px(64.))
    .h(px(54.))
}

/// A tile has an independent enable light. Selection and drag destinations belong
/// to its owner, which may attach handlers to the returned element.
pub struct Pedal {
    pub title: SharedString,
    pub category: SharedString,
    pub shape: PedalShape,
    pub tint: u32,
    pub enabled: bool,
    pub selected: bool,
}

impl Pedal {
    pub fn tile(
        self,
        id: impl Into<ElementId>,
        compact: bool,
        narrow: bool,
        toggle: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Stateful<Div> {
        let Self {
            title,
            category,
            shape,
            tint,
            enabled,
            selected,
        } = self;
        col()
            .id(id)
            .relative()
            .w(px(if narrow { 89. } else { 113. }))
            .h(px(if compact { 49. } else { 92. }))
            .flex_shrink_0()
            .rounded_lg()
            .items_center()
            .justify_center()
            .gap_1()
            .border_1()
            .border_color(rgb(if selected { GOLD } else { EDGE }))
            .bg(rgb(if selected { SELECTED } else { RAISED }))
            .cursor_pointer()
            .hover(move |s| s.border_color(rgb(tint)))
            .when(compact, |s| {
                s.child(mono(category, 10., if enabled { tint } else { SOFT }))
            })
            .when(!compact, |s| {
                s.child(
                    div()
                        .when(!enabled, |s| s.opacity(0.43))
                        .child(pedal_icon(shape, tint, enabled)),
                )
            })
            .child(strong(
                title,
                if narrow { 11. } else { 12. },
                if selected {
                    GOLD
                } else if enabled {
                    FG
                } else {
                    SOFT
                },
            ))
            .child(
                row()
                    .id("led")
                    .absolute()
                    .top_0()
                    .right_0()
                    .size(px(22.))
                    .justify_center()
                    .cursor_pointer()
                    .child(div().size(px(7.)).rounded_full().bg(rgb(if enabled {
                        tint
                    } else {
                        0x505660
                    })))
                    .on_click(move |e, w, cx| {
                        cx.stop_propagation();
                        toggle(e, w, cx)
                    }),
            )
    }
}
