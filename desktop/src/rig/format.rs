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
        if self.recording() || self.session.transport().decoding() || self.hub.recovering() {
            Some(self.text(
                "Finish recording, loading or reconnecting first.",
                "请等待录音、载入或设备重连结束。",
            ))
        } else if self.session.loop_status().mode != rifflumen::practice::looper::Mode::Empty {
            Some(self.text(
                "Save your loop and stop monitoring before applying.",
                "请保存循环片段并停止监听后再应用。",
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
        let current = self.session.format();
        // Do not drop the working stream before we know the model loads.
        let expected = board.clone();
        self.prepare(
            move |_| PreparedTone::new(board, next),
            move |r, tone| {
                if r.page != Page::Audio
                    || r.proposed != next
                    || r.session.format() != current
                    || r.session.board() != &expected
                {
                    return Ok(());
                }
                if let Some(issue) = r.format_issue() {
                    return Err(issue.into());
                }
                let active = r.session.has_audio_output();
                if active {
                    r.session.stop()?;
                }
                r.session.apply_format(tone)?;
                r.hub.reset_watch();
                r.calibration = Calibration::Idle;
                r.message = if active {
                    r.text(
                        "Format applied. Check the interface and press Space to monitor.",
                        "格式已应用。请核对声卡，按空格恢复监听。",
                    )
                } else {
                    r.text("Audio format applied.", "音频格式已应用。")
                }
                .into();
                Ok(())
            },
        )
    }
}
