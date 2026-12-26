// Compiled as the profile entry point only in the disposable capture workspace.
use super::*;
use rifflumen::{practice::Track, preset::factory, session::Session};
use std::sync::atomic::AtomicUsize;

pub(crate) static METER_DRAWS: AtomicUsize = AtomicUsize::new(0);

pub fn run() -> Result<()> {
    let home = PathBuf::from(std::env::var_os("RL_HOME").ok_or("Missing capture directory")?);
    library::initialize(&home)?;
    let language = match std::env::var("RL_LANG")?.as_str() {
        "zh" => Language::Chinese,
        "en" => Language::English,
        _ => return Err("Unknown language".into()),
    };
    let board = match std::env::var_os("RL_PRESET") {
        Some(path) => library::load(&PathBuf::from(path))?,
        None => factory(4),
    };
    let mut session = Session::new(board, rig::FORMAT, 0, vec![], vec![]);
    if let Some(path) = std::env::var_os("RL_TRACK")
        .filter(|_| std::env::var_os("RL_REFERENCE").is_none())
        .map(PathBuf::from)
    {
        let audio = Track::load(&path, false)?;
        session.cue_project(path, audio)?;
    }
    if let Ok(cue) = std::env::var("RL_CUE") {
        session.cue(cue.parse()?)?;
    }
    let mut rig = Rig::attach(session, home, Some(language), true);
    use rig::{Command::Show, Panel};
    match std::env::var("RL_PAGE")?.as_str() {
        "setup" => rig.act(Action::Hub(Show(Panel::Setup)))?,
        "settings" => rig.act(Action::Hub(Show(Panel::Settings)))?,
        "recovery" => rig.act(Action::Hub(Show(Panel::Recovery)))?,
        "practice" => rig.act(Action::Practice)?,
        "tuner" => rig.act(Action::Tuner)?,
        page @ ("match" | "usb" | "listen" | "blind") => {
            use rig::{Cue, MatchMode};
            rig.act(Action::Stage(Cue::Compare))?;
            rig.act(Action::Stage(Cue::ToneMatch))?;
            if page != "usb" {
                rig.act(Action::Stage(Cue::MatchSource(MatchMode::Reference)))?;
                for (target, key) in [(false, "RL_TRACK"), (true, "RL_REFERENCE")] {
                    rig.match_file(target, std::env::var_os(key).ok_or("Missing WAV")?.into());
                }
                rig.act(Action::Stage(Cue::AnalyzeMatch))?;
                let start = std::time::Instant::now();
                while rig.loading() {
                    if start.elapsed().as_secs() > 30 {
                        return Err("Analysis timed out".into());
                    }
                    rig.poll_library()?;
                    std::thread::sleep(std::time::Duration::from_millis(10));
                }
                rig.match_report().ok_or("No measurement")?;
                if page != "match" {
                    rig.act(Action::Stage(Cue::Review(rig::ListenCommand::Panel)))?;
                    if page == "blind" {
                        rig.act(Action::Stage(Cue::Review(rig::ListenCommand::Blind)))?;
                    }
                }
            } else {
                // Layout only. The review library has no devices.
                rig.act(Action::Stage(Cue::MatchSource(MatchMode::Usb)))?;
            }
        }
        "board" => {}
        _ => return Err("Unknown page".into()),
    }
    Application::new()
        .with_assets(rifflumen_ui::BrandAssets)
        .run(move |cx| {
            let window = open_studio(cx, rig, false);
            cx.spawn(async move |cx| {
                Timer::after(Duration::from_millis(350)).await;
                if let Err(error) = gpui::AnyWindowHandle::from(window).update(cx, |_, w, cx| {
                    w.draw(cx).clear();
                    w.present();
                }) {
                    eprintln!("Capture failed: {error}");
                    std::process::exit(1);
                }
                let _ = cx.update(|cx| cx.quit());
            })
            .detach();
        });
    Ok(())
}
