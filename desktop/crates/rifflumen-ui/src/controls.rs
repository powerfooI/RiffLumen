//! A controlled value with multiple presentations. Only the current gesture
//! survives between frames. The owner provides the accepted value each render.
use crate::{
    col,
    drawing::{dial, Pen, DIAL_SWEEP},
    label, mono, row,
    theme::*,
};
use gpui::{
    canvas, prelude::*, px, rgb, App, Bounds, ElementId, MouseButton, MouseMoveEvent, Pixels,
    Point, SharedString, Window,
};
use std::{
    cell::Cell,
    f32::consts::{PI, TAU},
    ops::RangeInclusive,
    rc::Rc,
};

#[derive(Clone, Copy, Debug)]
struct Scale {
    min: i16,
    max: i16,
    step: i16,
}

impl Scale {
    fn span(self) -> f32 {
        f32::from(self.max) - f32::from(self.min)
    }
    fn fraction(self, v: i16) -> f32 {
        (f32::from(v.clamp(self.min, self.max)) - f32::from(self.min)) / self.span().max(1.)
    }
    fn shift(self, initial: i16, steps: f32) -> i16 {
        (f32::from(initial) + steps.round() * f32::from(self.step))
            .clamp(f32::from(self.min), f32::from(self.max)) as i16
    }
    fn at(self, fraction: f32) -> i16 {
        if fraction >= 1. {
            return self.max;
        }
        self.shift(self.min, fraction * self.span() / f32::from(self.step))
    }
    fn drag(self, initial: i16, dy: f32) -> i16 {
        self.shift(
            initial,
            dy * (self.span() / f32::from(self.step) / 140.).max(0.125),
        )
    }
}

#[derive(Clone, Copy)]
enum Style {
    Dial,
    Slider,
    Fader,
    Scrub,
}

#[derive(Clone, Copy)]
enum Gesture {
    Dial {
        origin: Pixels,
        initial: i16,
        fine: bool,
    },
    Turn {
        center: Point<Pixels>,
        dead_zone: f32,
        previous: Option<f32>,
        initial: i16,
        offset: f32,
        fine: bool,
    },
    Scrub {
        origin: Pixels,
        initial: i16,
        width: f32,
        fine: bool,
    },
    Track {
        bounds: Bounds<Pixels>,
        vertical: bool,
    },
}

impl Gesture {
    fn dial(bounds: Bounds<Pixels>, start: Point<Pixels>, initial: i16, fine: bool) -> Self {
        let center = bounds.center();
        let radius = f32::from(bounds.size.width) * 0.5;
        let (x, y) = (f32::from(start.x - center.x), f32::from(start.y - center.y));
        let distance = x.hypot(y);
        // Lock the gesture at pointer down. The cap center and caption keep
        // the traditional linear drag. The pointer and the scale turn together.
        if radius > 0. && (radius * 0.30..=radius).contains(&distance) {
            Self::Turn {
                center,
                dead_zone: radius * 0.2,
                previous: Some(y.atan2(x)),
                initial,
                offset: 0.,
                fine,
            }
        } else {
            Self::Dial {
                origin: start.y,
                initial,
                fine,
            }
        }
    }

    fn value(&mut self, scale: Scale, p: Point<Pixels>) -> i16 {
        match *self {
            Self::Turn {
                center,
                dead_zone,
                ref mut previous,
                initial,
                ref mut offset,
                fine,
            } => {
                let (x, y) = (f32::from(p.x - center.x), f32::from(p.y - center.y));
                if x.hypot(y) < dead_zone {
                    *previous = None;
                } else {
                    let angle = y.atan2(x);
                    if let Some(last) = previous.replace(angle) {
                        // The short arc crosses atan2's seam continuously.
                        // Re-anchor after a straight cut through the center.
                        let turn = (angle - last + PI).rem_euclid(TAU) - PI;
                        if turn.abs() < PI * 0.9 {
                            let amount =
                                scale.span() * turn / DIAL_SWEEP * if fine { 0.1 } else { 1. };
                            *offset = (*offset + amount).clamp(
                                f32::from(scale.min) - f32::from(initial),
                                f32::from(scale.max) - f32::from(initial),
                            );
                        }
                    }
                }
                let raw = f32::from(initial) + *offset;
                if raw <= f32::from(scale.min) {
                    scale.min
                } else if raw >= f32::from(scale.max) {
                    scale.max
                } else {
                    scale.shift(initial, *offset / f32::from(scale.step))
                }
            }
            Self::Scrub {
                origin,
                initial,
                width,
                fine,
            } => {
                let dx = f32::from(p.x - origin);
                scale.shift(
                    initial,
                    if fine {
                        dx / 10.
                    } else {
                        dx * scale.span() / width / f32::from(scale.step)
                    },
                )
            }
            Self::Dial {
                origin,
                initial,
                fine,
            } => {
                let pixels = f32::from(origin - p.y);
                if fine {
                    scale.shift(initial, pixels / 10.)
                } else {
                    scale.drag(initial, pixels)
                }
            }
            Self::Track { bounds, vertical } => {
                let fraction = if vertical {
                    1. - f32::from(p.y - bounds.origin.y) / f32::from(bounds.size.height).max(1.)
                } else {
                    f32::from(p.x - bounds.origin.x) / f32::from(bounds.size.width).max(1.)
                };
                scale.at(fraction)
            }
        }
    }
}

