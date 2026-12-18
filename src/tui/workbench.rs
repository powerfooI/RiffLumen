use super::{
    cycle, library, Category, KeyCode, KeyEvent, KeyModifiers, Mix, Note, Page::*, Panel, Settings,
    Track,
};
use rifflumen::{
    editor::{load_asset_with_info, AssetTarget, Slot},
    preset::{Kind, MAX_PEDALS},
    Result,
};
use std::{fs, path::PathBuf};

pub(super) enum Learn {
    Parameter(usize),
    Switch,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub(super) enum Page {
    #[default]
    Board,
    Chain,
    Add,
    Library,
    Jam,
    Calibrate,
    Save,
}
#[derive(Default)]
pub(super) struct Tools {
    pub page: Page,
    pub chain: super::chain::Chain,
    pub lane: usize,
    pub row: usize,
    pub param: usize,
    pub index: usize,
    pub category: usize,
    pub asset_target: AssetTarget,
    pub catalog: library::Catalog,
    pub query: Option<String>,
    pub name: String,
    pub confirm: bool,
    pub slot: usize,
    pub mix: Mix,
    pub key: i8,
    pub note: Option<Note>,
    pub track: Option<(PathBuf, bool)>,
    pub audio: Option<Track>,
    pub decoding: Option<std::thread::JoinHandle<Result<(PathBuf, bool, Track)>>>,
    pub tap: Option<std::time::Instant>,
    pub a: f32,
    pub b: f32,
    pub duration: f32,
    pub jam: usize,
    pub learn: Option<Learn>,
    pub take: Option<PathBuf>,
    previous: Page,
}
impl Tools {
    pub fn reset_cursor(&mut self) {
        self.chain = Default::default();
        self.asset_target = AssetTarget::Auto;
        self.row = 0;
        self.param = 0;
        self.lane = 0;
    }
    pub fn open(&mut self, page: Page) {
        self.asset_target = AssetTarget::Auto;
        if page == Chain {
            self.param = 0;
        }
        self.page = if self.page == page { Board } else { page };
    }
    pub fn back(&mut self) {
        self.page = match self.page {
            Add => Chain,
            Library if self.asset_target != AssetTarget::Auto => Chain,
            Save => self.previous,
            _ => Board,
        };
    }
    pub fn begin_save(&mut self, title: &str) {
        self.previous = self.page;
        self.name = title.chars().filter(|c| valid(*c)).take(36).collect();
        self.confirm = false;
        self.slot = 0;
        self.page = Save;
    }
    pub fn refresh(&mut self, s: &Settings) -> Result<()> {
        self.index = 0;
        self.query = None;
        self.catalog = library::Catalog::default();
        self.catalog = library::Catalog::open(&s.home, Category::ALL[self.category])?;
        Ok(())
    }
    pub fn filter_key(&mut self, code: KeyCode) -> bool {
        let Some(query) = &mut self.query else {
            return false;
        };
        match code {
            KeyCode::Esc => self.query = None,
            KeyCode::Backspace => {
                query.pop();
            }
            KeyCode::Char(c) if !c.is_control() && query.len() < 128 => query.push(c),
            KeyCode::Up
            | KeyCode::Down
            | KeyCode::Enter
            | KeyCode::Tab
            | KeyCode::BackTab
            | KeyCode::Left
            | KeyCode::Right => return false,
            _ => return true,
        }
        self.catalog
            .filter(self.query.as_deref().unwrap_or_default());
        self.index = 0;
        true
    }
}
fn valid(c: char) -> bool {
    c.is_alphanumeric() || matches!(c, ' ' | '_' | '-')
}

impl Panel {
    pub(super) fn save_key(&mut self, key: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match key {
            KeyCode::Esc => t.back(),
            KeyCode::Tab | KeyCode::BackTab => {
                t.slot = cycle(t.slot, library::PLUGIN_SLOTS + 1, key == KeyCode::Tab);
                t.confirm = false;
            }
            KeyCode::Backspace => {
                t.name.pop();
                t.confirm = false;
            }
            KeyCode::Delete => {
                t.name.clear();
                t.confirm = false;
            }
            KeyCode::Char(c) if valid(c) && t.name.chars().count() < 36 => {
                t.name.push(c);
                t.confirm = false;
            }
            KeyCode::Enter => {
                let mut next = self.session.board().clone();
                next.name = t.name.trim().to_string();
                next.validate()?;
                let folder = s.home.join(if t.slot == 0 { "presets" } else { "plugin" });
                fs::create_dir_all(&folder)?;
                let path = if t.slot == 0 {
                    folder.join(format!("{}.json", next.name))
                } else {
                    folder.join(format!("{}.json", t.slot))
                };
                if path.exists() && !t.confirm {
                    t.confirm = true;
                    return Ok(());
                }
                library::save(&next, &path, t.confirm)?;
                t.back();
                if t.slot == 0 {
                    self.session.mark_saved(next.name);
                    self.message = format!("已保存  {}", path.display());
                } else {
                    self.message = format!("已写入插件 User {} · 重新载入插件后生效", t.slot);
                }
                if t.page == Library {
                    t.refresh(s)?;
                }
            }
            _ => {}
        }
        Ok(())
    }

