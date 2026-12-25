//! Keep the measurement separate from both A/B histories until acceptance.
mod listening;
use super::*;
pub use listening::{ListenCommand, Listening};
use rifflumen::{
    audio::reference::{self, Channels, Progress},
    dsp::locks::Locks,
    preset::Preset,
    session::PreparedTone,
    tone_match::{self, Report},
};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    mpsc, Arc,
};

#[derive(Clone, Copy, PartialEq, Default)]
pub enum MatchMode {
    #[default]
    Eq,
    Reference,
    Usb,
}

struct Capture {
    cancel: Arc<AtomicBool>,
    updates: mpsc::Receiver<Progress>,
}
impl Drop for Capture {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Matching {
    pub mode: MatchMode,
    pub progress: Option<Progress>,
    capture: Option<Capture>,
    pair: usize,
    pub dry: Option<PathBuf>,
    pub target: Option<PathBuf>,
    review: Option<(Source, Report)>,
    pub(super) listening: Option<Listening>,
    pub replay: Option<PathBuf>,
}

struct Source {
    board: Preset,
    locks: Locks,
    format: Format,
    side_b: bool,
    route: Option<(String, usize, usize)>,
}
impl Source {
    fn current(&self, r: &Rig) -> bool {
        r.page == Page::ToneMatch
            && self.route == r.reference_route()
            && self.side_b == r.session.side_b()
            && self.format == r.session.format()
            && self.locks == r.session.locks()
            && &self.board == r.session.board()
    }
}

impl Matching {
    pub(super) fn clear_review(&mut self) {
        self.review = None;
        self.listening = None;
        self.stop_capture();
    }
    pub(super) fn stop_capture(&mut self) {
        self.capture = None;
        self.progress = None;
    }
    pub(super) fn poll_capture(&mut self) -> bool {
        let Some(capture) = &self.capture else {
            return false;
        };
        if let Some(step) = capture.updates.try_iter().last() {
            self.progress = Some(step);
            return true;
        }
        false
    }
}

// Prefer conventional stereo pairs and never include the DI. Some interfaces
// expose exactly three inputs with the dry channel first.
fn reference_pairs(count: usize, dry: usize) -> impl Iterator<Item = usize> {
    let valid = move |left: &usize| *left != dry && *left + 1 != dry;
    let ends = 0..count.saturating_sub(1);
    let mut standard = ends.clone().step_by(2).filter(valid).peekable();
    let fallback = if standard.peek().is_none() {
        ends.into_iter().find(valid)
    } else {
        None
    };
    standard.chain(fallback)
}

impl Rig {
    pub(super) fn set_match_mode(&mut self, mode: MatchMode) {
        if self.page == Page::ToneMatch && !self.loading() && self.matching.mode != mode {
            self.matching.clear_review();
            self.matching.mode = mode;
            self.message.clear();
        }
    }

    pub fn reference_channels(&self) -> Option<Channels> {
        let input = self.session.input();
        let count = self.session.inputs().get(input.index)?.channels;
        if input.channel >= count {
            return None;
        }
        let dry = input.channel;
        let mut available = reference_pairs(count, dry);
        let first = available.next()?;
        let left = available
            .find(|&ch| ch == self.matching.pair)
            .unwrap_or(first);
        Some(Channels {
            dry,
            left,
            right: left + 1,
        })
    }

    fn reference_route(&self) -> Option<(String, usize, usize)> {
        if self.matching.mode != MatchMode::Usb {
            return None;
        }
        let channels = self.reference_channels()?;
        let name = self
            .session
            .inputs()
            .get(self.session.input().index)?
            .name
            .clone();
        Some((name, channels.dry, channels.left))
    }

    pub fn reference_blocker(&self) -> Option<&'static str> {
        let s = &self.session;
        if s.is_monitoring() || self.playing() || s.transport().decoding() {
            return Some(self.text("Stop monitoring and playback first", "请先停止监听和回放"));
        }
        if self.reference_channels().is_none() || s.input().pending() {
            return Some(self.text(
                "Select an input with separate DI and stereo channels",
                "请在顶栏选择带独立干声和立体声的输入设备",
            ));
        }
        if s.inputs()[s.input().index].discovered_rate != s.format().rate {
            return Some(self.text(
                "Match the session rate to the input device",
                "请将软件采样率设为与输入设备一致",
            ));
        }
        None
    }

    pub fn can_change_pair(&self) -> bool {
        let s = &self.session;
        s.inputs().get(s.input().index).is_some_and(|d| {
            reference_pairs(d.channels, s.input().channel)
                .nth(1)
                .is_some()
        })
    }

    pub(super) fn next_reference_pair(&mut self) {
        if self.page != Page::ToneMatch || self.matching.mode != MatchMode::Usb || self.loading() {
            return;
        }
        if let Some(ch) = self.reference_channels() {
            let count = self.session.inputs()[self.session.input().index].channels;
            let mut pairs = reference_pairs(count, ch.dry);
            let first = pairs.next().unwrap();
            self.matching.pair = pairs.find(|&left| left > ch.left).unwrap_or(first);
            self.matching.clear_review();
        }
    }

    pub(super) fn open_match(&mut self) {
        if self.page != Page::Compare {
            return;
        }
        let t = self.session.transport();
        if let Some(path) = t.path().filter(|_| t.reamp()) {
            self.matching.dry = Some(path.to_owned());
        } else if self.matching.dry.is_none() && !self.recording() {
            self.matching.dry = t.last_take().map(ToOwned::to_owned);
        }
        self.set_page(Page::ToneMatch);
    }

