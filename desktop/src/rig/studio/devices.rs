use super::*;
use std::time::{Duration, SystemTime};

#[derive(Clone, Serialize, Deserialize, PartialEq)]
struct Route {
    input: String,
    output: String,
    channel: usize,
    pair: usize,
    rate: u32,
    size: usize,
}
#[derive(Clone, Serialize, Deserialize)]
pub(super) struct Delay {
    route: Route,
    ms: f32,
}

#[derive(Default)]
pub(super) struct Watch {
    last: Option<(Instant, (usize, usize))>,
    retry: Option<(Instant, u8)>,
    clock: Option<Instant>,
    wall: Option<SystemTime>,
    preview: bool,
    pub(super) exhausted: bool,
}
impl Watch {
    fn stalled(&mut self, now: Instant, wall: SystemTime, current: (usize, usize)) -> bool {
        // Instant may pause during system sleep. Recheck the device clock
        // immediately on a long wall gap, but keep a healthy stream running.
        let wake = self
            .wall
            .replace(wall)
            .and_then(|last| wall.duration_since(last).ok())
            .is_some_and(|gap| gap >= Duration::from_secs(5));
        if wake {
            self.clock = None;
        }
        if let Some((then, previous)) = self.last {
            if !wake && now.duration_since(then) < Duration::from_secs(2) {
                return false;
            }
            if previous.0 == current.0 || previous.1 == current.1 {
                return true;
            }
        }
        self.last = Some((now, current));
        false
    }
}
impl Hub {
    pub fn recovering(&self) -> bool {
        self.watch.retry.is_some()
    }
    pub(crate) fn reset_watch(&mut self) {
        self.watch = Watch::default();
        self.signals = Default::default();
        self.last_signal = None;
    }
}
impl Rig {
    pub fn can_check_output(&self) -> bool {
        let s = &self.session;
        self.page == Page::Hub(Panel::Setup)
            && !self.loading()
            && !s.has_audio_output()
            && !s.muted()
            && !self.hub.loop_connected
            && !self.hub.recovering()
            && !s.transport().decoding()
            && s.outputs()
                .get(s.output().index)
                .is_some_and(|d| d.supports(s.format()) != Some(false))
    }
    pub(super) fn check_output(&mut self) -> Result<()> {
        if !self.can_check_output() {
            return Err(self
                .text(
                    "Stop playback and check the output first.",
                    "请先停止播放并检查输出。",
                )
                .into());
        }
        let s = &self.session;
        let out = s.outputs()[s.output().index].clone();
        let pair = s.output().channel;
        let master = s.master_db();
        self.prepare(
            move |format| rifflumen::audio::check_output(&out, pair, format, master),
            |r, ()| {
                r.message = r
                    .text(
                        "Test finished. If silent, check the output pair and interface volume.",
                        "测试结束。若无声，请检查输出通道和声卡音量。",
                    )
                    .into();
                Ok(())
            },
        )?;
        self.hub.probing = true;
        Ok(())
    }

    pub fn recommended_format(&self) -> Option<Format> {
        let s = &self.session;
        let a = s.inputs().get(s.input().index)?;
        let b = s.outputs().get(s.output().index)?;
        let rate = if a.discovered_rate == b.discovered_rate
            && format::RATES.contains(&a.discovered_rate)
        {
            a.discovered_rate
        } else {
            48_000
        };
        [rate, 48_000, 44_100, 96_000]
            .into_iter()
            .flat_map(|rate| [128, 256, 512, 64].map(|size| Format { rate, size }))
            .find(|&f| a.supports(f) != Some(false) && b.supports(f) != Some(false))
    }

    pub fn detected_input(&self) -> Option<usize> {
        let Calibration::Ready(report) = self.calibration else {
            return None;
        };
        let s = &self.session;
        let input = s.inputs().get(s.input().index)?;
        let ch = (report.detected? as usize).checked_sub(1)?;
        (s.is_monitoring()
            && report.dry_peak < -50.
            && ch != s.input().channel
            && ch < input.channels)
            .then_some(ch)
    }