    pub(super) fn browse(&mut self, s: &Settings) -> Result<()> {
        self.tools.open(Library);
        if self.tools.page == Library {
            self.tools.refresh(s)?;
        }
        Ok(())
    }
    pub(super) fn record(&mut self, s: &Settings) -> Result<()> {
        let m = self
            .session
            .monitor
            .as_mut()
            .ok_or("按空格开始监听后才能录音")?;
        let recorder = &mut m.practice.recorder;
        if recorder.running() {
            let n = recorder.stop()?;
            self.message = format!(
                "已保存干声与效果声  ·  {:.1} s  ·  L → TAKES",
                n as f32 / s.rate as f32
            );
            if self.tools.page == Library {
                self.tools.refresh(s)?;
            }
        } else {
            let take = recorder.start(&s.home.join("takes"))?;
            self.tools.take = Some(take.dry);
        }
        Ok(())
    }
    pub(super) fn tool_key(&mut self, key: KeyEvent, s: &Settings) -> Result<()> {
        match self.tools.page {
            Chain => self.chain_key(key, s),
            Add => self.add_key(key.code, s),
            Library => self.library_key(key.code, s),
            Jam => self.jam_key(key.code),
            Board | Save | Calibrate => Ok(()),
        }
    }
    pub(super) fn midi(&mut self, input: &mut rifflumen::midi::Input, s: &Settings) -> Result<()> {
        use rifflumen::midi::{control, Message};
        let mut next = None;
        for _ in 0..512 {
            let Some(event) = input.poll() else { break };
            if self.tools.page == Save {
                continue;
            }
            match event {
                Message::Program(pc) => {
                    self.tools.learn = None;
                    let n = pc as usize;
                    let board = if n < super::FACTORY.len() {
                        super::factory(n)
                    } else if n < super::FACTORY.len() + library::PLUGIN_SLOTS {
                        library::slot(&s.home, n - super::FACTORY.len() + 1)?
                    } else {
                        let files = library::scan(&s.home, Category::Preset)?;
                        let Some(path) =
                            files.get(n - super::FACTORY.len() - library::PLUGIN_SLOTS)
                        else {
                            continue;
                        };
                        library::load(path)?
                    };
                    self.recall(board)?;
                    next = None;
                    self.sync();
                }
                Message::Control { number, value } => {
                    let board = next.get_or_insert_with(|| self.session.board().clone());
                    let t = &mut self.tools;
                    if let Some(slot) = t.learn.take() {
                        if t.page == Chain && t.row > 0 {
                            let fx = &mut board.lanes[t.lane][t.row - 1];
                            match slot {
                                Learn::Switch => fx.midi[3] = Some(number),
                                Learn::Parameter(i) => fx.bind(i, number),
                            }
                            self.message = format!("已绑定 CC {number} · S 保存到预设");
                        }
                    }
                    control(board, number, value);
                }
            }
        }
        if let Some(board) = next {
            if board != *self.session.board() {
                self.apply(board)?;
            }
        }
        Ok(())
    }

