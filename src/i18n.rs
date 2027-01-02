//! Shared frontend labels and diagnostics. Audio processing,
//! asset names, serialized presets and plug-in identifiers are locale independent.
mod catalog;
use crate::Result;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Language {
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
            _ => Err(format!("Unsupported language {tag:?}.").into()),
        }
    }

    pub fn toggle(&mut self) {
        *self = match self {
            Self::English => Self::Chinese,
            Self::Chinese => Self::English,
        }
    }

    /// Stable tag used by the session file, independent of the system locale.
    pub const fn code(self) -> &'static str {
        match self {
            Self::English => "en",
            Self::Chinese => "zh",
        }
    }

    /// Preserve native device, file and decoder diagnostics verbatim.
    pub fn describe(self, error: &(dyn std::error::Error + 'static)) -> String {
        use crate::Diagnostic::*;
        match error.downcast_ref::<crate::Diagnostic>() {
            #[cfg(windows)]
            Some(NoInput | NoOutput) => return self.asio_help().into(),
            Some(DecoderBusy) => return self.busy_loading().into(),
            Some(DecoderStopped) => return self.decoder_error().into(),
            Some(AnalysisFailed) => return self.match_failed().into(),
            Some(InvalidSession) => return self.session_invalid().into(),
            Some(CalibrationBypassed) => return self.turn_off_bypass().into(),
            Some(LoopNotEmpty) => return self.loop_delete().into(),
            Some(LoopDirection) => return self.loop_normal().into(),
            Some(PedalLimit) => return self.pedal_limit().into(),
            Some(ControllerConflict) => return self.cc_conflict().into(),
            Some(ScenesInUse) => return self.scene_keep().into(),
            Some(SetlistFull) => return self.list_full().into(),
            _ => {}
        }
        if self == Self::Chinese {
            match error.downcast_ref::<crate::Diagnostic>() {
                Some(ClipFormat(lo, hi)) => {
                    return format!("请使用 32–192 kHz 的单声道或立体声 WAV，时长 {lo}–{hi} 毫秒。")
                }
                Some(MatchRate(hz)) => return format!("两个 WAV 的采样率都应为 {hz} Hz。"),
                Some(MatchAlignment) => {
                    return "录音无法对齐。请使用有信号的同一段干声及其目标录音。".into()
                }
                Some(MatchDrift) => return "后段录音不同步，请使用同一次演奏的完整录音。".into(),
                Some(MatchQuiet) => return "录音电平过低，无法匹配响度。".into(),
                Some(MatchClipped) => {
                    return "干声或参考录音接近削波，请调低源头增益后重录。".into()
                }
                Some(ReferenceFormat) => return "请检查设备输入格式和当前采样率。".into(),
                Some(ReferenceTimeout) => return "采集超时，请检查干声通道后重新弹奏。".into(),
                Some(ReferenceInterrupted) => return "输入中断，已丢弃不完整的采样。".into(),
                Some(MatchPassage) => return "请在录音的前后两段都弹奏，并改变拨弦力度。".into(),
                Some(MatchPeak) => return "请降低效果链增益后重新分析。".into(),
                Some(PresetChanged) => return "原预设已被修改或移除，请另存副本。".into(),
                Some(PresetNameTaken) => return "这个名称已被使用，请换一个名称。".into(),
                Some(EmptySlot(n)) => return format!("User {n} 为空"),
                Some(CalibrationMonitorRequired) => return "请先开启监听再校准".into(),
                Some(PlaybackMonitorRequired) => return "请先开启监听再播放".into(),
                Some(TrackRequired) => return "请选择伴奏或录音".into(),
                Some(TakeRequired) => return "请先录音再重放干声".into(),
                Some(RecordingActive) => return "请先完成录音".into(),
                Some(LoopNotStopped) => return "请先停止循环再导出".into(),
                Some(BindingRequired) => return "请先绑定控制器再设置表情范围".into(),
                Some(EmptyScene) => return "空场景".into(),
                Some(MonitorRequired) => return "请先开启监听再录音".into(),
                Some(LowDiskSpace) => return "磁盘空间不足，请清理空间后再录音。".into(),
                Some(RecordingLimit) => return "已到达 WAV 文件大小上限，请开始新的录音。".into(),
                Some(DamagedRecording) => return "录音不完整或包含无效采样。".into(),
                Some(TrackRead) => return "曲目读取失败，播放已停止。请重新加载曲目。".into(),
                Some(StreamFailed) => return "设备音频流异常".into(),
                Some(CallbackTimeout) => return "等待设备回调超时".into(),
                Some(MonitorStopped) => return "音频流异常，已停止监听。请检查声卡。".into(),
                Some(InvalidInput) => return "无效输入设备".into(),
                Some(InvalidOutput) => return "无效输出设备".into(),
                #[cfg(windows)]
                Some(AsioPair) => return "输入和输出请选择同一个 ASIO 驱动。".into(),
                #[cfg(windows)]
                Some(AsioSwitch) => return "请先停止音频，再切换 ASIO 驱动。".into(),
                Some(NoInput) => return "没有可用输入设备".into(),
                Some(NoOutput) => return "没有可用输出设备".into(),
                Some(SwitchInput(e)) => {
                    return format!("输入切换失败，保留原设备。{}", self.describe(e.as_ref()))
                }
                Some(SwitchOutput(e)) => {
                    return format!("输出切换失败，保留原设备。{}", self.describe(e.as_ref()))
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
    use crate::Diagnostic;

    #[test]
    fn locale_tags_and_diagnostics_work_without_a_terminal() {
        assert_eq!(Language::parse("zh_CN.UTF-8").unwrap().code(), "zh");
        assert_eq!(Language::parse("en-GB").unwrap().code(), "en");
        assert!(Language::parse("fr").is_err());
        assert_eq!(
            Language::English.describe(&Diagnostic::MonitorRequired),
            "Start monitoring before recording."
        );
        assert_eq!(
            Language::Chinese.describe(&Diagnostic::MonitorRequired),
            "请先开启监听再录音"
        );
        assert_eq!(
            Language::Chinese.describe(&Diagnostic::InvalidSession),
            "会话文件无效"
        );
    }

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
