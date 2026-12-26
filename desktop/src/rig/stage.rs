//! Performance commands operate on the shared timelines, scene snapshots and
//! shelf. The desktop keeps only navigation state and an analysis deadline.
use super::*;
use rifflumen::{
    editor::SceneEdit,
    preset::SCENES,
    session::{PreparedTone, Song},
};
use std::time::Duration;

#[derive(Default)]
pub struct Stage {
    pub scene: usize,
    pub live_tuner: bool,
    pub song: usize,
    pub unlisted: bool,
    pub measure_at: Option<Instant>,
}

#[derive(Clone, Copy)]
pub enum Cue {
    Compare,
    ToneMatch,
    MatchSource(MatchMode),
    NextReferencePair,
    AnalyzeMatch,
    ApplyMatch,
    ReplayMatch,
    Review(super::ListenCommand),
    Swap,
    Keep,
    Match,
    Scenes,
    Trails,
    Seed,
    SelectScene(usize),
    Store(usize),
    Clear(usize),
    Recall(usize),
    Setlist,
    Live,
    Append,
    SelectSong(usize),
    MoveSong(usize),
    RemoveSong(usize),
    LoadSong(usize),
    StepSong(Song),
}

impl Rig {
    pub fn schedule_levels(&mut self, editing: bool) {
        let wanted = self.page == Page::Compare || self.session.comparison().enabled;
        self.stage.measure_at = wanted.then(|| {
            let delay = if editing { 300 } else { 0 };
            Instant::now() + Duration::from_millis(delay)
        });
    }

    /// Do not re-run the cache query on meter frames, or create an analysis
    /// worker for every intermediate position of a moving knob.
    pub fn poll_levels(&mut self, now: Instant) -> Result<bool> {
        if self.needs_recovery() || self.audition.is_some() {
            return Ok(false);
        }
        let cmp = self.session.comparison();
        if self.stage.measure_at.is_some_and(|t| now < t)
            || (self.stage.measure_at.is_none() && !cmp.ready())
        {
            return Ok(false);
        }
        self.stage.measure_at = None;
        self.session.poll_comparison(self.page == Page::Compare)?;
        Ok(true)
    }

    pub(super) fn cue(&mut self, cue: Cue) -> Result<()> {
        use Cue::*;
        if self.page == Page::Routing && !self.can_save() {
            return Err(self
                .text(
                    "Apply or cancel the routing changes first.",
                    "请先应用或取消路由修改。",
                )
                .into());
        }
        match cue {
            Compare => {
                if self.page == Page::Compare {
                    self.set_page(Page::Parameters);
                } else {
                    if self.session.alternate().is_none() {
                        self.session.swap_sides()?;
                    }
                    self.set_page(Page::Compare);
                }
            }
            ToneMatch => self.open_match(),
            MatchSource(mode) => self.set_match_mode(mode),
            NextReferencePair => self.next_reference_pair(),
            AnalyzeMatch => self.analyze_match()?,
            ApplyMatch => self.apply_match()?,
            ReplayMatch => self.replay_match()?,
            Review(cmd) => self.review_action(cmd)?,
            Swap => self.swap()?,
            Match => {
                let enabled = !self.session.comparison().enabled;
                self.session.set_matching(enabled);
                if self.page != Page::Compare {
                    self.message = if !enabled {
                        self.text("Loudness matching off", "响度匹配已关闭")
                    } else if self.session.alternate().is_some() {
                        self.text("Matching A/B monitor levels", "已开启 A/B 监听响度匹配")
                    } else {
                        self.text(
                            "Monitor matching on (−21 LUFS)",
                            "已开启监听响度匹配（−21 LUFS）",
                        )
                    }
                    .into();
                }
            }
            Keep => {
                self.session.end_comparison();
                self.set_page(Page::Parameters);
            }
            Scenes => {
                if self.page == Page::Scenes {
                    self.set_page(Page::Parameters);
                } else {
                    self.follow_scene();
                    self.set_page(Page::Scenes);
                }
            }
            Trails => self.session.set_trails(!self.session.trails()),
            Seed => {
                self.session.edit(Edit::Scene(SceneEdit::Seed))?;
                self.stage.scene = 1;
            }
            SelectScene(i) if i < SCENES => self.stage.scene = i,
            Store(i) | Clear(i) if i < SCENES => {
                let edit = if matches!(cue, Store(_)) {
                    SceneEdit::Store(i)
                } else {
                    SceneEdit::Clear(i)
                };
                self.session.edit(Edit::Scene(edit))?;
                self.stage.scene = i;
            }
            Recall(i) if i < SCENES => {
                if self.session.board().scenes[i].is_none() {
                    return Err(rifflumen::Diagnostic::EmptyScene.into());
                }
                if let Some(board) = self.session.scene_to_prepare(i)? {
                    self.prepare(
                        move |format| PreparedTone::new(board, format),
                        move |r, tone| {
                            r.session.recall_prepared_scene(i, tone)?;
                            r.after_scene(i);
                            Ok(())
                        },
                    )?;
                } else {
                    self.session.recall_scene(i)?;
                    self.after_scene(i);
                }
            }
            Live => {
                if self.page == Page::Live || self.stage.live_tuner {
                    self.set_page(Page::Parameters)
                } else {
                    self.follow_scene();
                    self.follow_song();
                    self.set_page(Page::Live);
                }
            }
            Setlist => {
                self.set_page(if self.page == Page::Setlist {
                    Page::Parameters
                } else {
                    Page::Setlist
                });
            }
            Append => self.stage.song = self.shelf.append_song(&self.session)?,
            SelectSong(i) if i < self.shelf.setlist().len() => self.stage.song = i,
            MoveSong(to) => self.stage.song = self.shelf.move_song(self.stage.song, to)?,
            RemoveSong(i) => self.stage.song = self.shelf.remove_song(i)?,
            LoadSong(i) => self.load_song(i)?,
            StepSong(song) => {
                let n = self.shelf.setlist().len();
                if n > 0 {
                    let i = if self.page == Page::Live && self.stage.unlisted {
                        if matches!(song, Song::Previous) {
                            n - 1
                        } else {
                            0
                        }
                    } else {
                        song.index(self.stage.song, n)?
                    };
                    self.load_song(i)?;
                }
            }
            _ => return Err("Invalid performance selection".into()),
        }
        Ok(())
    }