    fn route_id(&self) -> Option<Route> {
        let s = &self.session;
        let a = s.inputs().get(s.input().index)?;
        let b = s.outputs().get(s.output().index)?;
        Some(Route {
            input: a.hardware_id()?.into(),
            output: b.hardware_id()?.into(),
            channel: s.input().channel,
            pair: s.output().channel,
            rate: s.format().rate,
            size: s.format().size,
        })
    }
    pub fn delay(&self) -> Option<f32> {
        let delay = self.hub.prefs.delay.as_ref()?;
        (delay.route == self.route_id()? && (0.0..=500.).contains(&delay.ms)).then_some(delay.ms)
    }
    pub(super) fn measure_delay(&mut self) -> Result<()> {
        if self.page != Page::Hub(Panel::Latency)
            || !std::mem::take(&mut self.hub.armed)
            || self.session.has_audio_output()
            || self.session.transport().decoding()
        {
            return Err("Stop audio and confirm the loopback first".into());
        }
        self.writable_studio()?;
        self.hub.reset_watch();
        let route = self
            .route_id()
            .ok_or("Select input and output devices first")?;
        let s = &self.session;
        let a = s.inputs()[s.input().index].clone();
        let b = s.outputs()[s.output().index].clone();
        self.prepare(
            move |format| {
                let ms = rifflumen::audio::latency::measure(
                    &a,
                    &b,
                    (route.channel, route.pair * 2),
                    format,
                )?;
                Ok(Delay { route, ms })
            },
            |r, delay| {
                r.save_studio(|p| p.delay = Some(delay))?;
                r.message = r
                    .text(
                        "Measured. Disconnect the loopback cable before monitoring.",
                        "测量完成，请拔掉回路线再监听。",
                    )
                    .into();
                Ok(())
            },
        )?;
        self.hub.probing = true;
        Ok(())
    }

    pub(super) fn scan_devices(&mut self) -> Result<()> {
        self.session.refresh_devices(false)?;
        self.calibration = Calibration::Idle;
        self.hub.reset_watch();
        self.message = self
            .text(
                "Devices refreshed. Check both channels above.",
                "已刷新设备，请检查顶部输入输出通道。",
            )
            .into();
        Ok(())
    }

    // Do not switch to the system microphone, re-arm a recorder or restart
    // a loud patch after wake. Rediscover only the same physical route.
    pub fn poll_devices(&mut self) -> Result<bool> {
        let now = Instant::now();
        if self.hub.listening.is_some() && self.page != Page::Hub(Panel::Mixer) {
            self.stop_sample()?;
            return Ok(true);
        }
        self.check_stream(now, self.session.stream_progress())
    }

