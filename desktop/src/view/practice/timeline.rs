use super::*;
use rifflumen::session::Session;
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Default)]
pub(super) struct Timeline {
    peaks: Option<Arc<[f32]>>,
    seconds: f32,
    duration: f32,
    region: (f32, f32),
    hover: Option<f32>,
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
        }
    }
    pub(super) fn update(&mut self, mut next: Self) {
        if self.same_source(&next) {
            next.hover = self.hover;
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

fn clock(seconds: f32) -> String {
    let ticks = (seconds * 10.).round() as u32;
    format!("{:02}:{:02}.{}", ticks / 600, ticks / 10 % 60, ticks % 10)
}

impl gpui::EventEmitter<f32> for Timeline {}
impl Render for Timeline {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let Some(peaks) = self.peaks.clone() else {
            return col();
        };
        let duration = self.duration;
        let (a, b) = self.region;
        let bounds = Rc::new(Cell::new(gpui::Bounds::default()));
        let hit = bounds.clone();
        let preview = bounds.clone();
        let mut wave = col()
            .id("seek")
            .relative()
            .cursor_pointer()
            .overflow_hidden()
            .bg(rgb(WELL))
            .rounded_md()
            .child(ui::waveform(peaks, self.seconds / duration, MINT))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
            .on_mouse_move(cx.listener(move |s, e: &gpui::MouseMoveEvent, _, cx| {
                let b = preview.get();
                let width = f32::from(b.size.width).max(1.);
                let fraction = (f32::from(e.position.x - b.origin.x) / width).clamp(0., 1.);
                if s.hover != Some(fraction) {
                    s.hover = Some(fraction);
                    cx.notify();
                }
            }))
            .on_hover(cx.listener(|s, inside: &bool, _, cx| {
                if !inside && s.hover.take().is_some() {
                    cx.notify();
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(move |_, event: &gpui::MouseDownEvent, _, cx| {
                    let b = hit.get();
                    let w = f32::from(b.size.width);
                    if w > 0. {
                        cx.emit(
                            (f32::from(event.position.x - b.origin.x) / w).clamp(0., 1.) * duration,
                        );
                    }
                }),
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
                        .left(gpui::relative((seconds / duration).min(0.995)))
                        .w(px(2.))
                        .h_full()
                        .bg(rgb(color)),
                );
            }
        }
        if let Some(x) = self.hover {
            wave = wave
                .child(
                    div()
                        .absolute()
                        .left(gpui::relative(x))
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
        col().gap_2().child(wave).child(
            row()
                .gap_3()
                .child(mono(clock(self.seconds), 12., MINT))
                .child(mono(format!("/  {}", clock(duration)), 12., DIM))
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
    fn hover_is_preserved_on_ticks_and_reset_when_the_waveform_changes() {
        let mut t = Timeline {
            peaks: Some(Arc::from([0.1, 0.3])),
            hover: Some(0.6),
            ..Default::default()
        };
        t.update(Timeline {
            peaks: t.peaks.clone(),
            seconds: 1.,
            ..Default::default()
        });
        assert_eq!(t.hover, Some(0.6));
        t.update(Timeline {
            peaks: Some(Arc::from([0.3, 0.4])),
            ..Default::default()
        });
        assert_eq!(t.hover, None);
        assert_eq!(clock(61.25), "01:01.3");
    }
}