type Listener<T> = Rc<dyn Fn(&T, &mut Window, &mut App)>;

/// An integer parameter in native units. Wheel changes use the supplied step.
/// Double-clicking restores the exact default, including off-grid values.
/// Scrubbers use horizontal dragging only and ignore wheel and reset gestures.
#[derive(IntoElement)]
pub struct ValueControl {
    id: ElementId,
    style: Style,
    title: SharedString,
    value: i16,
    default: i16,
    scale: Scale,
    display: Option<SharedString>,
    tint: u32,
    disabled: bool,
    compact: bool,
    change: Option<Listener<i16>>,
    gesture: Option<Listener<bool>>,
    edit: Option<Listener<gpui::ClickEvent>>,
    hint: Option<SharedString>,
}

pub fn knob(id: impl Into<ElementId>) -> ValueControl {
    ValueControl::new(id, Style::Dial)
}
pub fn slider(id: impl Into<ElementId>) -> ValueControl {
    ValueControl::new(id, Style::Slider)
}
/// Relative horizontal drag. With a display string this renders a draggable
/// readout, otherwise a track. A press by itself never changes the gain.
pub fn scrubber(id: impl Into<ElementId>) -> ValueControl {
    ValueControl::new(id, Style::Scrub)
}
pub fn fader(id: impl Into<ElementId>) -> ValueControl {
    ValueControl::new(id, Style::Fader)
}

impl ValueControl {
    fn new(id: impl Into<ElementId>, style: Style) -> Self {
        Self {
            id: id.into(),
            style,
            title: SharedString::default(),
            value: 0,
            default: 0,
            scale: Scale {
                min: 0,
                max: 100,
                step: 1,
            },
            display: None,
            tint: GOLD,
            disabled: false,
            compact: false,
            change: None,
            gesture: None,
            edit: None,
            hint: None,
        }
    }
    pub fn label(mut self, title: impl Into<SharedString>) -> Self {
        self.title = title.into();
        self
    }
    pub fn range(mut self, range: RangeInclusive<i16>) -> Self {
        self.scale.min = *range.start();
        self.scale.max = (*range.end()).max(self.scale.min);
        self
    }
    pub fn value(mut self, v: i16) -> Self {
        self.value = v;
        self
    }
    pub fn step(mut self, step: i16) -> Self {
        self.scale.step = step.max(1);
        self
    }
    pub fn default_value(mut self, v: i16) -> Self {
        self.default = v;
        self
    }
    pub fn display(mut self, text: impl Into<SharedString>) -> Self {
        self.display = Some(text.into());
        self
    }
    pub fn accent(mut self, color: u32) -> Self {
        self.tint = color;
        self
    }
    pub fn compact(mut self, compact: bool) -> Self {
        self.compact = compact;
        self
    }
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
    /// True at pointer down, false at release, including releases outside the control.
    pub fn on_gesture(mut self, f: impl Fn(&bool, &mut Window, &mut App) + 'static) -> Self {
        self.gesture = Some(Rc::new(f));
        self
    }
    pub fn on_edit(
        mut self,
        f: impl Fn(&gpui::ClickEvent, &mut Window, &mut App) + 'static,
    ) -> Self {
        self.edit = Some(Rc::new(f));
        self
    }
    pub fn hint(mut self, text: impl Into<SharedString>) -> Self {
        self.hint = Some(text.into());
        self
    }
    pub fn on_change(mut self, f: impl Fn(&i16, &mut Window, &mut App) + 'static) -> Self {
        self.change = Some(Rc::new(f));
        self
    }
}

