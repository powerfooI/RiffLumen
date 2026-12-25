use super::*;
use crate::rig::Command as Cmd;
use std::fs;

#[test]
fn corrupt_preferences_are_not_replaced_and_probe_requires_confirmation() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("studio-v1.json");
    fs::write(&path, "bad json")?;
    let mut r = open(dir.path());
    assert!(r.act(Action::Hub(Cmd::Layers)).is_err());
    assert_eq!(fs::read_to_string(&path)?, "bad json");
    assert!(!r.hub.prefs.layers);
    r.act(StudioSettings)?;
    assert!(r.page == Page::Hub(Panel::Settings));
    r.act(Action::Hub(Cmd::Show(Panel::Latency)))?;
    assert!(r.act(Action::Hub(Cmd::Probe)).is_err());
    assert!(!r.loading());
    r.act(Action::Hub(Cmd::Arm))?;
    r.act(Back)?;
    assert!(r.act(Listen).is_err());
    assert!(r.page == Page::Hub(Panel::Latency));
    assert!(!r.hub.armed && r.hub.loop_connected);
    r.act(Action::Hub(Cmd::Unplugged))?;
    assert!(!r.hub.loop_connected);
    Ok(())
}

#[test]
fn remove_requires_confirmation_preserves_the_pair_and_rejects_outside_paths() -> Result<()> {
    let temp = tempfile::tempdir()?;
    let mut r = open(temp.path());
    let folder = temp.path().join("takes");
    let dry = folder.join("1720000000000-dry.wav");
    let wet = folder.join("1720000000000-wet.wav");
    let layers = dry.with_extension("rlback");
    for p in [&dry, &wet, &layers] {
        fs::write(p, b"take")?;
    }
    assert!(r.select_take(folder.join("../outside-dry.wav")).is_err());
    r.select_take(dry.clone())?;
    r.rename_take("Bridge")?;
    r.act(Action::Hub(Cmd::Star))?;
    r.act(Action::Hub(Cmd::Assign(0)))?;
    r.act(Action::Hub(Cmd::Trash))?;
    assert!(dry.exists());
    r.act(Action::Hub(Cmd::Trash))?;
    assert!(!dry.exists() && !wet.exists() && !layers.exists());
    let destination = fs::read_dir(temp.path().join("Removed"))?
        .next()
        .unwrap()?
        .path();
    assert_eq!(fs::read_dir(destination)?.count(), 3);
    assert!(r.hub.compare[0].is_none() && r.hub.take(&dry).is_none());
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn four_tracks_preview_compare_export_and_reopen_project() -> Result<()> {
    use rifflumen::{practice::Track, session::PracticeControl as C};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..128 {
        driver.block(&[0.03; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    let path = tmp.path().join("tracks/backing.wav");
    let original = r.session.transport().last_take().unwrap().to_path_buf();
    fs::copy(&original, &path)?;
    r.session
        .cue_project(path.clone(), Track::load(&path, false)?)?;
    r.session.set_practice(C::Tempo, 80);
    r.session.set_practice(C::Speed, 70);
    r.session.set_practice(C::Pitch, 3);
    r.session.set_practice(C::Click, 25);
    r.session.set_region(0.05, 0.25)?;
    r.session.cue(0.12)?;
    driver.block(&[0.; 128]);
    r.new_project("Weekend")?;
    assert!(r.new_project("Weekend").is_err());
    r.act(Action::Hub(Cmd::Layers))?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..120 {
        driver.block(&[0.06; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    let dry = r.session.transport().last_take().unwrap().to_owned();
    assert!(dry.with_extension("rlback").exists());
    r.select_take(dry.clone())?;
    r.rename_take("Chorus 2")?;
    r.act(Action::Hub(Cmd::Star))?;
    r.act(Action::Hub(Cmd::Assign(0)))?;
    r.act(Action::Hub(Cmd::Solo(0)))?;
    assert_eq!(r.hub.mix.gain(0), 1.);
    r.act(Action::Hub(Cmd::Preview))?;
    settle(&mut r)?;
    for _ in 0..15 {
        driver.block(&[0.; 128]);
    }
    assert!(r.playing());
    assert!((r.session.playback_position() - 0.04).abs() < 0.001);
    r.act(Action::Hub(Cmd::Preview))?;
    driver.block(&[0.; 128]);
    assert!(!r.playing());
    assert!((r.session.playback_position() - 0.12).abs() < 0.001);
    assert_eq!(r.session.transport().path(), Some(path.as_path()));
    r.act(Action::Hub(Cmd::Compare(0)))?;
    settle(&mut r)?;
    for _ in 0..132 {
        driver.block(&[0.; 128]);
    }
    r.poll_devices()?;
    assert!(!r.playing() && r.hub.listening.is_none());
    r.act(Action::Hub(Cmd::Export(true)))?;
    settle(&mut r)?;
    let stems = r.hub.exported.as_ref().unwrap();
    assert_eq!(fs::read_dir(stems)?.count(), 4);
    r.session.stop()?;
    drop(driver);
    drop(r);
    let mut r = open(tmp.path());
    assert!(r.hub.prefs.layers);
    assert!(r.hub.take(&dry).unwrap().star);
    assert_eq!(r.hub.title(&dry), "Chorus 2");
    r.act(Action::Hub(Cmd::Recall(0)))?;
    settle(&mut r)?;
    assert!(!r.session.has_audio_output());
    assert_eq!(r.hub.related().count(), 1);
    assert_eq!(r.session.transport().mix().speed, 70);
    assert_eq!(r.session.transport().mix().bpm, 80);
    assert_eq!(r.session.transport().semitones(), 3);
    assert_eq!(r.session.transport().region(), (0.05, 0.25));
    assert_eq!(r.session.transport().path(), Some(path.as_path()));
    r.select_take(original)?;
    r.act(Action::Hub(Cmd::Export(false)))?;
    settle(&mut r)?;
    assert!(r.hub.exported.as_ref().unwrap().join("Mix.wav").is_file());
    Ok(())
}
