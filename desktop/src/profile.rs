//! Opt-in GPUI profile. No device discovery, external endpoints or user library.
mod usage;
use super::*;
use gpui::{AsyncApp, WindowHandle};
use rifflumen::{
    audio::OfflineDriver,
    practice::looper::{Action as Tape, Mode},
    preset::factory,
    session::Session,
};
use rig::FORMAT;
use serde_json::{json, Value};
use std::{
    sync::{
        atomic::{AtomicUsize, Ordering},
        mpsc,
    },
    thread,
};

pub(crate) static METER_DRAWS: AtomicUsize = AtomicUsize::new(0);
const BLOCK: f64 = FORMAT.size as f64 / FORMAT.rate as f64;

struct Sample {
    at: Instant,
    micros: f64,
    peak: f32,
}

// Repeat a one-second A2 pluck. The timer covers the actual input and output
// callback paths, excluding input synthesis, test peak checks and pacing.
fn play(mut driver: OfflineDriver, start: mpsc::Receiver<()>, seconds: u64) -> Vec<Sample> {
    let signal: Vec<_> = (0..FORMAT.rate)
        .map(|i| {
            let t = i as f32 / FORMAT.rate as f32;
            let phase = std::f32::consts::TAU * 110. * t;
            0.08 * (-3. * t).exp() * (phase.sin() + 0.3 * (2. * phase).sin())
        })
        .collect();
    let mut input = [0.; FORMAT.size];
    let mut samples = Vec::with_capacity(((seconds * 4 + 15) as f64 / BLOCK) as usize);
    let mut next = Instant::now();
    let step = Duration::from_secs_f64(BLOCK);
    let mut pos = 0;
    let mut playing = false;
    loop {
        match start.try_recv() {
            Ok(()) => playing = true,
            Err(mpsc::TryRecvError::Disconnected) => break,
            Err(mpsc::TryRecvError::Empty) => {}
        }
        if playing {
            for x in &mut input {
                *x = signal[pos];
                pos = (pos + 1) % signal.len();
            }
        }
        let at = Instant::now();
        let output = driver.block(&input);
        let micros = at.elapsed().as_secs_f64() * 1e6;
        let peak = output
            .as_flattened()
            .iter()
            .fold(0f32, |m, v| m.max(v.abs()));
        samples.push(Sample { at, micros, peak });
        // Don't replay an unbounded backlog after a pause or machine sleep.
        if at.duration_since(next) > Duration::from_millis(50) {
            next = at;
        }
        next += step;
        thread::sleep(next.saturating_duration_since(Instant::now()));
    }
    samples
}

struct Phase {
    name: &'static str,
    start: usage::Usage,
    end: usage::Usage,
}

impl Phase {
    async fn measure(name: &'static str, seconds: u64) -> Result<Self> {
        Timer::after(Duration::from_secs(1)).await;
        let start = usage::read()?;
        Timer::after(Duration::from_secs(seconds)).await;
        let end = usage::read()?;
        Ok(Self { name, start, end })
    }

    fn report(&self, samples: &[Sample]) -> Result<Value> {
        let seconds = (self.end.at - self.start.at).as_secs_f64();
        let draws = self.end.draws - self.start.draws;
        let mut report = json!({
            "phase": self.name, "seconds": seconds,
            "cpu_percent_one_core": (self.end.cpu - self.start.cpu).as_secs_f64() * 100. / seconds,
            "footprint_mib": self.end.footprint as f64 / 1048576.,
            "resident_mib": self.end.rss as f64 / 1048576.,
            "meter_draws": draws,
        });
        let mut peak = 0f32;
        let mut times: Vec<_> = samples
            .iter()
            .filter(|s| (self.start.at..self.end.at).contains(&s.at))
            .map(|s| {
                peak = peak.max(s.peak);
                s.micros
            })
            .collect();
        if !matches!(self.name, "idle" | "stopped") {
            if times.is_empty() {
                return Err("Missing monitor callbacks".into());
            }
            if peak > 1. || (self.name != "silent" && (peak <= 0. || draws == 0)) {
                return Err(format!(
                    "{} recorded peak {peak} and {draws} meter draws. Use --layout if the display is locked.",
                    self.name
                )
                .into());
            }
            times.sort_unstable_by(f64::total_cmp);
            report["callbacks"] = json!({
                "blocks": times.len(), "output_peak": peak,
                "p99_us": times[(times.len()*99).div_ceil(100)-1],
                "max_us": times.last(),
                "over_budget": times.iter().filter(|&&v| v > BLOCK*1e6).count(),
            });
        }
        Ok(report)
    }
}

