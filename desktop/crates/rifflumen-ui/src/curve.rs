//! Normalized curve editor. The client owns the data, scale and audio model.
//! Both axes run from zero to one with the origin at the bottom left.
use crate::{drawing::Pen, theme::*};
use gpui::{
    canvas, div, prelude::*, rgb, App, Bounds, ElementId, MouseButton, MouseMoveEvent, Pixels,
    Point, Window,
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy)]
pub struct Handle {
    pub x: f32,
    pub y: f32,
    pub color: u32,
}

#[derive(Clone, Copy)]
pub enum CurveEvent {
    Begin(usize),
    Move(usize, f32, f32),
    End,
}

const PAD: f32 = 8.;
#[derive(Clone, Copy)]
struct Plot {
    bounds: Bounds<Pixels>,
    width: f32,
    height: f32,
}

impl Plot {
    fn new(bounds: Bounds<Pixels>) -> Self {
        Self {
            bounds,
            width: (f32::from(bounds.size.width) - 2. * PAD).max(1.),
            height: (f32::from(bounds.size.height) - 2. * PAD).max(1.),
        }
    }
    fn xy(self, x: f32, y: f32) -> (f32, f32) {
        (
            PAD + self.width * x.clamp(0., 1.),
            PAD + self.height * (1. - y.clamp(0., 1.)),
        )
    }
    fn normalize(self, p: Point<Pixels>) -> (f32, f32) {
        let p = p - self.bounds.origin;
        (
            ((f32::from(p.x) - PAD) / self.width).clamp(0., 1.),
            (1. - (f32::from(p.y) - PAD) / self.height).clamp(0., 1.),
        )
    }
    fn hit(self, p: Point<Pixels>, handles: &[Handle], selected: usize) -> Option<usize> {
        let p = p - self.bounds.origin;
        let dist = |h: &Handle| {
            let (x, y) = self.xy(h.x, h.y);
            (f32::from(p.x) - x).hypot(f32::from(p.y) - y)
        };
        handles
            .iter()
            .enumerate()
            .filter(|(_, h)| dist(h) <= 12.)
            .min_by(|(i, a), (j, b)| {
                dist(a)
                    .total_cmp(&dist(b))
                    .then_with(|| (*i != selected).cmp(&(*j != selected)))
            })
            .map(|(i, _)| i)
    }
}

type Listener = Rc<dyn Fn(&CurveEvent, &mut Window, &mut App)>;

#[derive(IntoElement)]
pub struct Curve {
    id: ElementId,
    samples: Vec<f32>,
    handles: Vec<Handle>,
    selected: usize,
    listener: Listener,
    overlays: Vec<(u32, Vec<f32>)>,
}

impl Curve {
    pub fn overlay(mut self, color: u32, values: Vec<f32>) -> Self {
        self.overlays.push((color, values));
        self
    }
    pub fn new(
        id: impl Into<ElementId>,
        samples: Vec<f32>,
        handles: Vec<Handle>,
        selected: usize,
        listener: impl Fn(&CurveEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        Self {
            id: id.into(),
            samples,
            handles,
            selected,
            listener: Rc::new(listener),
            overlays: vec![],
        }
    }
}

impl RenderOnce for Curve {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let active =
            window.use_keyed_state(self.id.clone(), cx, |_, _| Cell::new(None::<(Plot, usize)>));
        let down = active.clone();
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let hit = bounds.clone();
        let begin = self.listener.clone();
        let handles = self.handles.clone();
        let selected = self.selected;
        div()
            .id(self.id)
            .relative()
            .w_full()
            .h_full()
            .min_h_0()
            .flex_1()
            .rounded_md()
            .bg(rgb(RECESSED))
            .on_mouse_down(MouseButton::Left, move |event, w, cx| {
                let plot = Plot::new(hit.get());
                if let Some(i) = plot.hit(event.position, &handles, selected) {
                    cx.stop_propagation();
                    down.read(cx).set(Some((plot, i)));
                    begin(&CurveEvent::Begin(i), w, cx);
                }
            })
            .child(
                canvas(
                    |_, _, _| (),
                    move |b, _, win, _| {
                        bounds.set(b);
                        let plot = Plot::new(b);
                        let mut pen = Pen {
                            w: win,
                            origin: b.origin,
                        };
                        for i in 0..=3 {
                            let x = i as f32 / 3.;
                            pen.line([plot.xy(x, 0.), plot.xy(x, 1.)], 1., EDGE);
                        }
                        for i in 0..=4 {
                            let y = i as f32 / 4.;
                            pen.line(
                                [plot.xy(0., y), plot.xy(1., y)],
                                1.,
                                if i == 2 { WIRE } else { EDGE },
                            );
                        }
                        for (color, data) in self.overlays {
                            if data.len() > 1 {
                                pen.line(
                                    data.iter().enumerate().map(|(i, &v)| {
                                        plot.xy(i as f32 / (data.len() - 1) as f32, v)
                                    }),
                                    1.,
                                    color,
                                );
                            }
                        }
                        let width = self.samples.len().saturating_sub(1).max(1) as f32;
                        pen.line(
                            self.samples
                                .iter()
                                .enumerate()
                                .map(|(i, &y)| plot.xy(i as f32 / width, y)),
                            2.,
                            GOLD,
                        );
                        for (i, h) in self.handles.iter().enumerate() {
                            let (x, y) = plot.xy(h.x, h.y);
                            if i == selected {
                                pen.disk(x, y, 8., rgb(FG));
                            }
                            pen.disk(x, y, 6., rgb(BG));
                            pen.disk(x, y, 4.5, rgb(h.color));
                        }
                        let moving = active.clone();
                        let send = self.listener.clone();
                        win.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if !phase.capture() {
                                return;
                            }
                            if let Some((plot, i)) = moving.read(cx).get() {
                                if e.pressed_button != Some(MouseButton::Left) {
                                    moving.read(cx).set(None);
                                    send(&CurveEvent::End, w, cx);
                                } else {
                                    let (x, y) = plot.normalize(e.position);
                                    send(&CurveEvent::Move(i, x, y), w, cx);
                                }
                            }
                        });
                        win.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, w, cx| {
                            if phase.capture()
                                && e.button == MouseButton::Left
                                && active.read(cx).take().is_some()
                            {
                                (self.listener)(&CurveEvent::End, w, cx);
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{point, px, size};

    #[test]
    fn plot_targets_the_selected_handle_on_overlap_and_clamps_outside_drags() {
        let plot = Plot::new(Bounds::new(
            point(px(27.), px(80.)),
            size(px(216.), px(116.)),
        ));
        let handle = Handle {
            x: 0.25,
            y: 0.75,
            color: MINT,
        };
        let handles = [handle, handle];
        let (x, y) = plot.xy(handle.x, handle.y);
        let p = plot.bounds.origin + point(px(x), px(y));
        assert_eq!(plot.normalize(p), (0.25, 0.75));
        assert_eq!(plot.hit(p, &handles, 1), Some(1));
        assert_eq!(plot.hit(p + point(px(13.), px(0.)), &handles, 1), None);
        assert_eq!(plot.normalize(point(px(-80.), px(-20.))), (0., 1.));
        assert_eq!(plot.normalize(point(px(400.), px(300.))), (1., 0.));
    }
}
