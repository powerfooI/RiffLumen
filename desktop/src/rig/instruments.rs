use super::*;
use rifflumen::session::InstrumentTone;

#[derive(Clone, Copy)]
pub enum InstrumentEdit {
    Save,
    Rename(usize),
    Update(usize),
    Remove(usize),
    Bind(usize),
    Unbind(usize),
    CaptureChain(usize),
    ClearChain(usize),
}

impl Rig {
    pub fn inspected_instrument(&self) -> Option<usize> {
        let bank = &self.shelf.instruments;
        self.instrument_focus
            .filter(|&i| i < bank.entries().len())
            .or_else(|| bank.selected())
            .or_else(|| (!bank.entries().is_empty()).then_some(0))
    }

    pub(super) fn load_instrument(&mut self, i: usize) -> Result<()> {
        let bank = &mut self.shelf.instruments;
        let entry = bank.entries().get(i).ok_or("Unknown instrument")?;
        if entry.tone == InstrumentTone::Keep {
            bank.load(&mut self.session, i)?;
            self.instrument_focus = Some(i);
            self.calibration = Calibration::Idle;
            return Ok(());
        }
        let entry = entry.clone();
        self.prepare(
            move |format| entry.prepare(format),
            move |r, ready| {
                r.shelf
                    .instruments
                    .load_prepared(&mut r.session, i, ready)?;
                r.instrument_focus = Some(i);
                r.calibration = Calibration::Idle;
                r.recall_entry(r.session.source().cloned());
                Ok(())
            },
        )
    }

    pub fn instrument_prompt(
        &self,
        edit: InstrumentEdit,
    ) -> Option<(String, String, Option<String>)> {
        use InstrumentEdit::*;
        let bank = &self.shelf.instruments;
        let name = |i: usize| bank.entries().get(i).map(|e| e.name.clone());
        Some(match edit {
            Save => {
                let base = self.text("Guitar", "吉他");
                let next = (1..)
                    .map(|n| format!("{base} {n:02}"))
                    .find(|s| bank.accepts(s, None))?;
                (
                    self.text("Save instrument", "保存乐器档案").into(),
                    self.text(
                        "Save input trim, compensation EQ and active locks. Keep the current tone.",
                        "保存输入增益、补偿 EQ 和全局锁定项。默认保留当前音色。",
                    )
                    .into(),
                    Some(next),
                )
            }
            Bind(i) => (
                self.text("Link default preset?", "绑定默认预设？").into(),
                format!("{}  ·  {}\n{}", name(i)?, self.session.saved().name,
                    self.text("Load the saved preset with this instrument. Unsaved edits are excluded.",
                        "调用这把琴时载入已保存的版本，不含未保存的编辑。")),
                None,
            ),
            Unbind(i) => (
                self.text("Unlink preset?", "解除预设绑定？").into(),
                format!("{}  ·  {}", name(i)?, self.text("The original preset is kept.", "保留原预设文件。")), None,
            ),
            CaptureChain(i) => (
                self.text("Save instrument chain?", "保存专属效果器链？").into(),
                format!("{}  ·  {}\n{}", name(i)?, self.session.board().name,
                    self.text("Replace the private chain with the current board and load it on recall. Keep referenced files in place.",
                        "用当前面板覆盖专属链，调用时自动载入。请保留引用的 NAM 和 IR 文件。")),
                None,
            ),
            ClearChain(i) => (
                self.text("Delete instrument chain?", "删除专属效果器链？").into(),
                format!("{}  ·  {}", name(i)?, self.text("Keep the current board and the original files.", "保留当前面板与原始文件。")), None,
            ),
            Rename(i) => (
                self.text("Rename instrument", "重命名乐器").into(),
                self.text(
                    "Use a unique name, up to 48 characters.",
                    "使用不重复的名称，最多 48 个字符。",
                )
                .into(),
                Some(name(i)?),
            ),
            Update(i) => (
                self.text("Update instrument?", "更新乐器档案？").into(),
                format!(
                    "{}  ·  {}",
                    name(i)?,
                    self.text(
                        "Update input, EQ and locks. Keep the saved preset link and chain.",
                        "仅更新输入、补偿 EQ 和锁定项，保留默认预设与专属链。"
                    )
                ),
                None,
            ),
            Remove(i) => (
                self.text("Delete instrument?", "删除乐器档案？").into(),
                format!(
                    "{}  ·  {}",
                    name(i)?,
                    self.text(
                        "Current monitoring settings will stay in place.",
                        "当前监听设置会保留。"
                    )
                ),
                None,
            ),
        })
    }

    pub fn edit_instrument(&mut self, edit: InstrumentEdit, text: &str) -> Result<()> {
        use InstrumentEdit::*;
        if self.page != Page::Instruments
            || self.needs_recovery()
            || self.loading()
            || self.audition.is_some()
        {
            return Err(self
                .text("Open Instruments first.", "请先打开乐器档案。")
                .into());
        }
        let name = text.trim();
        let except = if let Rename(i) = edit { Some(i) } else { None };
        if matches!(edit, Save | Rename(_)) && !self.shelf.instruments.accepts(name, except) {
            return Err(self
                .text(
                    "Choose a unique name of 1–48 characters.",
                    "请输入不重复的名称，限 1 至 48 个字符。",
                )
                .into());
        }
        let bank = &mut self.shelf.instruments;
        match edit {
            Save => {
                bank.save(&mut self.session, name)?;
                self.instrument_focus = bank.selected();
            }
            Bind(i) => {
                let source = self
                    .session
                    .source()
                    .cloned()
                    .ok_or("Choose a saved preset first")?;
                bank.bind_preset(i, Some(source))?;
            }
            Unbind(i) => bank.bind_preset(i, None)?,
            CaptureChain(i) => bank.store_chain(i, &self.session)?,
            ClearChain(i) => bank.clear_chain(i)?,
            Rename(i) => bank.rename(i, name)?,
            Update(i) => bank.update(&mut self.session, i)?,
            Remove(i) => {
                bank.remove(i)?;
                self.instrument_focus = bank.selected();
            }
        }
        self.message.clear();
        self.schedule_levels(false);
        self.checkpoint(true)
    }
}
