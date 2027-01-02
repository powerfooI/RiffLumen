use super::*;
use gpui::{Bounds, MouseButton, MouseMoveEvent, MouseUpEvent};
use rifflumen::session::Session;
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Default)]
pub(super) struct Timeline {
    peaks: Option<Arc<[f32]>>,
    seconds: f32,
    duration: f32,
    region: (f32, f32),
    hover: Option<f32>,
    dragging: Option<f32>,
}

impl Timeline {
    pub(super) fn read(s: &Session) -> Self {
        let t = s.transport();
        Self {
            peaks: t.audio().map(|a| a.shared_waveform()),
            seconds: s.playback_position(),
            duration: t.duration(),
            region: t.region(),
            hover: None,
            dragging: None,
        }
    }
    pub(super) fn update(&mut self, mut next: Self) {
        if self.same_source(&next) {
            next.hover = self.hover;
            next.dragging = self.dragging;
        }
        *self = next;
    }

    fn same_source(&self, next: &Self) -> bool {
        match (&self.peaks, &next.peaks) {
            (Some(a), Some(b)) => Arc::ptr_eq(a, b),
            (None, None) => true,
            _ => false,
        }
    }
    pub(super) fn matches(&self, next: &Self) -> bool {
        self.seconds == next.seconds
            && self.duration == next.duration
            && self.region == next.region
            && self.same_source(next)
    }
}

pub(super) fn clock(seconds: f32) -> String {
    let ticks = (seconds * 10.).round() as u32;
    format!("{:02}:{:02}.{}", ticks / 600, ticks / 10 % 60, ticks % 10)
}

const THUMB_RADIUS: f32 = 6.;

// A small end target makes zero and the exact duration easy to hit even
// on long recordings. Continue tracking outside the waveform while held.
fn fraction(bounds: Bounds<Pixels>, x: Pixels) -> f32 {
    let width = f32::from(bounds.size.width).max(1.);
    let x = f32::from(x - bounds.origin.x);
    let edge = (width * 0.01).min(5.);
    if x <= edge {
        0.
    } else if x >= width - edge {
        1.
    } else {
        x / width
    }
}

