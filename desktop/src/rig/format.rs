use super::*;
use rifflumen::session::PreparedTone;

pub(crate) const RATES: [u32; 3] = [44100, 48000, 96000];
pub(crate) const BUFFERS: [usize; 4] = [64, 128, 256, 512];

impl Rig {
    pub fn format_support(&self) -> [Option<bool>; 2] {
        let s = &self.session;
        [
            s.inputs()
                .get(s.input().index)
                .and_then(|d| d.supports(self.proposed)),
            s.outputs()
                .get(s.output().index)
                .and_then(|d| d.supports(self.proposed)),
        ]
    }

    pub fn format_issue(&self) -> Option<&'static str> {
        let f = self.proposed;
        if self.session.is_monitoring() {
            Some(self.text(
                "Stop monitoring before applying. Save any loop first.",
                "请先保存循环片段，再停止监听并应用。",
            ))
        } else if !RATES.contains(&f.rate) || !BUFFERS.contains(&f.size) {
            Some(self.text("Invalid audio format.", "无效的音频格式。"))
        } else if self.format_support().contains(&Some(false)) {
            Some(self.text(
                "This combination is outside the selected device range.",
                "当前组合超出了所选设备的支持范围。",
            ))
        } else {
            None
        }
    }

    pub(super) fn apply_format(&mut self) -> Result<()> {
        if let Some(issue) = self.format_issue() {
            return Err(issue.into());
        }
        let next = self.proposed;
        if next == self.session.format() {
            return Ok(());
        }
        let board = self.session.board().clone();
        self.prepare(
            move |_| PreparedTone::new(board, next),
            |r, tone| {
                r.session.apply_format(tone)?;
                r.calibration = Calibration::Idle;
                r.message = r.text("Audio format applied.", "音频格式已应用。").into();
                Ok(())
            },
        )
    }
}