    pub(super) fn chain_key(&mut self, k: KeyEvent, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        let lane = t.lane;
        let count = self.session.board().lanes[lane].len();
        let board = self.session.board();
        let path = &board.lanes[lane];
        let row = t.row;
        let idx = row.saturating_sub(1);
        let knob = t.param;
        match k.code {
            KeyCode::Char('z' | 'Z') if row > 0 => {
                if s.midi.is_none() {
                    return Err("用 --midi-list 查看设备，用 --midi 编号启用".into());
                }
                t.learn = Some(if k.code == KeyCode::Char('Z') {
                    Learn::Switch
                } else {
                    Learn::Parameter(knob)
                });
                self.message = "请转动 MIDI 旋钮或踩下踏板，任意键取消".into();
            }
            KeyCode::Char('u' | 'U') if row > 0 => {
                let mut next = board.clone();
                next.lanes[lane][idx].midi = [None; 4];
                next.lanes[lane][idx].extra_midi.fill(None);
                self.apply(next)?;
            }
            KeyCode::Char('V') if row > 0 => {
                let dest = cycle(lane, 3, true);
                let at = Slot {
                    lane: dest,
                    index: board.lanes[dest].len(),
                };
                self.move_fx(Slot { lane, index: idx }, at)?;
            }
            KeyCode::Char('v' | 'V') => t.select(cycle(t.lane, 3, true), 0),
            KeyCode::Up | KeyCode::Down => {
                t.row = cycle(row, count + 1, k.code == KeyCode::Down);
                t.param = 0;
            }
            KeyCode::Tab | KeyCode::BackTab => {
                let n = if row == 0 {
                    3
                } else {
                    path[idx].kind.parameters().len()
                };
                t.param = cycle(knob, n, k.code == KeyCode::Tab);
            }
            KeyCode::Char('a' | 'A') => {
                if self.session.board().pedals().count() >= MAX_PEDALS {
                    return Err("已达到 32 个效果模块上限".into());
                }
                t.page = Add;
                t.index = 0;
            }
            KeyCode::Char('d' | 'D') | KeyCode::Delete if row > 0 => {
                let mut next = board.clone();
                next.lanes[lane].remove(idx);
                self.apply(next)?;
                self.tools.row = row.min(count - 1);
                self.tools.param = 0;
            }
            KeyCode::Char('<' | ',' | '>' | '.') if row > 0 => {
                let gap = if matches!(k.code, KeyCode::Char('<' | ',')) {
                    idx.saturating_sub(1)
                } else {
                    (idx + 2).min(count)
                };
                self.move_fx(Slot { lane, index: idx }, Slot { lane, index: gap })?;
            }
            KeyCode::Enter if row > 0 => {
                let mut next = board.clone();
                next.lanes[lane][idx].enabled = !path[idx].enabled;
                self.apply(next)?;
            }
            KeyCode::Left | KeyCode::Right | KeyCode::Char('[' | ']') => {
                let dir = if matches!(k.code, KeyCode::Right | KeyCode::Char(']')) {
                    1_i16
                } else {
                    -1
                };
                let step = if k.modifiers.contains(KeyModifiers::SHIFT) {
                    dir * 5
                } else {
                    dir
                };
                let mut next = board.clone();
                if row == 0 {
                    match knob {
                        0 => next.input_db = (next.input_db + step).clamp(-24, 24),
                        1 => next.level_db = (next.level_db + step).clamp(-48, 24),
                        _ => next.blend = (next.blend as i16 + step).clamp(0, 100) as u8,
                    }
                } else {
                    let fx = &mut next.lanes[lane][idx];
                    let p = fx.kind.parameters()[knob];
                    fx.set(knob, fx.values[knob] + step * p.step);
                }
                self.apply(next)?;
            }
            KeyCode::Char('i' | 'I') => {
                let selected = row
                    .checked_sub(1)
                    .and_then(|i| path.get(i))
                    .map(|fx| fx.kind);
                t.asset_target = if selected
                    .is_some_and(|k| k.needs_file() || matches!(k, Kind::Brit2204 | Kind::V30))
                {
                    AssetTarget::Replace(idx)
                } else {
                    AssetTarget::Auto
                };
                t.category = if matches!(selected, Some(Kind::Ir | Kind::V30)) {
                    2
                } else {
                    1
                };
                t.page = Library;
                t.refresh(s)?;
            }
            _ => {}
        }
        Ok(())
    }
    fn add_key(&mut self, k: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match k {
            KeyCode::Up | KeyCode::Down => {
                t.index = cycle(t.index, Kind::ALL.len(), k == KeyCode::Down)
            }
            KeyCode::Enter => {
                let kind = Kind::ALL[t.index];
                let at = Slot {
                    lane: t.lane,
                    index: t.row,
                };
                self.insert_fx(at, kind, s)?;
            }
            _ => {}
        }
        Ok(())
    }
    fn library_key(&mut self, k: KeyCode, s: &Settings) -> Result<()> {
        let t = &mut self.tools;
        match k {
            KeyCode::Right | KeyCode::Left | KeyCode::Tab | KeyCode::BackTab => {
                t.category = cycle(
                    t.category,
                    Category::ALL.len(),
                    matches!(k, KeyCode::Right | KeyCode::Tab),
                );
                t.refresh(s)?;
            }
            KeyCode::Char('v' | 'V') => {
                t.asset_target = AssetTarget::Auto;
                t.lane = cycle(t.lane, 3, true);
                t.row = 0;
                t.param = 0;
            }
            KeyCode::Char('u' | 'U') => t.refresh(s)?,
            KeyCode::Char('/') => t.query = Some(String::new()),
            KeyCode::Up | KeyCode::Down if !t.catalog.is_empty() => {
                t.index = cycle(t.index, t.catalog.len(), k == KeyCode::Down)
            }
            KeyCode::Enter => {
                let path = match t.catalog.get(t.index).ok_or("没有匹配的文件")? {
                    library::Entry::Factory(i) => {
                        let preset = super::factory(*i);
                        self.recall(preset)?;
                        self.tools.page = Board;
                        return Ok(());
                    }
                    library::Entry::File(path) => path.clone(),
                };
                let kind = Category::ALL[t.category];
                match kind {
                    Category::Preset => {
                        let next = library::load(&path)?;
                        self.recall(next)?;
                        self.tools.page = Board;
                    }
                    Category::Cabinet | Category::Model => {
                        let mut next = self.session.board().clone();
                        let kind = if kind == Category::Model {
                            Kind::Nam
                        } else {
                            Kind::Ir
                        };
                        let target = t.asset_target;
                        let (trim, info) =
                            load_asset_with_info(&mut next, t.lane, target, kind, path, s.rate)?;
                        self.apply(next)?;
                        self.tools.param = 0;
                        self.message = format!("已载入 {} · {trim:+} dB", kind.name());
                        if let Some(ir) = info.filter(|ir| ir.period < ir.taps) {
                            self.message.push_str(&format!(
                                " · 原文件重复 {} × {} 点 · X 页可调 Dedup",
                                ir.taps / ir.period,
                                ir.period
                            ));
                        }
                        match target {
                            AssetTarget::Auto => self.tools.row = 0,
                            AssetTarget::Insert(i) | AssetTarget::Replace(i) => {
                                self.tools.row = i + 1;
                                self.tools.page = Chain;
                                self.tools.asset_target = AssetTarget::Auto;
                            }
                        }
                    }
                    Category::Backing | Category::Recording => {
                        let reamp = kind == Category::Recording
                            && path.to_string_lossy().ends_with("-dry.wav");
                        self.load_track(path, reamp)?;
                    }
                }
            }
            _ => {}
        }
        Ok(())
    }
    pub(super) fn load_track(&mut self, path: PathBuf, reamp: bool) -> Result<()> {
        if self.tools.decoding.is_some() {
            return Err("请等待当前文件加载完成".into());
        }
        self.tools.page = Jam;
        self.tools.decoding = Some(
            std::thread::Builder::new()
                .name("track-decode".into())
                .spawn(move || {
                    let track = Track::load(&path, reamp)?;
                    Ok((path, reamp, track))
                })?,
        );
        Ok(())
    }

