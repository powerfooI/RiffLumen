//! Draggable microphone. Horizontal travel spans the cone radius. The floor
//! below the baffle represents distance, increasing toward the listener.
use crate::{
    drawing::{fade, Pen},
    theme::*,
};
use gpui::{
    canvas, div, prelude::*, rgb, App, Bounds, ElementId, MouseButton, MouseMoveEvent,
    MouseUpEvent, Pixels, Window,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
struct Layout {
    b: Bounds<Pixels>,
    start: f32,
    top: f32,
    radius: f32,
    depth: f32,
}
impl Layout {
    fn new(b: Bounds<Pixels>, cab: u8) -> Self {
        let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
        let radius = (w / if cab == 0 { 2.6 } else { 4.8 })
            .min(h / if cab == 2 { 6.9 } else { 3.8 })
            .max(1.);
        let start = w / 2. - if cab == 0 { 0. } else { 1.06 * radius };
        let top = h * 0.69;
        Self {
            b,
            start,
            top,
            radius,
            depth: (h - top - 22.).max(1.),
        }
    }
    fn values(self, p: gpui::Point<Pixels>) -> [u8; 2] {
        let d = p - self.b.origin;
        let x = ((f32::from(d.x) - self.start) / self.radius).clamp(0., 1.);
        let y = ((f32::from(d.y) - self.top) / self.depth).clamp(0., 1.);
        [(100. * x).round() as u8, (40. * y).round() as u8]
    }
}

pub fn speaker(
    id: impl Into<ElementId>,
    cab: u8,
    position: u8,
    cm: u8,
    tint: u32,
    change: impl Fn(&[u8; 2], &mut Window, &mut App) + 'static,
) -> impl IntoElement {
    let id = id.into();
    let area = Rc::new(Cell::new(Bounds::default()));
    let hit = area.clone();
    let change = Rc::new(change);
    let down = change.clone();
    let state = Rc::new(Cell::new(None));
    let start = state.clone();
    div()
        .id(id.clone())
        .size_full()
        .relative()
        .rounded_lg()
        .bg(rgb(RECESSED))
        .overflow_hidden()
        .on_mouse_down(MouseButton::Left, move |e, w, cx| {
            let layout = Layout::new(hit.get(), cab);
            let Some(active): Option<gpui::Entity<Cell<bool>>> = start.take() else {
                return;
            };
            active.read(cx).set(true);
            start.set(Some(active));
            down(&layout.values(e.position), w, cx);
            cx.stop_propagation();
        })
        .child(
            canvas(
                |_, _, _| (),
                move |b, _, w, cx| {
                    area.set(b);
                    let l = Layout::new(b, cab);
                    let active = w.use_keyed_state(id.clone(), cx, |_, _| Cell::new(false));
                    state.set(Some(active.clone()));
                    let moving = active.clone();
                    let mut pen = Pen {
                        w,
                        origin: b.origin,
                    };
                    let r = l.radius;
                    let cols = if cab == 0 { 1 } else { 2 };
                    let rows = if cab == 2 { 2 } else { 1 };
                    let width = cols as f32 * 2.12 * r;
                    let h = rows as f32 * 2.12 * r;
                    let left = l.start - 1.06 * r;
                    let top = l.top - h;
                    pen.rect(
                        [left - 6., top - 6., width + 12., h + 12.],
                        7.,
                        fade(0x646570, 0x31333b),
                    );
                    pen.rect([left - 3., top - 3., width + 6., h + 6.], 5., rgb(0x0c0e12));
                    for i in 0..cols {
                        for j in 0..rows {
                            let x = l.start + i as f32 * 2.12 * r;
                            let y = l.top - (1.06 + j as f32 * 2.12) * r;
                            for (s, a, b) in [
                                (1., 0x6a6964, 0x34343a),
                                (0.97, 0x16171a, 0x282b31),
                                (0.88, 0x08090b, 0x141518),
                                (0.84, 0x44464d, 0x28292d),
                                (0.76, 0x141518, 0x46484e),
                                (0.36, 0x090a0c, 0x222328),
                                (0.325, 0x50535b, 0x151619),
                            ] {
                                pen.disk(x, y, r * s, fade(a, b));
                            }
                            for a in 0..8 {
                                let (s, c) = (a as f32 * std::f32::consts::FRAC_PI_4).sin_cos();
                                pen.disk(x + c * r * 0.92, y + s * r * 0.92, r * 0.022, rgb(DIM));
                            }
                        }
                    }
                    let x = l.start + r * f32::from(position) / 100.;
                    let y = l.top + l.depth * f32::from(cm) / 40.;
                    let t = l.top - 1.06 * r;
                    pen.line([(x, t), (x, y)], 1.4, tint);
                    pen.disk(x, t, 5., rgb(tint));
                    pen.disk(x, t, 2., rgb(BG));
                    pen.rect([x - 6., y - 2., 12., 18.], 3., fade(0x84909c, 0x303740));
                    pen.rect([x - 8., y - 4., 16., 10.], 4., rgb(tint));
                    for j in [0., 3.] {
                        pen.line([(x - 6., y - 1. + j), (x + 6., y - 1. + j)], 1., BG);
                    }
                    pen.line([(x, y + 16.), (x, f32::from(b.size.height))], 2., SOFT);
                    pen.w
                        .on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if phase.capture() && moving.read(cx).get() {
                                if e.pressed_button == Some(MouseButton::Left) {
                                    change(&l.values(e.position), w, cx);
                                } else {
                                    moving.read(cx).set(false);
                                }
                            }
                        });
                    pen.w.on_mouse_event(move |e: &MouseUpEvent, phase, _, cx| {
                        if phase.capture() && e.button == MouseButton::Left {
                            active.read(cx).set(false);
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
}
