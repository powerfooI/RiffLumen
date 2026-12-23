use super::*;

#[derive(Clone, Copy)]
pub enum InstrumentEdit {
    Save,
    Rename(usize),
    Update(usize),
    Remove(usize),
}

impl Rig {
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
                        "Save and lock the current input trim and active overrides.",
                        "保存并锁定当前输入增益及已开启的全局设置。",
                    )
                    .into(),
                    Some(next),
                )
            }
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
                        "Replace stored settings with current controls.",
                        "用当前设置覆盖已保存的档案。"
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
            Save => bank.save(&mut self.session, name)?,
            Rename(i) => bank.rename(i, name)?,
            Update(i) => bank.update(&mut self.session, i)?,
            Remove(i) => bank.remove(i)?,
        }
        self.message.clear();
        self.schedule_levels(false);
        self.checkpoint(true)
    }
}