impl RenderOnce for ValueControl {
    fn render(self, window: &mut Window, cx: &mut App) -> impl IntoElement {
        let scale = self.scale;
        let value = self.value.clamp(scale.min, scale.max);
        let default = self.default.clamp(scale.min, scale.max);
        let tint = self.tint;
        let fraction = scale.fraction(value);
        let neutral = if scale.min < 0 && scale.max > 0 {
            scale.fraction(0)
        } else {
            0.
        };
        let scrub = matches!(self.style, Style::Scrub);
        let readout = self.display.is_some();
        let text = mono(
            self.display.unwrap_or_else(|| value.to_string().into()),
            if scrub { BODY } else { 12. },
            tint,
        );
        let enabled = self.change.is_some() && !self.disabled && scale.min < scale.max;
        let text = text
            .id("readout")
            .when_some(self.edit.filter(|_| enabled), |s, edit| {
                s.cursor_pointer()
                    .bg(rgb(WELL))
                    .min_w(px(if self.compact { 54. } else { 66. }))
                    .text_center()
                    .px(px(5.))
                    .py(px(3.))
                    .rounded(px(5.))
                    .border_1()
                    .border_color(rgb(LINE))
                    .hover(|s| s.bg(rgb(EDGE)))
                    .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
                    .on_click(move |e, w, cx| {
                        cx.stop_propagation();
                        edit(e, w, cx)
                    })
            });
        let caption = label(self.title, if self.compact { 12. } else { BODY }, SILVER)
            .font_weight(gpui::FontWeight::MEDIUM)
            .id("caption")
            .when_some(self.hint, |s, hint| s.tooltip(crate::tooltip(hint)));
        let bounds = Rc::new(Cell::new(Bounds::default()));
        let content = match self.style {
            Style::Dial => col()
                .min_w(px(if self.compact { 75. } else { 105. }))
                .flex_1()
                .items_center()
                .justify_center()
                .child(caption)
                .child(dial(
                    fraction,
                    neutral,
                    scale.fraction(default),
                    tint,
                    self.compact,
                    {
                        let bounds = bounds.clone();
                        move |area| bounds.set(area)
                    },
                ))
                .child(text),
            Style::Scrub if readout => col()
                .w_full()
                .h(px(28.))
                .justify_center()
                .items_center()
                .child(text),
            Style::Scrub => {
                col()
                    .w_full()
                    .child(track(bounds.clone(), fraction, neutral, tint, false))
            }
            Style::Slider => col()
                .w_full()
                .gap_1()
                .child(row().justify_between().child(caption).child(text))
                .child(track(bounds.clone(), fraction, neutral, tint, false)),
            Style::Fader => col()
                .h_full()
                .min_w(px(65.))
                .items_center()
                .gap_1()
                .child(caption)
                .child(track(bounds.clone(), fraction, neutral, tint, true))
                .child(text),
        };
        let root = content.relative().id(self.id.clone());
        let Some(change) = self
            .change
            .filter(|_| !self.disabled && scale.min < scale.max)
        else {
            return root.opacity(0.68);
        };
        let state = window.use_keyed_state(self.id, cx, |_, _| Cell::new(None::<Gesture>));
        // Several wheel or motion events can arrive before the next render.
        // Accumulate just within this frame. The next render takes the owner's value.
        let last = Rc::new(Cell::new(value));
        let send = {
            let last = last.clone();
            move |next: i16, win: &mut Window, cx: &mut App| {
                if last.replace(next) != next {
                    change(&next, win, cx);
                }
            }
        };
        let down = state.clone();
        let begin = self.gesture.clone();
        let end = self.gesture;
        let scroll = send.clone();
        let start = send.clone();
        let root = if scrub {
            root.cursor_col_resize()
        } else {
            root.cursor_pointer()
        };
        root.on_mouse_down(MouseButton::Left, move |event, win, cx| {
            cx.stop_propagation();
            if event.click_count > 1 && !scrub {
                down.read(cx).set(None);
                start(default, win, cx);
                return;
            }
            let mut gesture = match self.style {
                Style::Dial => {
                    Gesture::dial(bounds.get(), event.position, value, event.modifiers.shift)
                }
                Style::Scrub => Gesture::Scrub {
                    origin: event.position.x,
                    initial: value,
                    width: if readout {
                        240.
                    } else {
                        f32::from(bounds.get().size.width).max(1.)
                    },
                    fine: event.modifiers.shift,
                },
                style => {
                    let bounds = bounds.get();
                    if !bounds.contains(&event.position) {
                        return;
                    }
                    Gesture::Track {
                        bounds,
                        vertical: matches!(style, Style::Fader),
                    }
                }
            };
            down.read(cx).set(Some(gesture));
            if let Some(f) = &begin {
                f(&true, win, cx);
            }
            start(gesture.value(scale, event.position), win, cx);
        })
        .on_scroll_wheel(move |event, win, cx| {
            let d = event.delta.pixel_delta(px(10.));
            if !scrub && d.y.abs() > d.x.abs() {
                cx.stop_propagation();
                scroll(scale.shift(last.get(), f32::from(d.y).signum()), win, cx);
            }
        })
        // A drag can continue beyond this control without capturing other controls.
        .child(
            canvas(
                |_, _, _| (),
                move |_, _, win, _| {
                    let moving = state.clone();
                    let lost = end.clone();
                    win.on_mouse_event(move |e: &MouseMoveEvent, phase, w, cx| {
                        if !phase.capture() {
                            return;
                        }
                        let Some(mut gesture) = moving.read(cx).get() else {
                            return;
                        };
                        if e.pressed_button != Some(MouseButton::Left) {
                            moving.read(cx).set(None);
                            if let Some(f) = &lost {
                                f(&false, w, cx);
                            }
                            return;
                        }
                        let next = gesture.value(scale, e.position);
                        moving.read(cx).set(Some(gesture));
                        send(next, w, cx);
                    });
                    win.on_mouse_event(move |e: &gpui::MouseUpEvent, phase, w, cx| {
                        if phase.capture()
                            && e.button == MouseButton::Left
                            && state.read(cx).take().is_some()
                        {
                            if let Some(f) = &end {
                                f(&false, w, cx);
                            }
                        }
                    });
                },
            )
            .absolute()
            .inset_0(),
        )
    }
}