    pub(super) fn follow_song(&mut self) {
        let songs = self.shelf.setlist();
        let matches =
            |p: &rifflumen::preset::Preset| p == self.session.board() || p == self.session.saved();
        let index = Some(self.stage.song)
            .filter(|&i| songs.get(i).is_some_and(matches))
            .or_else(|| songs.iter().position(matches));
        self.stage.unlisted = index.is_none();
        if let Some(i) = index {
            self.stage.song = i;
        }
    }

    pub(super) fn follow_scene(&mut self) {
        if let Some(i) = (0..SCENES).find(|&i| self.session.board().scene_matches(i)) {
            self.stage.scene = i;
        }
    }

    fn after_scene(&mut self, index: usize) {
        self.stage.scene = index;
        self.calibration = Calibration::Idle;
        if matches!(self.page, Page::Routing | Page::Asset(..)) {
            self.set_page(Page::Parameters);
        }
    }

    fn after_swap(&mut self) {
        self.calibration = Calibration::Idle;
        self.select_first();
        self.follow_scene();
        if matches!(
            self.page,
            Page::Asset(..) | Page::Replace(_) | Page::Add(_) | Page::Routing
        ) {
            self.set_page(Page::Parameters);
        }
    }

    fn swap(&mut self) -> Result<()> {
        if let Some(board) = self
            .session
            .alternate()
            .filter(|b| *b != self.session.board() && b.pedals().any(|fx| fx.file.is_some()))
            .cloned()
        {
            self.prepare(
                move |format| PreparedTone::new(board, format),
                |r, tone| {
                    r.session.swap_prepared(tone)?;
                    r.after_swap();
                    Ok(())
                },
            )
        } else {
            self.session.swap_sides()?;
            self.after_swap();
            Ok(())
        }
    }

    fn load_song(&mut self, index: usize) -> Result<()> {
        let list = self.shelf.setlist();
        let board = list.get(index).ok_or("Invalid setlist index")?;
        if board.pedals().any(|fx| fx.file.is_some()) {
            let board = board.clone();
            self.prepare(
                move |format| PreparedTone::new(board, format),
                move |r, tone| {
                    r.session.recall_prepared_song(tone)?;
                    r.after_song(index);
                    Ok(())
                },
            )
        } else {
            self.session.recall_song(list, index, Song::Current)?;
            self.after_song(index);
            Ok(())
        }
    }

    fn after_song(&mut self, index: usize) {
        self.stage.song = index;
        self.stage.unlisted = false;
        self.select_first();
        self.follow_scene();
        self.calibration = Calibration::Idle;
    }
}
