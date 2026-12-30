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
        None if std::env::var("RL_PAGE")?.as_str() == "setup" => factory(0),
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
    let mut rig = Rig::attach(session, home.clone(), Some(language), true);
    use rig::{Command::Show, Panel};
    match std::env::var("RL_PAGE")?.as_str() {
        page @ ("packs" | "pack-install") => {
            use rig::{PackCommand, PreviewCommand};
            let settle = |r: &mut Rig| -> Result<()> {
                while r.loading() || r.browser.scanning() || r.preview.preparing() {
                    r.poll_library()?;
                    std::thread::sleep(std::time::Duration::from_millis(5));
                }
                Ok(())
            };
            rig.act(Action::Packs(PackCommand::Show))?;
            rig.import_pack(std::env::var_os("RL_PACK").ok_or("Missing ZIP")?.into())?;
            settle(&mut rig)?;
            if page == "packs" {
                rig.act(Action::Packs(PackCommand::Confirm))?;
                settle(&mut rig)?;
                rig.entries.first().ok_or("No preset in installed pack")?;
                let candidate = (rig.entries.len() - 1).min(2);
                rig.act(Action::Preview(PreviewCommand::Inspect(candidate)))?;
                settle(&mut rig)?;
                rig.preview.ready.as_ref().ok_or("No preview")?;
            }
        }
        "setup" => rig.act(Action::Hub(Show(Panel::Setup)))?,
        "settings" => rig.act(Action::Hub(Show(Panel::Settings)))?,
        "recovery" => rig.act(Action::Hub(Show(Panel::Recovery)))?,
        "practice" => rig.act(Action::Practice)?,
        "edited" => {
            rig.act(Action::SetValue(0, 67))?;
            rig.act(Action::SetValue(2, 56))?;
        }
        "format" => {
            rig.act(Action::Audio)?;
            rig.act(Action::DraftFormat(rifflumen::Format {rate: 48000, size: 256}))?;
        }
        "live" => {
            use rig::Cue;
            rig.act(Action::Stage(Cue::Seed))?;
            rig.act(Action::Stage(Cue::Append))?;
            for i in [2, 6] {
                rig.session.recall(factory(i))?;
                rig.act(Action::Stage(Cue::Append))?;
            }
            rig.act(Action::Stage(Cue::LoadSong(0)))?;
            rig.act(Action::Stage(Cue::Live))?;
            rig.set_tempo("112")?;
        }
        page @ ("mixer" | "passages" | "versions" | "resume") => {
            use rifflumen::session::PracticeControl;
            use rig::{Command, Jam};
            let mut driver = rig.session.start_offline()?;
            rig.act(Action::Hub(Command::Layers))?;
            rig.act(Action::PracticeCommand(Jam::Record))?;
            for n in 0..4500 {
                let signal = std::array::from_fn::<_, 128, _>(|i| {
                    let t = (128 * n + i) as f32 / 48000.;
                    0.06 * (t * 110. * std::f32::consts::TAU).sin() * (-7. * (t % 0.5)).exp()
                });
                driver.block(&signal);
            }
            rig.act(Action::PracticeCommand(Jam::Record))?;
            rig.session.stop()?;
            let dry = rig.session.transport().last_take().unwrap().to_owned();
            if page == "passages" || page == "resume" {
                let path = rig.practice_home().join("tracks/Studio DI.wav");
                std::fs::copy(&dry, &path)?;
                let track = Track::load(&path, false)?;
                rig.session.cue_project(path, track)?;
                rig.act(Action::Practice)?;
                for (i, speed) in [65, 80].into_iter().enumerate() {
                    let a = 1. + 4. * i as f32;
                    rig.session.set_region(a, a + 3.)?;
                    rig.session.set_practice(PracticeControl::Speed, speed);
                    rig.act(Action::Hub(Command::Passage(i, false)))?;
                }
                rig.act(Action::Hub(Command::Ladder))?;
                if page == "resume" {
                    rig.new_project("Midnight Blues")?;
                    let mut player = rig.session.start_offline()?;
                    rig.act(Action::PracticeCommand(Jam::Record))?;
                    for _ in 0..256 {
                        player.block(&[0.; 128]);
                    }
                    rig.act(Action::PracticeCommand(Jam::Record))?;
                    rig.session.stop()?;
                    rig.select_take(rig.session.transport().last_take().unwrap().to_owned())?;
                    rig.rename_take("Bridge 01")?;
                    rig.finish()?;
                    drop(rig);
                    rig = Rig::attach(Session::new(factory(4), rig::FORMAT, 0, vec![], vec![]),home,Some(language),false);
                    rig.act(Action::Hub(Show(Panel::Projects)))?;
                    rig.message.clear();
                }
            } else {
                rig.select_take(dry)?;
                rig.rename_take("Studio DI")?;
                rig.session.recall(factory(1))?;
                rig.act(Action::Hub(Command::Reamp))?;
                while rig.loading() {
                    rig.poll_library()?;
                    std::thread::sleep(std::time::Duration::from_millis(8));
                }
                if page == "versions" {
                    rig.note_take(rig.text("Less drive for the verse", "主歌降低增益"))?;
                    rig.act(Action::Hub(Command::Star))?;
                    rig.session.recall(factory(2))?;
                    rig.act(Action::Hub(Command::Reamp))?;
                    while rig.loading() {
                        rig.poll_library()?;
                        std::thread::sleep(std::time::Duration::from_millis(8));
                    }
                    rig.note_take(rig.text("Lead with delay", "主音加延迟"))?;
                    rig.act(Action::Hub(Show(Panel::Versions)))?;
                }
                // Capture the steady state after the success toast.
                rig.message.clear();
            }
        }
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
