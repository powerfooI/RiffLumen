use super::*;
use crate::tui::workbench::Tools;
use rifflumen::{
    editor::AssetTarget,
    library::{Category, Entry},
    preset::{Kind, LANES},
};

fn window(index: usize, count: usize, rows: usize) -> std::ops::Range<usize> {
    let start = index
        .saturating_sub(rows / 2)
        .min(count.saturating_sub(rows));
    start..count.min(start + rows)
}

impl Screen<'_> {
    pub(super) fn workbench(&mut self, p: &Panel, s: &Settings, pad: u16) {
        let t = &p.tools;
        let (w, h) = (self.buf.area.width, self.buf.area.height);
        let bar = if h >= 30 { 3 } else { 1 };
        self.header(p, s, pad, bar);
        let x = pad;
        let y = bar + u16::from(h >= 22);
        let width = w - 2 * pad;
        let area = Rect::new(x, y + 2, width, h - y - 5);
        let title = match t.page {
            Page::Library => "LIBRARY   /   本地音色库",
            Page::Add => "ADD EFFECT   /   添加模块",
            Page::Save => "SAVE AS   /   保存预设",
            Page::Calibrate => "GAIN   /   电平校准",
            Page::Jam => "PRACTICE   /   练习室",
            Page::Board | Page::Chain => return,
        };
        self.text(x, y, width, title, bold(AMBER));
        if width > 54 {
            self.text(
                x + 32,
                y,
                width - 32,
                &format!(
                    "{}    ·    {} FX    ·    MASTER {:+} dB",
                    p.session.board().name,
                    p.session.board().pedals().count(),
                    p.session.db
                ),
                DIM,
            );
        }
        let (help, detail) = match t.page {
            Page::Add => {
                for (row, i) in window(t.index, Kind::ALL.len(), area.height as usize).enumerate() {
                    let kind = Kind::ALL[i];
                    let meta = kind
                        .parameters()
                        .iter()
                        .map(|p| p.name)
                        .collect::<Vec<_>>()
                        .join("    ");
                    self.item(
                        area,
                        row,
                        i,
                        i == t.index,
                        &format!("{:02}   {:18}  {meta}", i + 1, kind.name()),
                    );
                }
                (
                    "↑↓ 选择   Enter 添加   Esc 返回",
                    "新模块将插入当前模块之后",
                )
            }
            Page::Library => {
                self.library(t, s, area);
                if t.query.is_some() {
                    (
                        "↑↓ 选择   Enter 加载   Esc 清除搜索",
                        "多个关键词用空格分隔",
                    )
                } else {
                    (
                        "←→ 分类   ↑↓ 选择   / 搜索   Enter 加载   Esc 返回",
                        "V 目标路径   U 刷新   干声录音会送入当前效果链",
                    )
                }
            }
            Page::Calibrate => {
                let report = p
                    .session
                    .monitor
                    .as_ref()
                    .and_then(|m| m.controls().calibration.report());
                if let Some(r) = report {
                    let fmt = |v: Option<i16>| v.map_or("—".to_owned(), |v| format!("{v:+} dB"));
                    self.text(
                        x,
                        area.y,
                        width,
                        &format!("IN    {:.1} dBFS peak", r.dry_peak),
                        bold(BLUE),
                    );
                    self.text(
                        x,
                        area.y + 1,
                        width,
                        &format!(
                            "I  输入增益   {:+} → {}",
                            p.session.board().input_db,
                            fmt(r.input_db())
                        ),
                        INK,
                    );
                    self.text(
                        x,
                        area.y + 3,
                        width,
                        &format!("FX    {:.1} dBFS peak   {:.1} RMS", r.wet_peak, r.wet_rms),
                        bold(JADE),
                    );
                    self.text(
                        x,
                        area.y + 4,
                        width,
                        &format!(
                            "G  预设音量   {:+} → {}",
                            p.session.board().level_db,
                            fmt(r.level_db(p.session.board().level_db))
                        ),
                        INK,
                    );
                } else {
                    self.text(x, area.y + 1, width, "请用平时的力度弹奏 3 秒…", bold(JADE));
                    self.level(&p.deck.meters[0], x, area.y + 3, width);
                }
                (
                    "I 输入增益   G 预设音量   Esc 取消",
                    "每次应用一项。输入增益会影响失真量，调整后请重新测量。",
                )
            }
            Page::Save => {
                let destination = if t.slot == 0 {
                    "本地音色库".into()
                } else {
                    format!("插件 User {}", t.slot)
                };
                self.text(
                    x,
                    area.y,
                    width,
                    &format!("Tab   ‹  {destination}  ›"),
                    bold(JADE),
                );
                self.paint(Rect::new(x, area.y + 1, width, 3), TILE);
                self.text(
                    x + 2,
                    area.y + 2,
                    width - 4,
                    &format!("{}▏", t.name),
                    bold(INK),
                );
                self.text(
                    x,
                    area.y + 5,
                    width,
                    &s.home
                        .join(if t.slot == 0 { "presets" } else { "plugin" })
                        .display()
                        .to_string(),
                    DIM,
                );
                (
                    "Enter 保存   Tab 目标   Delete 清空   Esc 返回",
                    if t.confirm {
                        "目标已存在，再按 Enter 覆盖"
                    } else {
                        "输入名称，可使用中文、空格、数字、- 或 _"
                    },
                )
            }
            Page::Jam => {
                self.practice(p, area);
                (
                    "K 节拍   H 打拍   T 调音   R 录音   Y 重放干声   L 文件   ↑↓ 选择   ←→ 调节   Esc 返回",
                    "Enter 播放   [ ] 跳转   A B 区间   O 循环   C 清除",
                )
            }
            Page::Board | Page::Chain => return,
        };
        if p.message.is_empty() {
            self.text(
                x,
                h - 3,
                width,
                detail,
                if t.confirm && t.page == Page::Save {
                    RED
                } else {
                    DIM
                },
            );
        } else {
            self.text(x, h - 3, width, &p.message, AMBER);
        }
        self.paint(Rect::new(0, h - 2, w, 2), BAR);
        self.text(x, h - 1, width, help, bold(INK));
    }

    fn item(&mut self, area: Rect, row: usize, i: usize, selected: bool, title: &str) {
        let y = area.y + row as u16;
        let w = area.width;
        self.hits.push((Rect::new(area.x, y, w, 1), Hit::Row(i)));
        if selected {
            self.paint(Rect::new(area.x, y, w, 1), TILE);
            self.text(area.x, y, 2, "▸", bold(AMBER));
        }
        self.text(
            area.x + 2,
            y,
            w - 2,
            title,
            if selected {
                bold(AMBER)
            } else {
                Style::new().fg(INK)
            },
        );
    }

    fn library(&mut self, t: &Tools, s: &Settings, area: Rect) {
        let folder = Category::ALL[t.category].folder();
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let dir = s.home.join(folder);
        let tabs = if w < 58 {
            ["PRE", "NAM", "IR", "JAM", "REC"]
        } else {
            ["PRESETS", "NAM", "IR", "TRACKS", "TAKES"]
        };
        for (i, label) in tabs.iter().enumerate() {
            let slot = Rect::new(x + w / 5 * i as u16, y, w / 5 - 1, 1);
            self.hits.push((slot, Hit::Category(i)));
            let selected = i == t.category;
            self.paint(slot, if selected { KEY } else { BAR });
            self.center(slot, label, bold(if selected { JADE } else { DIM }));
        }
        let destination = match t.asset_target {
            AssetTarget::Auto => LANES[t.lane].to_owned(),
            AssetTarget::Insert(i) => format!("{}  插入 {:02}", LANES[t.lane], i + 1),
            AssetTarget::Replace(i) => format!("{}  替换 {:02}", LANES[t.lane], i + 1),
        };
        if let Some(q) = &t.query {
            self.text(
                x,
                y + 1,
                w,
                &format!("{destination}  ·  {} 项     / {q}▏", t.catalog.len()),
                JADE,
            );
        } else {
            self.text(
                x,
                y + 1,
                w,
                &format!(
                    "{destination}  ·  {} 项   {}",
                    t.catalog.len(),
                    dir.display()
                ),
                DIM,
            );
        }
        if t.catalog.is_empty() {
            self.text(
                x,
                y + 3,
                w,
                if t.query.is_some() {
                    "无匹配结果"
                } else {
                    "目录为空，放入文件后按 U 刷新"
                },
                INK,
            );
        }
        let list = Rect::new(x, y + 3, w, h - 3);
        for (row, i) in window(t.index, t.catalog.len(), list.height as usize).enumerate() {
            match t.catalog.get(i) {
                Some(Entry::File(path)) => {
                    let display = path.strip_prefix(&dir).unwrap_or(path).to_string_lossy();
                    self.item(list, row, i, i == t.index, &display);
                }
                Some(&Entry::Factory(index)) => {
                    let name = FACTORY[index];
                    let descriptions = [
                        "明亮清音",
                        "经典过载",
                        "主音 · 双回声",
                        "宽阔空间",
                        "2204 · 双延迟 · 音乐厅",
                        "贝斯 · 并联直通",
                        "清音合唱",
                        "重型失真",
                        "摇音 · 长混响",
                        "双箱头 · 立体声",
                    ];
                    let title = format!(
                        "{}    {:10}   {}",
                        (index + 1) % 10,
                        name,
                        descriptions[index]
                    );
                    self.item(list, row, i, i == t.index, &title);
                }
                None => break,
            }
        }
    }
    fn practice(&mut self, p: &Panel, area: Rect) {
        let t = &p.tools;
        let Rect {
            x,
            y,
            width: w,
            height: h,
        } = area;
        let player = p.session.monitor.as_ref().map(|m| &m.practice);
        let note = if t.mix.tuner && player.is_some() {
            t.note
        } else {
            None
        };
        let line = if let Some(n) = note {
            format!("{}   {:.1} Hz   {:+.1} cents", n.name(), n.hz, n.cents)
        } else if t.mix.tuner {
            "等待单音  ·  请先开启监听".into()
        } else {
            "T   开启调音器".into()
        };
        self.text(
            x,
            y,
            w,
            &line,
            bold(if note.is_some_and(|n| n.cents.abs() < 4.) {
                JADE
            } else {
                AMBER
            }),
        );
        let spaced = h >= 12;
        if spaced {
            self.text(x, y + 1, w, &"─".repeat(w as usize), RAIL);
            self.text(x + w / 2, y + 1, 1, "│", INK);
            if let Some(n) = note {
                let pos = (w / 2) as f32 + n.cents.clamp(-50., 50.) * 0.01 * (w - 2) as f32;
                self.text(x + pos as u16, y + 1, 1, "◆", bold(JADE));
            }
        }
        let controls = if spaced && w >= 64 {
            let side = Rect::new(x + 27, y + 3, w - 27, 6);
            self.beats(t, side, player.map_or(0, |p| p.beat()));
            24
        } else {
            w
        };
        let rows = [
            format!("TEMPO      {} BPM", t.mix.bpm),
            format!("METER      {} / 4", t.mix.beats),
            format!("CLICK      {} %", t.mix.click),
            format!("TRACK      {} %", t.mix.track),
            format!("SPEED      {} %", t.mix.speed),
            format!("KEY        {:+} st", t.key),
        ];
        let top = y + if spaced { 3 } else { 1 };
        let height = if spaced { 6 } else { (h - 3) as usize };
        for (row, i) in window(t.jam, rows.len(), height).enumerate() {
            self.item(Rect::new(x, top, controls, 6), row, i, i == t.jam, &rows[i]);
        }
        let pos = player.map_or(0., |v| v.position());
        if h >= 16 {
            let timeline = Rect::new(x, y + 10, w, (h - 13).min(12));
            self.waveform(t, timeline, pos);
        }
        let state = if player.is_some_and(|p| p.playing()) {
            "▶"
        } else {
            "■"
        };
        let repeat = if t.mix.repeat { "  ↻" } else { "" };
        let mode = if t.track.as_ref().is_some_and(|(_, r)| *r) {
            "REAMP"
        } else {
            "TRACK"
        };
        self.text(
            x,
            y + h - 2,
            w,
            &format!(
                "{state} {mode}   {:.1} / {:.1} s{repeat}   A {:.1}   B {:.1}",
                pos, t.duration, t.a, t.b
            ),
            bold(BLUE),
        );
        let caption = t
            .track
            .as_ref()
            .map_or_else(|| "L  选择伴奏或录音".into(), |(path, _)| label(Some(path)));
        self.text(
            x,
            y + h - 1,
            w,
            if t.decoding.is_some() {
                "正在解码伴奏…"
            } else {
                &caption
            },
            DIM,
        );
    }

    fn beats(&mut self, t: &Tools, area: Rect, beat: u8) {
        let Rect { x, y, width: w, .. } = area;
        let beats = u16::from(t.mix.beats.clamp(1, 16));
        let on = t.mix.click > 0;
        self.text(
            x,
            y,
            w,
            if on { "K  CLICK ON" } else { "K  CLICK OFF" },
            bold(if on { JADE } else { DIM }),
        );
        self.text(x + w - 12, y, 12, "H  TAP TEMPO", DIM);
        for i in 0..beats {
            let left = w * i / beats;
            let width = w * (i + 1) / beats - left;
            let tile = Rect::new(x + left, y + 1, width - u16::from(width > 2), 3);
            let active = u16::from(beat) == i + 1;
            let color = if i == 0 { AMBER } else { JADE };
            self.button(
                tile,
                &(i + 1).to_string(),
                if active { color } else { TILE },
                if active {
                    BG
                } else if on {
                    color
                } else {
                    DIM
                },
                'k',
            );
        }
        let hint = if t.audio.is_some() {
            "Enter  播放 / 暂停     A B  标记区间"
        } else {
            "L  载入伴奏     R  录制吉他"
        };
        self.text(x, y + 5, w, hint, INK);
    }

    fn waveform(&mut self, t: &Tools, area: Rect, pos: f32) {
        let Some(track) = &t.audio else {
            self.paint(area, BAR);
            self.center(
                area,
                if t.decoding.is_some() {
                    "正在解码伴奏…"
                } else {
                    "L  选择伴奏    ·    Y  重放最近的干声"
                },
                DIM,
            );
            self.hits.push((area, Hit::Key(KeyCode::Char('l'))));
            return;
        };
        self.hits.push((area, Hit::Timeline));
        let peaks = track.waveform();
        let scale = peaks.iter().copied().fold(1e-9_f32, f32::max);
        let w = area.width as usize;
        let column = |sec: f32| ((sec / track.duration() * w as f32) as usize).min(w - 1);
        let (cursor, a, b) = (column(pos), column(t.a), column(t.b));
        let bars = [" ", "▁", "▂", "▃", "▄", "▅", "▆", "▇", "█"];
        let h = area.height - 1;
        self.paint(area, BAR);
        for i in 0..w {
            let x = area.x + i as u16;
            let start = i * peaks.len() / w;
            let end = ((i + 1) * peaks.len() / w).max(start + 1);
            let peak = peaks[start..end].iter().copied().fold(0_f32, f32::max);
            let units = ((peak / scale) * f32::from(h) * 8.).round() as u16;
            let color = if i < cursor {
                JADE
            } else if t.b > t.a && (a..=b).contains(&i) {
                LILAC
            } else {
                BLUE
            };
            for row in 0..h {
                let level = units.saturating_sub(row * 8).min(8) as usize;
                if i == cursor {
                    self.text(x, area.y + h - row, 1, "│", AMBER);
                } else if level != 0 {
                    self.text(x, area.y + h - row, 1, bars[level], color);
                } else if row == 0 {
                    self.text(x, area.y + h, 1, "─", RAIL);
                }
            }
        }
        self.text(area.x + cursor as u16, area.y, 1, "▼", AMBER);
        if t.a > 0. || t.b > 0. {
            self.text(area.x + a as u16, area.y, 1, "A", bold(LILAC));
        }
        if t.b > t.a {
            self.text(area.x + b as u16, area.y, 1, "B", bold(LILAC));
        }
    }
}