    pub(super) fn poll_track(&mut self) -> Result<()> {
        if self
            .tools
            .decoding
            .as_ref()
            .is_some_and(|job| job.is_finished())
        {
            let (path, reamp, track) = self
                .tools
                .decoding
                .take()
                .unwrap()
                .join()
                .map_err(|_| "解码线程异常")??;
            self.tools.duration = track.duration();
            self.tools.track = Some((path, reamp));
            self.tools.a = 0.;
            self.tools.b = 0.;
            if let Some(m) = &mut self.session.monitor {
                m.practice.load(track.clone());
                m.practice.play(true);
            }
            self.tools.audio = Some(track);
        }
        Ok(())
    }

    fn jam_key(&mut self, k: KeyCode) -> Result<()> {
        let t = &mut self.tools;
        let mix = &mut t.mix;
        match k {
            KeyCode::Up | KeyCode::Down | KeyCode::Tab => t.jam = cycle(t.jam, 6, k != KeyCode::Up),
            KeyCode::Right | KeyCode::Left => {
                let d = if k == KeyCode::Right { 1_i16 } else { -1 };
                match t.jam {
                    0 => mix.bpm = (mix.bpm as i16 + d).clamp(30, 300) as u16,
                    1 => mix.beats = (mix.beats as i16 + d).clamp(1, 16) as u8,
                    2 => mix.click = (mix.click as i16 + d * 5).clamp(0, 100) as u8,
                    3 => mix.track = (mix.track as i16 + d * 5).clamp(0, 100) as u8,
                    4 => mix.speed = (mix.speed as i16 + d * 5).clamp(25, 200) as u8,
                    _ => t.key = (t.key + d as i8).clamp(-12, 12),
                }
            }
            KeyCode::Char('h' | 'H') => {
                let now = std::time::Instant::now();
                if let Some(last) = t.tap.replace(now) {
                    let interval = (now - last).as_secs_f32();
                    if (0.2..=2.).contains(&interval) {
                        mix.bpm = (60. / interval).round() as u16;
                    }
                }
            }
            KeyCode::Char('k' | 'K') => mix.click = if mix.click == 0 { 40 } else { 0 },
            KeyCode::Char('o' | 'O') => mix.repeat = !mix.repeat,
            KeyCode::Char('y' | 'Y') => {
                let take = t.take.clone().ok_or("录音后按 Y 重放干声")?;
                if self
                    .session
                    .monitor
                    .as_ref()
                    .is_some_and(|m| m.practice.recorder.running())
                {
                    return Err("先按 R 完成录音".into());
                }
                self.load_track(take, true)?;
            }
            KeyCode::Enter | KeyCode::Char('a' | 'A' | 'b' | 'B' | 'c' | 'C' | '[' | ']') => {
                let player = &self
                    .session
                    .monitor
                    .as_ref()
                    .ok_or("请先按空格开始监听")?
                    .practice;
                if t.track.is_none() {
                    return Err("按 L 选择伴奏或录音".into());
                }
                let now = player.position();
                match k {
                    KeyCode::Enter => player.play(!player.playing()),
                    KeyCode::Char('a' | 'A') => {
                        t.a = now;
                        t.b = 0.;
                    }
                    KeyCode::Char('b' | 'B') if now > t.a => {
                        t.b = now;
                        mix.repeat = true;
                    }
                    KeyCode::Char('c' | 'C') => {
                        t.a = 0.;
                        t.b = 0.;
                        mix.repeat = false;
                    }
                    KeyCode::Char('[') => player.seek(now - 5.),
                    KeyCode::Char(']') => player.seek((now + 5.).min(t.duration)),
                    _ => {}
                }
                player.region(t.a, t.b);
            }
            _ => {}
        }
        Ok(())
    }
}
