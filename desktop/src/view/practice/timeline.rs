use super::*;
use rifflumen::session::Session;
use std::{cell::Cell, rc::Rc, sync::Arc};

#[derive(Default)]
pub(super) struct Timeline {
    peaks: Option<Arc<[f32]>>,
    seconds: f32,
    duration: f32,
    region: (f32, f32),
}

impl Timeline {
    pub(super) fn read(s: &Session) -> Self {
        let t = s.transport();
        Self {
            peaks: t.audio().map(|a| a.shared_waveform()),
            seconds: s.playback_position(),
            duration: t.duration(),
            region: t.region(),
        }
    }
    pub(super) fn matches(&self, next: &Self) -> bool {
        self.seconds == next.seconds
            && self.duration == next.duration
            && self.region == next.region
            && match (&self.peaks, &next.peaks) {
                (Some(a), Some(b)) => Arc::ptr_eq(a, b),
                (None, None) => true,
                _ => false,
            }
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
        let mut wave = col()
            .id("seek")
            .relative()
            .cursor_pointer()
            .overflow_hidden()
            .bg(rgb(RECESSED))
            .rounded_md()
            .child(ui::waveform(peaks, self.seconds / duration, MINT))
            .child(
                gpui::canvas(move |b, _, _| bounds.set(b), |_, _, _, _| {})
                    .absolute()
                    .inset_0(),
            )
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
        col().gap_1().child(wave).child(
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
