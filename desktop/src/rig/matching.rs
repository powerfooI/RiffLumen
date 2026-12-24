//! Keep the measurement separate from both A/B histories until acceptance.
use super::*;
use rifflumen::{
    dsp::locks::Locks,
    preset::Preset,
    session::PreparedTone,
    tone_match::{self, Report},
};

#[derive(Default)]
pub struct Matching {
    pub dry: Option<PathBuf>,
    pub target: Option<PathBuf>,
    review: Option<(Source, Report)>,
    pub replay: Option<PathBuf>,
}

struct Source {
    board: Preset,
    locks: Locks,
    format: Format,
    side_b: bool,
}
impl Source {
    fn current(&self, r: &Rig) -> bool {
        r.page == Page::ToneMatch
            && self.side_b == r.session.side_b()
            && self.format == r.session.format()
            && self.locks == r.session.locks()
            && &self.board == r.session.board()
    }
}

impl Matching {
    pub(super) fn clear_review(&mut self) {
        self.review = None;
    }
}

impl Rig {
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
        if self.page != Page::ToneMatch || self.loading() || self.needs_recovery() {
            return;
        }
        if target {
            self.matching.target = Some(path);
        } else {
            self.matching.dry = Some(path);
        }
        self.matching.review = None;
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
        let (Some(dry), Some(target)) = (self.matching.dry.clone(), self.matching.target.clone())
        else {
            return Ok(());
        };
        let source = Source {
            board: self.session.board().clone(),
            format: self.session.format(),
            locks: self.session.locks(),
            side_b: self.session.side_b(),
        };
        self.matching.review = None;
        self.prepare(
            move |fmt| {
                let report = tone_match::analyze(&source.board, fmt, source.locks, &dry, &target)?;
                Ok((source, report))
            },
            |r, (source, report)| {
                if source.current(r) {
                    r.matching.review = Some((source, report));
                }
                Ok(())
            },
        )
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
                r.matching.replay = r.matching.dry.clone();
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