impl gpui::EventEmitter<f32> for Timeline {}
impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(peaks) = self.peaks.clone() else {
            return col();
        };
        let duration = self.duration;
        let (a, b) = self.region;
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let hit = bounds.clone();
        let preview = bounds.clone();
        let moving = bounds.clone();
        let release = bounds.clone();
        let current = self
            .dragging
            .unwrap_or(self.seconds / duration)
            .clamp(0., 1.);
        let on_move = cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
            if s.dragging.is_some() {
                s.dragging = (e.pressed_button == Some(MouseButton::Left))
                    .then(|| fraction(moving.get(), e.position.x));
                cx.notify();
            }
        });
        let on_up = cx.listener(move |s, e: &MouseUpEvent, _, cx| {
            if e.button == MouseButton::Left && s.dragging.take().is_some() {
                // Commit once so the audio thread need not reset time stretch
                // or seek a disk stream on each pointer event.
                s.hover = None;
                cx.emit(fraction(release.get(), e.position.x) * s.duration);
                cx.notify();
            }
        });
        // Measure and draw on the same axis, leaving room for the thumb at both ends.
        let mut wave = col()
            .relative()
            .mx(px(THUMB_RADIUS))
            .child(ui::waveform(peaks, current, MINT))
            .child(
                div()
                    .relative()
                    .h(px(14.))
                    .w_full()
                    .bg(rgb(WELL))
                    .child(
                        div()
                            .absolute()
                            .top(px(5.))
                            .h(px(3.))
                            .w_full()
                            .bg(rgb(EDGE)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(5.))
                            .h(px(3.))
                            .w(gpui::relative(current))
                            .bg(rgb(MINT)),
                    )
                    .child(
                        div()
                            .absolute()
                            .top(px(1.))
                            .left(gpui::relative(current))
                            .ml(px(-THUMB_RADIUS))
                            .size(px(2. * THUMB_RADIUS))
                            .rounded_full()
                            .bg(rgb(MINT)),
                    ),
            )
            .child(
                gpui::canvas(
                    move |b, _, _| bounds.set(b),
                    move |_, _, window, _| {
                        window.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                            if phase.capture() {
                                on_move(e, w, cx);
                            }
                        });
                        window.on_mouse_event(move |e: &MouseUpEvent, phase, w, cx| {
                            if phase.capture() {
                                on_up(e, w, cx);
                            }
                        });
                    },
                )
                .absolute()
                .inset_0(),
            );
        let marked = a > 0. || b > 0.;
        if b > a {
            wave = wave.child(
                div()
                    .absolute()
                    .left(gpui::relative(a / duration))
                    .w(gpui::relative((b - a) / duration))
                    .h_full()
                    .bg(gpui::rgba(0xffb45615)),
            );
        }
        for (show, seconds, color) in [(marked, a, BLUE), (b > a, b, LILAC)] {
            if show {
                wave = wave.child(
                    div()
                        .absolute()
                        .left(gpui::relative((seconds / duration).min(1.)))
                        .ml(px(-1.))
                        .w(px(2.))
                        .h_full()
                        .bg(rgb(color)),
                );
            }
        }
        if let Some(x) = self.dragging.or(self.hover) {
            wave = wave
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(x))
                        .ml(px(-0.5))
                        .w(px(1.))
                        .h_full()
                        .bg(rgb(FG)),
                )
                .child(
                    mono(clock(x * duration), 11., FG)
                        .absolute()
                        .top(px(2.))
                        .left(gpui::relative(if x > 0.5 { x - 0.01 } else { x + 0.01 }))
                        .when(x > 0.5, |v| v.ml(px(-68.)))
                        .w(px(68.))
                        .text_center()
                        .rounded_sm()
                        .py_1()
                        .bg(rgb(EDGE)),
                );
        }
        let seek = col()
            .id("seek")
            .cursor_pointer()
            .overflow_hidden()
            .bg(rgb(WELL))
            .rounded_md()
            .child(wave)
            .on_mouse_move(cx.listener(move |s, e: &MouseMoveEvent, _, cx| {
                let x = fraction(preview.get(), e.position.x);
                if s.dragging.is_none() && s.hover != Some(x) {
                    s.hover = Some(x);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|s, inside: &bool, _, cx| {
                if !inside && s.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                MouseButton::Left,
                cx.listener(move |s, event: &gpui::MouseDownEvent, _, cx| {
                    s.dragging = Some(fraction(hit.get(), event.position.x));
                    s.hover = None;
                    cx.notify();
                }),
            );
        col().gap_2().child(seek).child(
            row()
                .gap_3()
                .child(mono(clock(current * duration), 12., MINT))
                .child(row().gap_1().child(Icon::Clock.draw(DIM)).child(mono(
                    clock(duration),
                    12.,
                    DIM,
                )))
                .child(div().flex_1())
                .child(mono(
                    format!("A  {}", if marked { clock(a) } else { "—".into() }),
                    12.,
                    BLUE,
                ))
                .child(mono(
                    format!("B  {}", if b > a { clock(b) } else { "—".into() }),
                    12.,
                    LILAC,
                )),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dragging_clamps_beyond_both_edges_and_snaps_to_the_ends() {
        let bounds = Bounds::new(gpui::point(px(50.), px(5.)), gpui::size(px(600.), px(84.)));
        for (x, expected) in [(2., 0.), (53., 0.), (350., 0.5), (649., 1.), (900., 1.)] {
            assert_eq!(fraction(bounds, px(x)), expected);
        }
    }

    #[test]
    fn hover_is_preserved_on_ticks_and_reset_when_the_waveform_changes() {
        let mut t = Timeline {
            peaks: Some(Arc::from([0.1, 0.3])),
            hover: Some(0.6),
            dragging: Some(0.3),
            ..Default::default()
        };
        t.update(Timeline {
            peaks: t.peaks.clone(),
            seconds: 1.,
            ..Default::default()
        });
        assert_eq!(t.hover, Some(0.6));
        assert_eq!(t.dragging, Some(0.3));
        t.update(Timeline {
            peaks: Some(Arc::from([0.3, 0.4])),
            ..Default::default()
        });
        assert_eq!(t.hover, None);
        assert_eq!(t.dragging, None);
        assert_eq!(clock(61.25), "01:01.3");
    }
}
