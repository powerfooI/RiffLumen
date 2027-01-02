use super::*;
use crate::rig::Command as Cmd;
use std::fs;

#[test]
fn back_from_each_settings_tab_returns_to_settings_then_the_board() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let selected = r.selected;
    let settings = Page::Hub(Panel::Settings);
    for (action, tab) in [
        (
            Action::Hub(Cmd::Show(Panel::Setup)),
            Page::Hub(Panel::Setup),
        ),
        (Audio, Page::Audio),
        (
            Action::Hub(Cmd::Show(Panel::Latency)),
            Page::Hub(Panel::Latency),
        ),
        (Instruments, Page::Instruments),
        (Locks, Page::Locks),
    ] {
        r.act(StudioSettings)?;
        assert!(r.page == settings);
        r.act(action)?;
        assert!(r.page == tab);
        r.act(Back)?;
        assert!(r.page == settings);
        r.act(Back)?;
        assert!(r.page == Page::Parameters);
        assert_eq!(r.selected, selected);
    }
    Ok(())
}

#[test]
fn settings_tabs_are_peers_and_diagnostics_returns_to_its_caller() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(StudioSettings)?;
    r.act(Audio)?;
    r.act(Instruments)?;
    r.act(Diagnostics)?;
    r.act(Back)?;
    assert!(r.page == Page::Instruments);
    r.act(Back)?;
    assert!(r.page == Page::Hub(Panel::Settings));
    r.act(Locks)?;
    r.act(StudioSettings)?;
    assert!(r.page == Page::Parameters);
    r.act(Diagnostics)?;
    r.act(Back)?;
    assert!(r.page == Page::Parameters);
    Ok(())
}

#[test]
fn practice_panels_go_back_one_level_and_keep_settings_separate() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Practice)?;
    for panel in [Panel::Projects, Panel::Recovery] {
        r.act(Action::Hub(Cmd::Show(panel)))?;
        settle(&mut r)?;
        assert!(r.page == Page::Hub(panel));
        r.act(Back)?;
        assert!(r.page == Page::Practice);
    }
    r.act(Back)?;
    assert!(r.page == Page::Parameters);
    r.act(Practice)?;
    r.act(Action::Hub(Cmd::Show(Panel::Recovery)))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert!(r.page == Page::Practice);
    r.act(Action::Hub(Cmd::Show(Panel::Projects)))?;
    r.act(StudioSettings)?;
    assert!(r.page == Page::Hub(Panel::Settings));
    r.act(StudioSettings)?;
    assert!(r.page == Page::Parameters);
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn setup_follows_monitor_mute_bypass_and_stop() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Action::Hub(Cmd::Show(Panel::Setup)))?;
    assert_eq!(r.sound_status(), Sound::Input);
    r.act(Listen)?;
    assert!(!r.session.is_monitoring());
    let mut driver = r.session.start_offline()?;
    assert_eq!(r.sound_status(), Sound::Quiet);
    r.act(Bypass)?;
    for _ in 0..8 {
        driver.block(&[0.05; 128]);
    }
    let levels = r.session.take_levels();
    assert!(r.observe_setup(levels));
    assert!(!r.observe_setup(levels));
    assert_eq!(r.sound_status(), Sound::Bypass);
    r.act(Mute)?;
    assert_eq!(r.sound_status(), Sound::Muted);
    r.act(Mute)?;
    r.act(Bypass)?;
    assert_eq!(r.sound_status(), Sound::Signal);
    r.session.stop()?;
    r.observe_setup(None);
    assert_eq!(r.sound_status(), Sound::Input);
    Ok(())
}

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
    drop(r);
    let mut r = open(temp.path());
    r.act(Action::Hub(Cmd::Show(Panel::Recovery)))?;
    settle(&mut r)?;
    assert_eq!(r.hub.removed.len(), 1);
    fs::write(&wet, b"existing")?;
    assert!(r.act(Action::Hub(Cmd::Restore(0))).is_err());
    assert!(!dry.exists() && !layers.exists());
    assert_eq!(fs::read(&wet)?, b"existing");
    fs::remove_file(&wet)?;
    r.act(Action::Hub(Cmd::Restore(0)))?;
    assert_eq!(r.hub.title(&dry), "Bridge");
    assert!(r.hub.take(&dry).unwrap().star);
    for p in [&dry, &wet, &layers] {
        assert_eq!(fs::read(p)?, b"take")
    }
    assert!(r.hub.removed.is_empty());
    Ok(())
}

