//! Full redraws own layout and hit testing. Between edits the board changes
//! only in the meter strip, so keep the last frame and update that strip.
use super::{view, Page, Panel, Settings};
use ratatui_core::{backend::Backend, buffer::Buffer, layout::Rect};

#[derive(PartialEq)]
struct Live {
    xruns: u32,
    recording: bool,
    playing: bool,
    beat: u8,
    // Time is printed to tenths. Keep the waveform cursor responsive
    // even when a very short loop crosses several columns in one tick.
    time: u32,
    column: u16,
    tape: Option<rifflumen::practice::looper::Status>,
}

impl Live {
    fn read(p: &Panel, width: u16) -> Option<Self> {
        if !p.session.has_audio_output() {
            return None;
        }
        let m = p.session.monitor_status();
        let page = p.tools.page;
        let pos = if page == Page::Jam {
            p.session.playback_position()
        } else {
            0.
        };
        let width = width.saturating_sub(2 * view::padding(width));
        Some(Self {
            xruns: m.map_or(0, |m| m.xruns),
            recording: m.is_some_and(|m| m.recording),
            playing: matches!(page, Page::Compare | Page::Jam) && p.session.is_playing(),
            beat: if matches!(page, Page::Jam | Page::Looper) {
                m.map_or(0, |m| m.beat)
            } else {
                0
            },
            time: (pos * 10.).round() as u32,
            column: if p.session.transport().duration() > 0. {
                (pos / p.session.transport().duration() * width as f32) as u16
            } else {
                0
            },
            tape: m.filter(|_| page == Page::Looper).map(|m| m.tape),
        })
    }
}

#[derive(Default)]
pub(super) struct Display {
    shown: Buffer,
    next: Buffer,
    meters: Rect,
    status: Option<Live>,
}

impl Display {
    #[cfg(test)]
    pub fn frame(&self) -> &Buffer {
        &self.shown
    }

    pub fn refresh<B: Backend>(
        &mut self,
        backend: &mut B,
        panel: &mut Panel,
        settings: &Settings,
        dirty: bool,
        levels_changed: bool,
    ) -> Result<(), B::Error> {
        let status = Live::read(panel, self.shown.area.width);
        let animated = status.is_some()
            && !panel.deck.help
            && (matches!(panel.tools.page, Page::Calibrate | Page::Performance)
                || (panel.tools.page == Page::Jam && panel.session.transport().mix().tuner));
        if dirty || status != self.status || animated {
            self.status = status;
            let area = Rect::from(backend.size()?);
            if self.shown.area != area {
                backend.clear()?;
                self.shown.resize(area);
                self.shown.reset();
                self.next.resize(area);
            }
            self.next.reset();
            self.meters = view::draw(&mut self.next, panel, settings);
            backend.draw(self.shown.diff_iter(&self.next))?;
            std::mem::swap(&mut self.next, &mut self.shown);
        } else if levels_changed && !self.meters.is_empty() {
            view::redraw_meters(&mut self.next, panel, self.meters);
            // Only single-column numeric labels and level bars change here.
            // Device names (possibly wide) always go through a full diff.
            backend.draw(self.meters.positions().filter_map(|pos| {
                let cell = &self.next[pos];
                let shown = &mut self.shown[pos];
                if shown == cell {
                    return None;
                }
                shown.clone_from(cell);
                Some((pos.x, pos.y, cell))
            }))?;
        } else {
            return Ok(());
        }
        backend.flush()
    }
}