    fn check_stream(&mut self, now: Instant, progress: Option<(usize, usize)>) -> Result<bool> {
        let preview = !self.session.is_monitoring();
        let watch = &mut self.hub.watch;
        let mut lost = false;
        if let Some(current) = progress {
            watch.retry = None;
            lost = watch.stalled(now, SystemTime::now(), current);
            if watch.clock.is_none_or(|t| now >= t) {
                watch.clock = Some(now + Duration::from_secs(4));
                let s = &self.session;
                let different = |rate: u32| rate != s.format().rate;
                lost |= s
                    .outputs()
                    .get(s.output().committed().0)
                    .and_then(|d| d.nominal_rate(false))
                    .is_some_and(different)
                    || (s.is_monitoring()
                        && s.inputs()
                            .get(s.input().committed().0)
                            .and_then(|d| d.nominal_rate(true))
                            .is_some_and(different));
            }
        } else {
            watch.wall = None;
            watch.last = None;
            watch.clock = None;
        }
        let status = if lost {
            self.session.stop()
        } else {
            self.session.poll()
        };
        // Output-only previews drain the last device buffer in Session::poll.
        // Preserve file errors instead of treating them as disconnected devices.
        let read_error = status.as_ref().is_err_and(|e| {
            matches!(
                e.downcast_ref::<rifflumen::Diagnostic>(),
                Some(rifflumen::Diagnostic::TrackRead)
            )
        });
        if self.hub.listening.is_some()
            && !lost
            && (read_error
                || (status.is_ok()
                    && !self.session.is_playing()
                    && (self.session.is_monitoring() || !self.session.has_audio_output())))
        {
            self.stop_sample()?;
            return status.map(|_| true);
        }
        if lost
            || (progress.is_some()
                && status.is_err()
                && !read_error
                && !self.session.has_audio_output())
        {
            self.calibration = Calibration::Idle;
            self.hub.watch = Watch {
                preview,
                retry: Some((now + Duration::from_secs(1), 15)),
                ..Default::default()
            };
            self.set_page(Page::Hub(Panel::Setup));
            self.message = self
                .text(
                    "Stream interrupted. Searching for the same devices…",
                    "音频中断，正在查找原设备…",
                )
                .into();
            status?;
            return Ok(true);
        }
        status?;
        if let Some((next, left)) = watch.retry {
            if now >= next && !self.loading() && !self.session.has_audio_output() {
                self.hub.watch.retry = None;
                let restored = if self.hub.watch.preview {
                    self.session.recover_preview_output()
                } else {
                    self.session.refresh_devices(true)
                };
                if restored.unwrap_or(false) {
                    self.message = if self.hub.watch.preview {
                        self.text(
                            "Output restored. Press Play to resume.",
                            "已找回输出设备，按播放继续。",
                        )
                    } else {
                        self.text(
                            "Devices restored. Press Space to monitor.",
                            "已找回原设备，按空格恢复监听。",
                        )
                    }
                    .into();
                } else if left > 1 {
                    self.hub.watch.retry = Some((now + Duration::from_secs(2), left - 1));
                    return Ok(false);
                } else {
                    self.hub.watch.exhausted = true;
                    self.message = self
                        .text(
                            "Check your devices and sample rate, then rescan.",
                            "请核对声卡连接与采样率，再刷新设备。",
                        )
                        .into();
                }
                return Ok(true);
            }
        }
        Ok(false)
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[cfg(feature = "profiling")]
    #[test]
    fn wake_with_frozen_input_finishes_recording_and_requires_manual_restart() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut r = Rig::attach(
            Session::new(factory(0), FORMAT, 0, vec![], vec![]),
            tmp.path().to_owned(),
            None,
            false,
        );
        let mut driver = r.session.start_offline()?;
        r.act(Action::PracticeCommand(Jam::Record))?;
        for _ in 0..128 {
            driver.block(&[0.01; 128]);
        }
        let now = Instant::now();
        r.check_stream(now, Some((120, 120)))?;
        r.hub.watch.wall = Some(SystemTime::now() - Duration::from_secs(20));
        assert!(r.check_stream(now, Some((120, 140)))?);
        assert!(r.hub.recovering() && r.page == Page::Hub(Panel::Setup));
        assert!(!r.recording() && !r.session.has_audio_output());
        assert!(r.session.transport().last_take().unwrap().is_file());
        r.poll_devices()?;
        assert!(!r.recording() && !r.session.has_audio_output());
        Ok(())
    }

    #[test]
    fn either_frozen_callback_is_detected_but_sleep_with_progress_is_fine() {
        let mut watch = Watch::default();
        let now = Instant::now();
        let wall = SystemTime::now();
        let soon = now + Duration::from_millis(200);
        assert!(!watch.stalled(now, wall, (12, 14)));
        assert!(!watch.stalled(soon, wall, (12, 14)));
        watch.clock = Some(now + Duration::from_secs(4));
        let wake = wall + Duration::from_secs(500);
        assert!(!watch.stalled(soon, wake, (14, 15)));
        assert!(watch.clock.is_none());
        assert!(watch.stalled(now + Duration::from_secs(3), wake, (14, 90)));
        assert!(watch.stalled(soon, wake + Duration::from_secs(8), (15, 15)));
    }
}