async fn measure(
    window: WindowHandle<Studio>,
    seconds: u64,
    layout: bool,
    cx: &mut AsyncApp,
) -> Result<Value> {
    let draw = move |cx: &mut AsyncApp| {
        gpui::AnyWindowHandle::from(window).update(cx, |_, w, cx| w.draw(cx).clear())
    };
    if layout {
        draw(cx)?;
    }
    let mut phases = vec![Phase::measure("idle", seconds).await?];
    let driver = window.update(cx, |s, _, cx| -> Result<OfflineDriver> {
        let driver = s.rig.session.start_offline()?;
        s.sync(cx);
        Ok(driver)
    })??;
    let (start, rx) = mpsc::channel();
    let worker = thread::Builder::new()
        .name("offline-monitor".into())
        .spawn(move || play(driver, rx, seconds))?;
    phases.push(Phase::measure("silent", seconds).await?);
    start.send(())?;
    phases.push(Phase::measure("strike", seconds).await?);
    let act = |action, cx: &mut AsyncApp| -> Result<()> {
        window.update(cx, |s, _, cx| -> Result<()> {
            s.rig.act(action)?;
            s.sync(cx);
            Ok(())
        })?
    };
    act(Action::Tuner, cx)?;
    phases.push(Phase::measure("tuner", seconds).await?);
    act(Action::Loop(LoopCommand::Panel), cx)?;
    act(Action::Loop(LoopCommand::Pattern(3)), cx)?;
    let record = Action::Loop(LoopCommand::Tape(Tape::Record));
    act(record, cx)?;
    Timer::after(Duration::from_secs(2)).await;
    act(record, cx)?;
    phases.push(Phase::measure("loop_funk", seconds).await?);
    drop(start);
    let samples = worker.join().map_err(|_| "Monitor worker failed")?;
    let status = window
        .read_with(cx, |s, _| s.rig.session.monitor_status())?
        .ok_or("Monitor stopped")?;
    if status.xruns != 0 || status.tape.mode != Mode::Playing {
        return Err("Offline loop did not play cleanly".into());
    }
    act(Action::Listen, cx)?;
    act(Action::Back, cx)?;
    if layout {
        draw(cx)?;
    }
    phases.push(Phase::measure("stopped", seconds).await?);
    let rows: Vec<_> = phases
        .iter()
        .map(|p| p.report(&samples))
        .collect::<Result<_>>()?;
    Ok(json!({
        "version":1, "device_io":false, "debug":cfg!(debug_assertions),
        "render": if layout {"offscreen_layout"} else {"window"},
        "rate":FORMAT.rate, "block":FORMAT.size,"budget_us":BLOCK*1e6, "phases":rows,
    }))
}

pub fn run() -> Result<()> {
    let mut args = std::env::args().skip(2);
    let seconds = args
        .next()
        .map(|n| n.parse::<u64>())
        .transpose()?
        .unwrap_or(6);
    let mode = args.next();
    let layout = mode.as_deref() == Some("--layout");
    if !(1..=60).contains(&seconds) || (mode.is_some() && !layout) || args.next().is_some() {
        return Err("Use --profile [1-60 seconds per phase] [--layout]".into());
    }
    let home = tempfile::tempdir()?;
    let rig = Rig::attach(
        Session::new(factory(4), FORMAT, 0, vec![], vec![]),
        home.path().to_owned(),
        None,
        true,
    );
    let app = Application::new().with_assets(rifflumen_ui::BrandAssets);
    app.run(move |cx| {
        let window = open_studio(cx, rig, !layout);
        if layout {
            // An occluded window may not receive display callbacks. Build a
            // scene on meter changes only. This excludes Metal presentation.
            let meters = window.read(cx).unwrap().meters.clone();
            cx.observe(&meters, move |_, cx| {
                cx.defer(move |cx| {
                    let _ = gpui::AnyWindowHandle::from(window)
                        .update(cx, |_, w, cx| w.draw(cx).clear());
                });
            })
            .detach();
        } else {
            cx.activate(true);
        }
        // AppKit terminates the process inside the event loop. Emit the
        // result before quitting and fail closed on interrupted profiles.
        let (ok, completed) = mpsc::channel();
        let mut home = Some(home);
        cx.on_app_quit(move |_| {
            let dir = home.take();
            let success = completed.try_recv().is_ok();
            async move {
                drop(dir);
                if !success {
                    std::process::exit(1)
                }
            }
        })
        .detach();
        cx.spawn(async move |cx| {
            match measure(window, seconds, layout, cx).await {
                Ok(report) => {
                    println!("{report:#}");
                    let _ = ok.send(());
                }
                Err(error) => eprintln!("Profile failed: {error}"),
            }
            let _ = cx.update(|cx| cx.quit());
        })
        .detach();
    });
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reports_only_in_phase_callbacks_and_requires_visible_meter_updates() -> Result<()> {
        let origin = Instant::now();
        let snapshot = |second, draws| usage::Usage {
            at: origin + Duration::from_secs(second),
            cpu: Duration::from_millis(second * 100),
            footprint: 1 << 20,
            rss: 2 << 20,
            draws,
        };
        let mut phase = Phase {
            name: "strike",
            start: snapshot(1, 2),
            end: snapshot(2, 2),
        };
        let sample = |ms, micros| Sample {
            at: origin + Duration::from_millis(ms),
            micros,
            peak: 0.5,
        };
        let samples = [
            sample(999, 8000.),
            sample(1000, 50.),
            sample(1400, 3000.),
            sample(2000, 9000.),
        ];
        assert!(phase.report(&samples).is_err());
        phase.end.draws += 1;
        assert!(phase.report(&[]).is_err());
        let report = phase.report(&samples)?;
        assert_eq!(report["cpu_percent_one_core"], 10.);
        assert_eq!(report["footprint_mib"], 1.);
        assert_eq!(report["resident_mib"], 2.);
        assert_eq!(report["callbacks"]["blocks"], 2);
        assert_eq!(report["callbacks"]["p99_us"], 3000.);
        assert_eq!(report["callbacks"]["over_budget"], 1);
        Ok(())
    }
}
