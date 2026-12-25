use super::*;
use std::time::Duration;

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
}
impl Watch {
    fn stalled(&mut self, now: Instant, current: (usize, usize)) -> bool {
        if let Some((then, previous)) = self.last {
            if now.duration_since(then) < Duration::from_secs(2) {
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
    }
}
impl Rig {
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
        let progress = self.session.stream_progress();
        let watch = &mut self.hub.watch;
        let mut lost = false;
        if let Some(current) = progress {
            watch.retry = None;
            lost = watch.stalled(now, current);
            if watch.clock.is_none_or(|t| now >= t) {
                watch.clock = Some(now + Duration::from_secs(4));
                let s = &self.session;
                let different = |rate: u32| rate != s.format().rate;
                lost |= s
                    .outputs()
                    .get(s.output().index)
                    .and_then(|d| d.nominal_rate(false))
                    .is_some_and(different)
                    || (s.is_monitoring()
                        && s.inputs()
                            .get(s.input().index)
                            .and_then(|d| d.nominal_rate(true))
                            .is_some_and(different));
            }
        } else {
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
        if self.hub.listening.is_some()
            && !lost
            && (status.as_ref().is_err_and(|e| {
                matches!(
                    e.downcast_ref::<rifflumen::Diagnostic>(),
                    Some(rifflumen::Diagnostic::TrackRead)
                )
            }) || (status.is_ok()
                && !self.session.is_playing()
                && (self.session.is_monitoring() || !self.session.has_audio_output())))
        {
            self.stop_sample()?;
            return status.map(|_| true);
        }
        if lost || (progress.is_some() && status.is_err() && !self.session.has_audio_output()) {
            self.hub.watch = Watch {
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
                if self.session.refresh_devices(true).unwrap_or(false) {
                    self.message = self
                        .text(
                            "Route restored. Check the format before resuming.",
                            "已找回原设备，请核对音频格式后恢复监听。",
                        )
                        .into();
                } else if left > 1 {
                    self.hub.watch.retry = Some((now + Duration::from_secs(2), left - 1));
                    return Ok(false);
                } else {
                    self.message = self
                        .text(
                            "Reconnect your interface and rescan.",
                            "请重新连接声卡并刷新设备。",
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
    #[test]
    fn either_frozen_callback_is_detected_but_sleep_with_progress_is_fine() {
        let mut watch = Watch::default();
        let now = Instant::now();
        assert!(!watch.stalled(now, (12, 14)));
        assert!(!watch.stalled(now + Duration::from_millis(200), (12, 14)));
        assert!(!watch.stalled(now + Duration::from_secs(500), (14, 15)));
        assert!(watch.stalled(now + Duration::from_secs(503), (14, 90)));
    }
}