    pub fn match_file(&mut self, target: bool, path: PathBuf) {
        if self.page != Page::ToneMatch
            || self.matching.mode == MatchMode::Usb
            || self.loading()
            || self.needs_recovery()
        {
            return;
        }
        if target {
            self.matching.target = Some(path);
        } else {
            self.matching.dry = Some(path);
        }
        self.matching.clear_review();
        self.message.clear();
    }

    pub fn match_report(&self) -> Option<&Report> {
        self.matching
            .review
            .as_ref()
            .filter(|(s, _)| s.current(self))
            .map(|(_, v)| v)
    }

    pub(super) fn analyze_match(&mut self) -> Result<()> {
        if self.page != Page::ToneMatch {
            return Ok(());
        }
        if self.recording() {
            return Err(rifflumen::Diagnostic::RecordingActive.into());
        }
        let source = Source {
            board: self.session.board().clone(),
            format: self.session.format(),
            locks: self.session.locks(),
            side_b: self.session.side_b(),
            route: self.reference_route(),
        };
        let complete = |r: &mut Rig,
                        (source, report, audio): (
            Source,
            Report,
            Option<tone_match::ListeningSet>,
        )| {
            if source.current(r) {
                r.matching.review = Some((source, report));
                r.matching.listening = audio.map(Listening::new);
            }
            Ok(())
        };
        self.matching.clear_review();
        self.message.clear();
        let mode = self.matching.mode;
        if mode == MatchMode::Usb {
            if let Some(reason) = self.reference_blocker() {
                return Err(reason.into());
            }
            let channels = self
                .reference_channels()
                .ok_or(rifflumen::Diagnostic::InvalidInput)?;
            let device = self.session.inputs()[self.session.input().index].clone();
            let cancel = Arc::new(AtomicBool::new(false));
            let worker = cancel.clone();
            let (tx, updates) = mpsc::channel();
            self.prepare(
                move |fmt| {
                    let take = reference::capture(&device, fmt.rate, channels, &worker, |msg| {
                        let _ = tx.send(msg);
                    })?;
                    let (report, audio) = tone_match::review_reference(
                        &source.board,
                        fmt,
                        source.locks,
                        &take.dry,
                        &take.reference,
                    )?;
                    Ok((source, report, Some(audio)))
                },
                complete,
            )?;
            self.matching.capture = Some(Capture { cancel, updates });
            self.matching.progress = Some(Progress::Waiting);
            Ok(())
        } else {
            let (Some(dry), Some(target)) =
                (self.matching.dry.clone(), self.matching.target.clone())
            else {
                return Ok(());
            };
            self.prepare(
                move |fmt| {
                    if mode == MatchMode::Eq {
                        let report =
                            tone_match::analyze(&source.board, fmt, source.locks, &dry, &target)?;
                        Ok((source, report, None))
                    } else {
                        let (report, audio) = tone_match::review_files(
                            &source.board,
                            fmt,
                            source.locks,
                            &dry,
                            &target,
                        )?;
                        Ok((source, report, Some(audio)))
                    }
                },
                complete,
            )
        }
    }

    pub(super) fn apply_match(&mut self) -> Result<()> {
        let Some(report) = self.match_report() else {
            return Ok(());
        };
        if report.candidate == *self.session.board() {
            return Ok(());
        }
        let candidate = report.candidate.clone();
        self.prepare(
            move |fmt| PreparedTone::new(candidate, fmt),
            |r, tone| {
                let Some(review) = r.match_report() else {
                    return Ok(());
                };
                let eq = review.gains != [0; 4];
                r.session.apply_prepared(tone)?;
                if eq {
                    r.selected = Some(Slot {
                        lane: 2,
                        index: r.session.board().lanes[2].len() - 1,
                    });
                    r.band = 0;
                }
                r.matching.replay = if r.matching.mode == MatchMode::Usb {
                    None
                } else {
                    r.matching.dry.clone()
                };
                r.set_page(Page::Compare);
                r.message = r
                    .text(
                        "Applied | F7 to compare | ⌘Z to undo",
                        "已应用 | F7 对比 | ⌘Z 撤销",
                    )
                    .into();
                Ok(())
            },
        )
    }

    pub(super) fn replay_match(&mut self) -> Result<()> {
        if self.page == Page::Compare {
            if let Some(path) = self.matching.replay.clone() {
                self.load_audio(&path, true)?;
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usb_pairs_skip_the_di_and_prefer_regular_stereo_pairs() {
        assert_eq!(reference_pairs(8, 6).collect::<Vec<_>>(), vec![0, 2, 4]);
        assert_eq!(reference_pairs(8, 1).collect::<Vec<_>>(), vec![2, 4, 6]);
        assert_eq!(reference_pairs(3, 0).collect::<Vec<_>>(), vec![1]);
        assert_eq!(reference_pairs(2, 1).count(), 0);
    }
    #[test]
    fn leaving_cancels_waiting_and_drops_late_events() {
        let cancel = Arc::new(AtomicBool::new(false));
        let (tx, updates) = mpsc::channel();
        let mut m = Matching {
            capture: Some(Capture {
                cancel: cancel.clone(),
                updates,
            }),
            ..Default::default()
        };
        tx.send(Progress::Waiting).unwrap();
        tx.send(Progress::Recording(9)).unwrap();
        assert!(m.poll_capture());
        assert_eq!(m.progress, Some(Progress::Recording(9)));
        m.clear_review();
        assert!(cancel.load(Ordering::Relaxed));
        assert!(tx.send(Progress::Analyzing).is_err());
        assert!(m.progress.is_none());
    }
}