fn track(
    bounds: Rc<Cell<Bounds<Pixels>>>,
    f: f32,
    neutral: f32,
    color: u32,
    vertical: bool,
) -> impl IntoElement {
    canvas(
        |_, _, _| (),
        move |b, _, window, _| {
            bounds.set(b);
            let (w, h) = (f32::from(b.size.width), f32::from(b.size.height));
            let mut p = Pen {
                w: window,
                origin: b.origin,
            };
            if vertical {
                let x = w / 2.;
                let y = h * (1. - f);
                p.rect([x - 3., 0., 6., h], 3., rgb(BG));
                p.rect([x - 2., y, 4., h - y], 2., rgb(color));
                for i in 0..=10 {
                    let at = h * i as f32 / 10.;
                    p.rect([x - 19., at, 10., 1.], 0., rgb(SOFT));
                    p.rect([x + 9., at, 10., 1.], 0., rgb(SOFT));
                }
                p.rect([x - 14., y - 6., 28., 12.], 3., rgb(DIM));
                p.rect([x - 13., y - 1., 26., 2.], 0., rgb(BG));
            } else {
                let y = h / 2.;
                p.rect([0., y - 1.5, w, 3.], 1.5, rgb(WIRE));
                if f != neutral {
                    p.rect(
                        [w * neutral.min(f), y - 1.5, w * (f - neutral).abs(), 3.],
                        1.5,
                        rgb(color),
                    );
                }
                if neutral > 0. {
                    p.rect([w * neutral - 0.5, y - 4., 1., 8.], 0.5, rgb(DIM));
                }
                p.disk(w * f, y + 1., 6.5, rgb(WELL));
                p.disk(w * f, y, 5.4, crate::drawing::fade(0xf3f5fa, 0xb0b6c3));
                p.disk(w * f, y, 2.6, rgb(color));
            }
        },
    )
    .when(vertical, |s| s.w(px(50.)).flex_1().my_2())
    .when(!vertical, |s| s.h(px(18.)).mx_2())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drag_is_absolute_and_reversible_past_either_end() {
        let s = Scale {
            min: 0,
            max: 100,
            step: 1,
        };
        assert_eq!(s.drag(50, 34.), 74);
        assert_eq!(s.drag(50, 300.), 100);
        assert_eq!(s.drag(50, -300.), 0);
        assert_eq!(s.drag(50, 0.), 50);
    }
    #[test]
    fn faders_and_sliders_map_opposite_axes_and_clamp_beyond_the_track() {
        use gpui::{point, size};
        let bounds = Bounds::new(point(px(20.), px(40.)), size(px(100.), px(200.)));
        let scale = Scale {
            min: -60,
            max: 0,
            step: 1,
        };
        let value =
            |vertical, x, y| Gesture::Track { bounds, vertical }.value(scale, point(px(x), px(y)));
        assert_eq!(value(true, 20., 40.), 0);
        assert_eq!(value(true, 20., 140.), -30);
        assert_eq!(value(true, 20., 270.), -60);
        assert_eq!(value(false, 0., 0.), -60);
        assert_eq!(value(false, 45., 0.), -45);
        assert_eq!(value(false, 120., 0.), 0);
    }
    #[test]
    fn fine_drag_counts_steps_from_the_start_of_the_gesture() {
        use gpui::point;
        let scale = Scale {
            min: 20,
            max: 20000,
            step: 10,
        };
        let mut gesture = Gesture::Dial {
            origin: px(60.),
            initial: 125,
            fine: true,
        };
        for (y, v) in [(60., 125), (50., 135), (80., 105), (300., 20), (60., 125)] {
            assert_eq!(gesture.value(scale, point(px(0.), px(y))), v);
        }
    }

    fn xy(x: f32, y: f32) -> Point<Pixels> {
        gpui::point(px(x), px(y))
    }
    fn dial_area(size: f32) -> Bounds<Pixels> {
        Bounds::new(
            xy(120. - size / 2., 80. - size / 2.),
            gpui::size(px(size), px(size)),
        )
    }

    #[test]
    fn rim_rotates_in_both_directions_and_keeps_motion_across_the_seam() {
        let scale = Scale {
            min: 0,
            max: 100,
            step: 1,
        };
        for size in [72., 99.] {
            let top = xy(120., 50.);
            let mut turn = Gesture::dial(dial_area(size), top, 50, false);
            assert_eq!(turn.value(scale, top), 50);
            assert_eq!(turn.value(scale, xy(150., 80.)), 83);
            assert_eq!(turn.value(scale, top), 50);
            assert_eq!(turn.value(scale, xy(90., 80.)), 17);
            assert_eq!(turn.value(scale, xy(90., 85.)), 13);
            assert_eq!(turn.value(scale, xy(90., 75.)), 20);
            assert_eq!(turn.value(scale, top), 50);
            let mut fine = Gesture::dial(dial_area(size), top, 50, true);
            assert_eq!(fine.value(scale, xy(150., 80.)), 53);
        }
    }

    #[test]
    fn turn_ignores_center_crossings_and_reverses_at_the_stop() {
        let scale = Scale {
            min: 0,
            max: 100,
            step: 1,
        };
        let center = xy(120., 80.);
        let top = xy(120., 50.);
        let mut turn = Gesture::dial(dial_area(99.), top, 90, false);
        assert_eq!(turn.value(scale, xy(150., 80.)), 100);
        assert_eq!(turn.value(scale, top), 67);
        assert_eq!(turn.value(scale, center), 67);
        assert_eq!(turn.value(scale, xy(120., 110.)), 67);
        assert_eq!(turn.value(scale, top), 67);
        let mut slide = Gesture::dial(dial_area(99.), center, 50, false);
        assert_eq!(slide.value(scale, xy(150., 45.)), 75);
        assert_eq!(slide.value(scale, xy(120., 115.)), 25);
    }

    #[test]
    fn relative_scrub_never_jumps_on_press_and_fine_mode_uses_whole_steps() {
        let scale = Scale {
            min: -60,
            max: 60,
            step: 1,
        };
        let mut drag = Gesture::Scrub {
            origin: px(170.),
            initial: 5,
            width: 180.,
            fine: false,
        };
        for (x, value) in [
            (170., 5),
            (185., 15),
            (140., -15),
            (400., 60),
            (-40., -60),
            (170., 5),
        ] {
            assert_eq!(drag.value(scale, xy(x, 100.)), value);
        }
        let mut fine = Gesture::Scrub {
            origin: px(170.),
            initial: 5,
            width: 180.,
            fine: true,
        };
        assert_eq!(fine.value(scale, xy(200., 15.)), 8);
    }

    #[test]
    fn steps_clamp_and_non_aligned_endpoints_remain_reachable() {
        let s = Scale {
            min: 19,
            max: 20001,
            step: 100,
        };
        assert_eq!(s.shift(4000, 1.), 4100);
        assert_eq!(s.at(1.), 20001);
        assert_eq!(s.at(-0.1), 19);
        assert_eq!(s.fraction(20001), 1.);
        assert_eq!(s.drag(4000, 0.), 4000);
        let full = Scale {
            min: i16::MIN,
            max: i16::MAX,
            step: 1,
        };
        assert_eq!(full.shift(0, -90000.), i16::MIN);
        assert_eq!(full.shift(0, 90000.), i16::MAX);
    }
}
