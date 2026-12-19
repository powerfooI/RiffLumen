//! The CLI and each terminal session own their language. Audio processing,
//! asset names, serialized presets and plug-in identifiers are locale independent.
mod catalog;
use rifflumen::{session::MASTER_LIMIT_DB, Result};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Language {
    #[default]
    English,
    Chinese,
}

impl Language {
    pub fn parse(tag: &str) -> Result<Self> {
        let primary = tag.trim().split(['-', '_', '.']).next().unwrap_or_default();
        match primary.to_ascii_lowercase().as_str() {
            "en" => Ok(Self::English),
            "zh" => Ok(Self::Chinese),
            _ => Err(format!("Unsupported language {tag:?}. Use --lang en or --lang zh.").into()),
        }
    }

    pub fn toggle(&mut self) {
        *self = match self {
            Self::English => Self::Chinese,
            Self::Chinese => Self::English,
        }
    }

    pub fn help(self) -> String {
        match self {
            Self::English => format!(include_str!("i18n/help.en.txt"), limit = MASTER_LIMIT_DB),
            Self::Chinese => format!(include_str!("i18n/help.zh.txt"), limit = MASTER_LIMIT_DB),
        }
    }

    /// Preserve native device, file and decoder diagnostics verbatim.
    pub fn describe(self, error: &(dyn std::error::Error + 'static)) -> String {
        use rifflumen::Diagnostic::*;
        match error.downcast_ref::<rifflumen::Diagnostic>() {
            Some(DecoderBusy) => return self.busy_loading().into(),
            Some(DecoderStopped) => return self.decoder_error().into(),
            Some(AnalysisFailed) => return self.match_failed().into(),
            Some(EmptySlot(n)) if self == Self::English => {
                return format!("User {n} is empty. Press S, then Tab to select a slot.")
            }
            Some(CalibrationBypassed) => return self.turn_off_bypass().into(),
            Some(CalibrationMonitorRequired) => return self.monitor_calibrate().into(),
            Some(PlaybackMonitorRequired) => return self.monitor_first().into(),
            Some(TrackRequired) => return self.choose_track().into(),
            Some(TakeRequired) => return self.record_first().into(),
            Some(RecordingActive) => return self.finish_take().into(),
            Some(LoopNotEmpty) => return self.loop_delete().into(),
            Some(LoopNotStopped) => return self.loop_save().into(),
            Some(LoopDirection) => return self.loop_normal().into(),
            Some(PedalLimit) => return self.pedal_limit().into(),
            Some(BindingRequired) => return self.cc_first().into(),
            Some(ControllerConflict) => return self.cc_conflict().into(),
            Some(EmptyScene) => return self.scene_empty().into(),
            Some(ScenesInUse) => return self.scene_keep().into(),
            Some(SetlistFull) => return self.list_full().into(),
            Some(MonitorRequired) => return self.monitor_record().into(),
            _ => {}
        }
        if self == Self::Chinese {
            match error.downcast_ref::<rifflumen::Diagnostic>() {
                Some(EmptySlot(n)) => return format!("User {n} 为空，按 S 再用 Tab 选择槽位"),
                Some(TrackRead) => return "曲目读取失败，播放已停止。请重新加载曲目。".into(),
                Some(StreamFailed) => return "设备音频流异常".into(),
                Some(CallbackTimeout) => return "等待设备回调超时".into(),
                Some(MonitorStopped) => return "音频流异常，已停止监听。请检查声卡。".into(),
                Some(InvalidInput) => return "无效输入设备".into(),
                Some(InvalidOutput) => return "无效输出设备".into(),
                Some(NoInput) => return "没有可用输入设备".into(),
                Some(NoOutput) => return "没有可用输出设备".into(),
                Some(SwitchInput(e)) => {
                    return format!("输入切换失败，保留原设备 · {}", self.describe(e.as_ref()))
                }
                Some(SwitchOutput(e)) => {
                    return format!("输出切换失败，保留原设备 · {}", self.describe(e.as_ref()))
                }
                _ => {}
            }
        }
        error.to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::Language;
    use rifflumen::Diagnostic;

    #[test]
    fn device_errors_keep_their_underlying_details() {
        let failure = Diagnostic::SwitchInput(Diagnostic::CallbackTimeout.into());
        let en = Language::English.describe(&failure);
        let zh = Language::Chinese.describe(&failure);
        assert!(en.contains("previous device") && en.contains("Timed out"));
        assert!(zh.contains("保留原设备") && zh.contains("超时"));
        let driver = Diagnostic::SwitchOutput("driver code 17".into());
        assert!(Language::Chinese
            .describe(&driver)
            .ends_with("driver code 17"));
    }
}