#[test]
fn recording_info_matches_both_channels_but_not_nested_copies() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let home = tmp.path();
    fs::write(
        home.join("studio-v1.json"),
        r#"{"takes":{"1-dry.wav":{"backing":"tracks/Intro.wav"},"2-dry.wav":{}}}"#,
    )?;
    let r = open(home);
    for filename in ["1-dry.wav", "1-wet.wav"] {
        let path = home.join("takes").join(filename);
        assert_eq!(
            r.recording_info(&path).unwrap().backing.as_deref(),
            Some(Path::new("tracks/Intro.wav"))
        );
        assert!(r
            .recording_info(&home.join("takes/other").join(filename))
            .is_none());
    }
    assert!(r
        .recording_info(&home.join("takes/2-dry.wav"))
        .unwrap()
        .backing
        .is_none());
    assert!(r.recording_info(&home.join("takes/unknown.wav")).is_none());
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
    for cmd in [
        Cmd::Level(0, 83),
        Cmd::Mute(1),
        Cmd::Offset(12),
        Cmd::Solo(3),
    ] {
        r.act(Action::Hub(cmd))?;
        driver.block(&[0.; 128]);
        assert!(r.playing() && r.hub.listening.is_some_and(|s| s.0 == 2));
    }
    assert!(r.session.playback_position() > 0.05);
    let saved = r.hub.mix.clone();
    r.flush_mix(true)?;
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
    assert_eq!(
        r.recording_info(&dry).unwrap().backing.as_ref(),
        Some(&path)
    );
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
    assert!(r.page == Page::Practice);
    r.act(Action::Hub(Cmd::Show(Panel::Projects)))?;
    r.act(Action::Hub(Cmd::Related(0)))?;
    assert!(r.page == Page::Hub(Panel::Mixer));
    r.select_take(dry.clone())?;
    r.act(Action::Hub(Cmd::Show(Panel::Versions)))?;
    assert!(r.page == Page::Hub(Panel::Versions));
    r.act(Back)?;
    assert!(r.page == Page::Hub(Panel::Mixer));
    r.act(Back)?;
    assert!(r.page == Page::Hub(Panel::Projects));
    r.act(Back)?;
    assert!(r.page == Page::Practice);
    r.select_take(dry.clone())?;
    r.act(Back)?;
    assert!(r.page == Page::Practice);
    r.act(Action::Hub(Cmd::Show(Panel::Projects)))?;
    r.select_take(dry.clone())?;
    assert_eq!(r.hub.mix, saved);
    r.copy_project(0, "Solo")?;
    assert!(r.rename_project(0, "Solo").is_err());
    r.act(Action::Hub(Cmd::Trash))?;
    r.act(Action::Hub(Cmd::Trash))?;
    assert!(r.page == Page::Hub(Panel::Projects));
    r.rename_project(0, "Verse")?;
    r.act(Action::Hub(Cmd::Show(Panel::Recovery)))?;
    settle(&mut r)?;
    r.act(Action::Hub(Cmd::Restore(0)))?;
    assert_eq!(r.hub.related().count(), 1);
    assert_eq!(r.hub.take(&dry).unwrap().mix.as_ref(), Some(&saved));
    let new_path = path.with_file_name("moved.wav");
    fs::rename(&path, &new_path)?;
    r.act(Action::Hub(Cmd::Recall(1)))?;
    assert!(settle(&mut r).is_err());
    fs::write(&path, b"invalid")?;
    r.relink_project(1, path.clone())?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.hub.prefs.projects[1].track, path);
    r.relink_project(1, new_path.clone())?;
    settle(&mut r)?;
    assert_eq!(r.session.transport().path(), Some(new_path.as_path()));
    assert_eq!(r.session.transport().region(), (0.05, 0.25));
    assert_eq!(r.hub.related().count(), 0);
    r.delete_project(0)?;
    assert_eq!(r.hub.project_name(), Some("Solo"));
    assert!(r.hub.take(&dry).unwrap().project.is_none());
    r.delete_project(0)?;
    assert!(r.hub.project.is_none() && new_path.exists() && dry.exists());
    r.select_take(original)?;
    assert_eq!(r.hub.mix, Default::default());
    r.act(Action::Hub(Cmd::Export(false)))?;
    settle(&mut r)?;
    assert!(r.hub.exported.as_ref().unwrap().join("Mix.wav").is_file());
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn disconnect_finalizes_and_recovery_page_restores_stale_recordings() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..10 {
        driver.block(&[0.02; 128]);
    }
    let dry = r.session.transport().last_take().unwrap().to_owned();
    let marker = dry.with_extension("recording");
    assert!(marker.exists());
    assert!(!r.offer_recording_recovery());
    r.session.stop()?;
    drop(driver);
    assert!(!marker.exists());
    fs::write(&marker, format!("RL1 {} 2", FORMAT.rate))?;
    r.start_page(false);
    assert!(r.page == Page::Hub(Panel::Recovery) && marker.exists());
    assert!(r.select_take(dry.clone()).is_err());
    assert!(r.load_audio(&dry, false).is_err());
    assert!(r
        .load_audio(&rifflumen::practice::mixdown::wet_path(&dry)?, false)
        .is_err());
    r.act(Action::Hub(Cmd::Show(Panel::Recovery)))?;
    settle(&mut r)?;
    assert_eq!(r.hub.interrupted.len(), 1);
    r.act(Action::Hub(Cmd::Repair(0)))?;
    settle(&mut r)?;
    assert!(!marker.exists() && r.hub.interrupted.is_empty());
    r.select_take(dry)?;
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn reamp_preserves_guides_source_and_tail_across_versions() -> Result<()> {
    use rifflumen::practice::{mixdown::wet_path, Track};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(Action::Hub(Cmd::Layers))?;
    r.act(PracticeCommand(Jam::Click))?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..96 {
        driver.block(&[0.04; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    let dry = r.session.transport().last_take().unwrap().to_path_buf();
    r.session.stop()?;
    let wet = wet_path(&dry)?;
    let untouched = fs::read(&wet)?;
    r.session.recall(factory(3))?;
    r.select_take(dry.clone())?;
    r.act(Action::Hub(Cmd::Reamp))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert_eq!(fs::read_dir(tmp.path().join("takes"))?.count(), 3);
    r.select_take(dry.clone())?;
    r.act(Action::Hub(Cmd::Reamp))?;
    settle(&mut r)?;
    let v = r.hub.selected.clone().unwrap();
    assert_eq!(r.hub.compare, [Some(dry.clone()), Some(v.clone())]);
    assert_eq!(fs::read(wet)?, untouched);
    assert_ne!(fs::read(wet_path(&v)?)?, untouched);
    assert!(r.hub.layered);
    assert_eq!(r.hub.title(&v), format!("{} (SPACE)", r.hub.title(&dry)));
    let duration = |p: &std::path::Path| -> Result<f32> { Ok(Track::load(p, false)?.duration()) };
    assert!(duration(&v)? > duration(&dry)?);
    assert_eq!(duration(&v)?, duration(&wet_path(&v)?)?);
    for layers in [false, true] {
        let samples = |path: &std::path::Path| {
            fs::read(if layers {
                path.with_extension("rlback")
            } else {
                path.to_owned()
            })
        };
        let a = samples(&dry)?;
        let b = samples(&v)?;
        assert_eq!(&a[68..], &b[68..a.len()]);
        assert!(b[a.len()..].iter().all(|&x| x == 0));
    }
    r.act(Action::Hub(Cmd::Reamp))?;
    settle(&mut r)?;
    assert_eq!(duration(&v)?, duration(r.hub.selected.as_ref().unwrap())?);
    for stems in [true, false] {
        r.act(Action::Hub(Cmd::Export(stems)))?;
        settle(&mut r)?;
        let root = r.hub.exported.as_ref().unwrap();
        assert_eq!(
            duration(&root.join(if stems { "Wet.wav" } else { "Mix.wav" }))?,
            duration(&v)?
        );
        if stems {
            assert_eq!(duration(&root.join("Rhythm.wav"))?, duration(&v)?);
        }
    }
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn bookmarks_reopen_paused_and_train_in_complete_passes_only() -> Result<()> {
    use rifflumen::{practice::Track, session::PracticeControl as C};
    let tmp = tempfile::tempdir()?;
    let path = tmp.path().join("tracks/bridge.wav");
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..450 {
        driver.block(&[0.04; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    fs::copy(r.session.transport().last_take().unwrap(), &path)?;
    r.session.stop()?;
    drop(driver);
    let load = |r: &mut Rig| -> Result<()> {
        r.session
            .cue_project(path.clone(), Track::load(&path, false)?)?;
        r.act(Action::Practice)
    };
    load(&mut r)?;
    assert!(r.act(Action::Hub(Cmd::Passage(0, false))).is_err());
    r.session.set_region(0.125, 0.625)?;
    r.session.set_practice(C::Speed, 90);
    r.session.set_practice(C::Pitch, -2);
    r.act(Action::Hub(Cmd::Passage(0, false)))?;
    r.session.set_region(0.5, 1.)?;
    r.act(Action::Hub(Cmd::Passage(2, false)))?;
    drop(r);
    let mut r = open(tmp.path());
    load(&mut r)?;
    r.act(Action::Hub(Cmd::Passage(0, false)))?;
    assert_eq!(r.session.transport().region(), (0.125, 0.625));
    assert_eq!(r.session.playback_position(), 0.125);
    assert_eq!(r.session.transport().semitones(), -2);
    assert!(!r.playing() && !r.session.has_audio_output());
    r.act(Action::Hub(Cmd::Ladder))?;
    let mut out = r.session.start_preview_offline()?;
    for _ in 0..1400 {
        out.render(&mut [[0.; 2]; 128]);
        r.poll_ladder();
        let passes = r.session.loop_passes();
        let expected = 90 + 5 * (passes / 3).min(2) as u8;
        assert_eq!(r.session.transport().mix().speed, expected);
    }
    assert!(r.session.loop_passes() >= 6);
    assert!(r.hub.ladder.is_none());
    r.act(Action::Hub(Cmd::Passage(0, true)))?;
    assert!(r.passages()[0].is_none() && r.passages()[2].is_some());
    r.act(Action::Hub(Cmd::Passage(2, false)))?;
    r.act(Action::Hub(Cmd::Ladder))?;
    r.act(PracticeCommand(Jam::Seek(0.7)))?;
    assert!(r.hub.ladder.is_none());
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn resume_restores_an_unsaved_passage_without_overwriting_the_named_project() -> Result<()> {
    use rifflumen::{practice::Track, session::PracticeControl as C};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..420 {
        driver.block(&[0.02; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    r.session.stop()?;
    let backing = tmp.path().join("tracks/test.wav");
    fs::copy(r.session.transport().last_take().unwrap(), &backing)?;
    r.session
        .cue_project(backing.clone(), Track::load(&backing, false)?)?;
    r.act(Practice)?;
    r.new_project("Verse")?;
    r.session.set_practice(C::Speed, 68);
    r.session.set_practice(C::Tempo, 126);
    r.session.set_practice(C::Pitch, -3);
    r.session.set_region(0.1, 0.95)?;
    r.session.cue(0.35)?;
    r.session.recall(factory(2))?;
    r.finish()?;
    let mut r = open(tmp.path());
    r.start_page(false);
    assert!(r.page == Page::Hub(Panel::Projects));
    assert_eq!(r.hub.prefs.projects[0].speed, 100);
    r.rename_project(0, "Bridge")?;
    r.session.recall(factory(7))?;
    r.act(Action::Hub(Cmd::Resume))?;
    settle(&mut r)?;
    assert!(r.page == Page::Practice && !r.playing() && !r.session.has_audio_output());
    assert_eq!(r.session.transport().region(), (0.1, 0.95));
    assert_eq!(r.session.transport().mix().speed, 68);
    assert_eq!(r.session.transport().mix().bpm, 126);
    assert_eq!(r.session.transport().semitones(), -3);
    assert_eq!(r.session.playback_position(), 0.35);
    assert_eq!(r.session.board(), &factory(2));
    assert_eq!(r.hub.project_name(), Some("Bridge"));
    r.act(Back)?;
    r.session.recall(factory(6))?;
    fs::rename(&backing, backing.with_extension("moved"))?;
    r.act(Action::Hub(Cmd::Resume))?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.board(), &factory(6));
    let moved = backing.with_file_name("other.wav");
    fs::rename(backing.with_extension("moved"), &moved)?;
    r.relink_resume(moved.clone())?;
    settle(&mut r)?;
    assert_eq!(r.hub.prefs.resume.as_ref().unwrap().track, moved);
    assert_eq!(r.hub.prefs.projects[0].track, backing);
    r.act(Back)?;
    r.act(Action::Hub(Cmd::ForgetPractice))?;
    assert!(r.hub.prefs.resume.is_none());
    assert_eq!(r.hub.prefs.projects.len(), 1);
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn snapshots_survive_restart_restore_locks_and_fail_safely_with_missing_models() -> Result<()> {
    use rifflumen::{dsp::locks::Lock, preset::Preset};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let file = tmp.path().join("model.nam");
    fs::write(&file, LINEAR)?;
    let rig = Preset::external(Some(&file), None, false);
    r.session.recall(rig.clone())?;
    let mut locks = r.session.locks();
    locks.set(Lock::Input, Some([-6, 0, 0]))?;
    r.session.set_locks(locks)?;
    let mut driver = r.session.start_offline()?;
    r.act(PracticeCommand(Jam::Record))?;
    for _ in 0..70 {
        driver.block(&[0.02; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    r.session.stop()?;
    let dry = r.session.transport().last_take().unwrap().to_owned();
    r.session.recall(factory(1))?;
    r.session.set_locks(Default::default())?;
    r.select_take(dry.clone())?;
    r.act(Action::Hub(Cmd::Reamp))?;
    settle(&mut r)?;
    let other = r.hub.selected.clone().unwrap();
    r.note_take("Smooth chorus")?;
    r.act(Action::Hub(Cmd::Star))?;
    r.finish()?;
    let mut r = open(tmp.path());
    r.select_take(other.clone())?;
    assert_eq!(r.hub.versions().len(), 2);
    assert_eq!(r.hub.selected_take().unwrap().note, "Smooth chorus");
    assert!(r.hub.selected_take().unwrap().star);
    r.act(Action::Hub(Cmd::Version(0)))?;
    assert_eq!(r.hub.compare, [Some(other), Some(dry)]);
    assert!(r.hub.selected_take().unwrap().note.is_empty());
    fs::remove_file(&file)?;
    r.act(Action::Hub(Cmd::RestoreTone))?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.board(), &factory(1));
    assert_eq!(r.session.locks(), Default::default());
    fs::write(&file, LINEAR)?;
    r.act(Action::Hub(Cmd::RestoreTone))?;
    settle(&mut r)?;
    assert!(r.page == Page::Parameters);
    assert_eq!(r.session.board(), &rig);
    assert_eq!(r.session.locks(), locks);
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn switching_format_validates_before_stopping_and_never_drops_a_recording() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let mut driver = r.session.start_offline()?;
    r.act(Audio)?;
    let next = Format {
        rate: 44100,
        size: 256,
    };
    r.act(DraftFormat(next))?;
    r.act(PracticeCommand(Jam::Record))?;
    assert!(r.act(ApplyFormat).is_err());
    assert!(r.recording() && r.session.is_monitoring());
    for _ in 0..96 {
        driver.block(&[0.02; 128]);
    }
    r.act(PracticeCommand(Jam::Record))?;
    r.act(ApplyFormat)?;
    assert!(r.session.is_monitoring());
    settle(&mut r)?;
    assert_eq!(r.session.format(), next);
    assert!(!r.session.has_audio_output());
    let file = tmp.path().join("model.nam");
    fs::write(&file, LINEAR)?;
    r.act(DraftFormat(FORMAT))?;
    r.act(ApplyFormat)?;
    settle(&mut r)?;
    r.session.recall(rifflumen::preset::Preset::external(
        Some(&file),
        None,
        false,
    ))?;
    let _driver = r.session.start_offline()?;
    r.act(DraftFormat(next))?;
    r.act(ApplyFormat)?;
    assert!(settle(&mut r).is_err());
    assert!(r.session.is_monitoring());
    assert_eq!(r.session.format(), FORMAT);
    Ok(())
}
