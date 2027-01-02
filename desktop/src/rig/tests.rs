use super::*;
use std::path::Path;
use Action::*;

fn open(home: &Path) -> Rig {
    Rig::attach(
        Session::new(factory(4), FORMAT, 0, vec![], vec![]),
        home.to_owned(),
        None,
        false,
    )
}

fn settle(r: &mut Rig) -> Result<()> {
    let start = Instant::now();
    while r.browser.scanning() || r.loading() {
        r.poll_library()?;
        assert!(start.elapsed().as_secs() < 5, "library job stalled");
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    Ok(())
}

#[test]
fn tuner_restores_a_preexisting_mute_even_after_audible_tuning() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    let before = rig.session.board().clone();
    rig.act(Mute)?;
    rig.act(Tuner)?;
    assert!(rig.page == Page::Tuner && rig.session.transport().mix().tuner);
    assert!(rig.session.tuner_note().is_none());
    assert!(!rig.session.is_monitoring());
    assert!(rig.act(Listen).is_err());
    assert!(!rig.session.is_monitoring());
    assert!(rig.session.muted());
    rig.act(Mute)?;
    assert!(!rig.session.muted());
    rig.act(Back)?;
    assert!(rig.page == Page::Parameters && !rig.session.transport().mix().tuner);
    assert!(rig.session.muted());
    rig.act(Tuner)?;
    rig.act(Add(0))?;
    assert!(!rig.session.transport().mix().tuner);
    assert!(rig.session.muted());
    assert_eq!(rig.session.board(), &before);
    assert_eq!(rig.session.history(), (0, 0));
    Ok(())
}

#[test]
fn tuner_defaults_to_silent_on_each_visit_and_restores_output_on_exit() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    assert!(!rig.session.muted());
    for exit in [Tuner, Back, Practice, Add(0)] {
        rig.act(Tuner)?;
        assert!(rig.session.muted());
        rig.act(Mute)?;
        assert!(!rig.session.muted());
        rig.act(Mute)?;
        assert!(rig.session.muted());
        rig.act(exit)?;
        assert!(!rig.session.muted());
        assert!(!rig.session.transport().mix().tuner);
    }
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn silent_tuning_reads_pitch_and_resumes_on_the_same_monitor() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    rig.act(Tuner)?;
    let mut driver = rig.session.start_offline()?;
    let mut sample = 0;
    let mut process = || {
        let input: [f32; FORMAT.size] = std::array::from_fn(|_| {
            let phase = std::f32::consts::TAU * 110. * sample as f32 / FORMAT.rate as f32;
            sample += 1;
            0.1 * phase.sin()
        });
        driver.block(&input).iter().all(|frame| *frame == [0.; 2])
    };
    for _ in 0..72 {
        assert!(process());
    }
    assert_eq!(rig.session.tuner_note().unwrap().midi, 45);
    rig.act(Tuner)?;
    assert!(!process());
    rig.act(Tuner)?;
    process(); // The master gain ramps to zero over one block.
    assert!(process());
    assert!(rig.session.is_monitoring());
    Ok(())
}

#[test]
fn edits_drag_between_paths_and_reset_in_single_undo_steps() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let amp = r.selected.unwrap();
    // STRIKE overrides the amp EQ. Reset restores the pedal defaults.
    let mut reset = r.session.board().clone();
    reset.lanes[amp.lane][amp.index] = rifflumen::preset::Pedal::new(Kind::Brit2204);
    r.act(SetValue(0, 62))?;
    r.act(SetValue(1, 50))?;
    let changed = r.session.board().clone();
    r.act(Reset)?;
    assert_eq!(r.session.board(), &reset);
    r.act(Undo)?;
    assert_eq!(r.session.board(), &changed);
    let b = Slot { lane: 1, index: 0 };
    r.act(Move(amp, b))?;
    assert_eq!(amp.pedal(&changed), b.pedal(r.session.board()));
    r.act(Toggle(b))?;
    assert!(!b.pedal(r.session.board()).unwrap().enabled);
    r.act(Insert(Kind::Chorus, b))?;
    r.act(Remove)?;
    r.act(Blend(5))?;
    assert_eq!(r.session.board().blend, 55);
    assert!(r.session.dirty());
    let snapshot = r.session.board().clone();
    assert!(r.act(Move(b, Slot { lane: 1, index: 99 })).is_err());
    assert_eq!(r.session.board(), &snapshot);
    Ok(())
}

#[test]
fn saved_copies_are_distinct_and_reopen_with_preferences() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    rig.act(Open(9))?;
    rig.act(Save)?;
    rig.act(Favorite)?;
    rig.act(Browse(Tab::Factory))?;
    rig.act(Open(9))?;
    rig.act(Language)?;
    rig.act(Save)?;
    settle(&mut rig)?;
    assert_eq!(rig.entries.len(), 2);
    assert!(!rig.session.dirty());
    rig.act(SetValue(0, 1))?;
    let edited = rig.session.board().clone();
    rig.finish()?;
    let mut resumed = open(tmp.path());
    assert_eq!(resumed.session.board(), &edited);
    assert!(resumed.session.dirty());
    assert_eq!(resumed.language, rifflumen::i18n::Language::Chinese);
    resumed.act(Browse(Tab::Favorites))?;
    settle(&mut resumed)?;
    assert_eq!(resumed.entries.len(), 1);
    resumed.act(Open(0))?;
    settle(&mut resumed)?;
    assert_eq!(resumed.session.board().name, "DUAL 01");
    resumed.finish()
}

#[test]
fn favorites_only_show_available_presets_without_changing_the_shared_shelf() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    rig.shelf.toggle_favorite(Entry::Factory(2));
    rig.shelf
        .toggle_favorite(Entry::File(tmp.path().join("model.nam")));
    rig.shelf.toggle_favorite(Entry::Factory(usize::MAX));
    rig.act(Browse(Tab::Favorites))?;
    settle(&mut rig)?;
    assert_eq!(rig.entries, [Entry::Factory(2)]);
    assert_eq!(rig.shelf.favorites().len(), 3);
    Ok(())
}

#[test]
fn a_local_preset_can_share_a_factory_title_and_a_failed_load_keeps_it_selected() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    let path = tmp.path().join("presets/imported.json");
    library::save(&factory(4), &path, false)?;
    rig.act(Browse(Tab::Local))?;
    settle(&mut rig)?;
    rig.act(Open(0))?;
    settle(&mut rig)?;
    rig.act(Favorite)?;
    std::fs::remove_file(&path)?;
    rig.act(Open(0))?;
    assert!(settle(&mut rig).is_err());
    assert_eq!(rig.entry(), Some(Entry::File(path.clone())));
    assert_eq!(rig.shelf.favorites(), [Entry::File(path)]);
    rig.act(Browse(Tab::Factory))?;
    rig.act(Open(4))?;
    assert_eq!(rig.entry(), Some(Entry::Factory(4)));
    Ok(())
}

#[test]
fn saving_copies_reuses_the_base_name_and_skips_taken_numbers() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    for n in 1..=3 {
        r.act(Save)?;
        assert_eq!(r.session.board().name, format!("STRIKE {n:02}"));
    }
    r.act(Browse(Tab::Factory))?;
    r.act(Open(4))?;
    r.act(Save)?;
    assert_eq!(r.session.board().name, "STRIKE 04");
    Ok(())
}

#[test]
fn same_title_source_survives_history_and_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let path = tmp.path().join("presets/imported.json");
    let file = Entry::File(path.clone());
    library::save(&factory(4), &path, false)?;
    r.act(Browse(Tab::Local))?;
    settle(&mut r)?;
    r.act(Open(0))?;
    settle(&mut r)?;
    r.act(Favorite)?;
    r.act(Browse(Tab::Factory))?;
    r.act(Open(4))?;
    r.act(Undo)?;
    assert_eq!(r.entry(), Some(file.clone()));
    r.act(Redo)?;
    assert_eq!(r.entry(), Some(Entry::Factory(4)));
    r.act(Undo)?;
    r.act(SetValue(0, 63))?;
    let edited = r.session.board().clone();
    r.finish()?;
    let mut restored = open(tmp.path());
    assert!(restored.tab == Tab::Local);
    assert_eq!(restored.entry(), Some(file));
    assert_eq!(restored.session.board(), &edited);
    restored.act(Favorite)?;
    assert!(restored.shelf.favorites().is_empty());
    Ok(())
}

#[test]
fn a_drag_previews_live_and_commits_one_revision_even_with_many_updates() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let initial = r.session.board().clone();
    let slot = r.selected.unwrap();
    r.act(Gesture(0, true))?;
    for v in 51..=74 {
        r.act(SetValue(0, v))?;
        assert_eq!(slot.pedal(r.session.board()).unwrap().values[0], v);
    }
    r.act(Gesture(0, false))?;
    assert_eq!(r.session.history(), (1, 0));
    r.act(Undo)?;
    assert_eq!(r.session.board(), &initial);
    r.act(Gesture(0, true))?;
    r.act(SetValue(0, 61))?;
    r.act(SetValue(0, 50))?;
    r.act(Gesture(0, false))?;
    assert_eq!(r.session.history(), (0, 1));
    r.act(Redo)?;
    assert_eq!(slot.pedal(r.session.board()).unwrap().values[0], 74);
    Ok(())
}

#[test]
fn named_save_rename_and_overwrite_are_distinct_and_preserve_favorites() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    assert!(r.overwrite().is_err());
    assert!(r.save_named("../bad", false).is_err());
    r.save_named("练琴 01", false)?;
    assert!(r.save_named("练琴 01", false).is_err());
    r.act(Favorite)?;
    r.act(SetValue(0, 64))?;
    r.save_named("练琴 02", true)?;
    let path = tmp.path().join("presets/练琴 02.json");
    assert!(!tmp.path().join("presets/练琴 01.json").exists());
    assert!(r.session.dirty());
    assert_eq!(r.shelf.favorites(), [Entry::File(path.clone())]);
    assert_eq!(library::load(&path)?, *r.session.saved());
    r.overwrite()?;
    assert!(!r.session.dirty());
    assert_eq!(library::load(&path)?, *r.session.board());
    library::save(&factory(2), &path, true)?;
    assert!(r.overwrite().is_err());
    assert!(r.save_named("other", true).is_err());
    assert_eq!(library::load(&path)?, factory(2));
    Ok(())
}

#[test]
fn reselecting_the_current_effect_preserves_edits_and_history() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let slot = r.selected.unwrap();
    let kind = slot.pedal(r.session.board()).unwrap().kind;
    r.act(SetValue(0, 76))?;
    r.act(PickReplacement(slot))?;
    let edited = r.session.board().clone();
    let history = r.session.history();
    r.act(Replace(kind, slot))?;
    assert!(r.page == Page::Parameters);
    assert_eq!(r.selected, Some(slot));
    assert_eq!(slot.pedal(r.session.board()).unwrap().values[0], 76);
    assert_eq!(r.session.board(), &edited);
    assert_eq!(r.session.history(), history);
    Ok(())
}

#[test]
fn duplicate_and_replace_are_atomic_and_undoable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let slot = r.selected.unwrap();
    let before = r.session.board().clone();
    r.act(Duplicate(slot))?;
    let copy = r.selected.unwrap();
    assert_eq!(copy.index, slot.index + 1);
    assert_eq!(copy.pedal(r.session.board()), slot.pedal(&before));
    r.act(PickReplacement(copy))?;
    r.act(Replace(Kind::Nam, copy))?;
    assert!(r.page == Page::Asset(copy, true));
    assert!(r.asset.is_none());
    assert_eq!(r.session.history(), (1, 0));
    r.act(Back)?;
    assert!(r.page == Page::Replace(copy));
    r.act(Replace(Kind::Chorus, copy))?;
    assert_eq!(copy.pedal(r.session.board()).unwrap().kind, Kind::Chorus);
    r.act(Undo)?;
    r.act(Undo)?;
    assert_eq!(*r.session.board(), before);
    Ok(())
}

#[test]
fn exact_values_validate_without_clamping_and_filter_off_is_explicit() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let amp = r.selected.unwrap();
    for bad in ["-1", "101", "32768", "23.5", "", "OFF"] {
        assert!(r.set_exact(0, bad).is_err());
    }
    assert_eq!(r.session.history(), (0, 0));
    r.set_exact(0, " 75 ")?;
    assert_eq!(amp.pedal(r.session.board()).unwrap().values[0], 75);
    r.act(Undo)?;
    let cab = Slot { lane: 0, index: 4 };
    r.act(Select(cab))?;
    for (i, sentinel, value) in [(1, 19, "80"), (2, 20001, "4200")] {
        assert!(r.set_exact(i, &sentinel.to_string()).is_err());
        r.set_exact(i, value)?;
        r.set_exact(i, "off")?;
        assert_eq!(cab.pedal(r.session.board()).unwrap().values[i], sentinel);
    }
    assert!(!r.session.dirty());
    Ok(())
}

#[test]
fn a_name_collision_or_missing_file_cannot_consume_a_different_preset() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.save_named("First", false)?;
    r.act(SetValue(0, 61))?;
    r.save_named("Second", false)?;
    let first = tmp.path().join("presets/First.json");
    let second = tmp.path().join("presets/Second.json");
    let original = library::load(&first)?;
    assert!(r.save_named("First", true).is_err());
    assert_eq!(r.entry(), Some(Entry::File(second.clone())));
    assert_eq!(library::load(&first)?, original);
    std::fs::remove_file(&second)?;
    assert!(r.overwrite().is_err());
    assert!(!second.exists());
    assert_eq!(library::load(&first)?, original);
    Ok(())
}

#[test]
fn gain_gestures_are_undoable_and_calibration_is_explicit() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Diagnostics)?;
    let before = r.session.board().clone();
    r.act(GainGesture(Global::Level, true))?;
    for level in [-10, -6, -3] {
        r.act(Gain(Global::Level, level))?;
    }
    r.act(GainGesture(Global::Level, false))?;
    assert_eq!(r.session.history(), (1, 0));
    r.act(Undo)?;
    assert_eq!(r.session.board(), &before);
    assert!(r.act(Calibrate).is_err());
    r.calibration = Calibration::Ready(rifflumen::audio::calibration::Report {
        detected: None,
        dry_peak: -18.,
        wet_peak: -6.,
        wet_rms: -24.,
    });
    assert_eq!(r.suggested_gain(Global::Input), Some(6));
    assert_eq!(r.suggested_gain(Global::Level), Some(before.level_db + 3));
    r.act(ApplyGain(Global::Input))?;
    r.act(ApplyGain(Global::Level))?;
    assert_eq!(r.session.board().input_db, 6);
    assert_eq!(r.session.board().level_db, before.level_db);
    assert_eq!(r.session.master_db(), 0);
    Ok(())
}

#[test]
fn practice_navigation_keeps_click_settings_and_preset_selection_independent() -> Result<()> {
    use rifflumen::session::PracticeControl::*;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Practice)?;
    r.act(PracticeCommand(Jam::Set(Click, 45)))?;
    r.act(PracticeCommand(Jam::Click))?;
    r.set_tempo("300")?;
    for invalid in ["", "3.5", "301", "29", "k"] {
        assert!(r.set_tempo(invalid).is_err());
    }
    r.act(PracticeCommand(Jam::Set(Beats, 20)))?;
    r.act(PracticeCommand(Jam::Set(Speed, 2)))?;
    r.act(PracticeCommand(Jam::Set(Pitch, -18)))?;
    r.act(Tuner)?;
    r.act(Practice)?;
    r.act(Open(0))?;
    settle(&mut r)?;
    assert!(r.page == Page::Practice);
    r.act(PracticeCommand(Jam::Click))?;
    let t = r.session.transport();
    let m = t.mix();
    assert_eq!(
        (m.bpm, m.beats, m.click, m.speed, t.semitones()),
        (300, 16, 45, 25, -12)
    );
    assert!(!m.tuner);
    assert!(!r.session.is_monitoring());
    assert!(r.act(PracticeCommand(Jam::Record)).is_err());
    assert!(r.act(PracticeCommand(Jam::Reamp)).is_err());
    assert!(r
        .act(PracticeCommand(Jam::Play(
            rifflumen::session::Playback::Toggle
        )))
        .is_err());
    assert!(!r.recording() && !r.playing());
    Ok(())
}

#[test]
fn decoding_finishes_even_after_leaving_practice() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let missing = tmp.path().join("absent.wav");
    r.load_audio(&missing, false)?;
    assert!(r.pending() && r.page == Page::Practice);
    r.act(Back)?;
    r.act(SetValue(0, 62))?;
    let start = Instant::now();
    while r.session.poll_track().is_ok() {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(1));
    }
    assert!(r.session.dirty());
    assert!(r.page == Page::Parameters && !r.session.transport().decoding());
    Ok(())
}

#[test]
fn library_switches_ignore_stale_scans_and_filter_cached_paths() -> Result<()> {
    use library::Category::{Cabinet, Model};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.filter("sTr ike".into());
    assert_eq!(r.entries, [Entry::Factory(4)]);
    let folder = tmp.path().join("cabs/Live");
    std::fs::create_dir_all(&folder)?;
    let file = folder.join("Ribbon.WAV");
    std::fs::write(&file, [])?;
    std::fs::create_dir_all(tmp.path().join("models"))?;
    std::fs::write(tmp.path().join("models/other.nam"), [])?;
    r.act(Category(Model))?;
    r.act(Category(Cabinet))?;
    r.act(Refresh)?;
    settle(&mut r)?;
    assert!(r.browser.query.is_empty());
    r.act(Star(0))?;
    r.act(Browse(Tab::Favorites))?;
    settle(&mut r)?;
    std::fs::remove_file(&file)?;
    r.filter("riBBon LIVE".into());
    assert!(!r.browser.scanning());
    assert_eq!(r.entries, [Entry::File(file)]);
    r.act(Refresh)?;
    settle(&mut r)?;
    assert!(r.entries.is_empty());
    assert_eq!(r.shelf.favorites().len(), 1);
    r.act(Save)?;
    assert!(r.page == Page::Parameters);
    Ok(())
}

const LINEAR: &[u8] = br#"{"version":"0.7.0","architecture":"Linear","sample_rate":48000,"config":{"receptive_field":2,"bias":false},"weights":[0.1,0.65]}"#;

#[test]
fn imports_validate_and_preserve_the_original_and_bypass_state() -> Result<()> {
    use library::Category::{Cabinet, Model};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let src = tmp.path().join("head.nam");
    let dest = tmp.path().join("models/head.nam");
    let at = r.selected.unwrap();
    r.act(Toggle(at))?;
    let before = r.session.board().clone();
    r.act(Replace(Kind::Nam, at))?;
    std::fs::write(&src, b"invalid")?;
    r.import_file(src.clone())?;
    assert!(settle(&mut r).is_err());
    assert!(!dest.exists() && r.asset.is_none());
    std::fs::write(&src, LINEAR)?;
    r.import_file(src.clone())?;
    settle(&mut r)?;
    assert_eq!(r.asset.as_ref(), Some(&dest));
    assert_eq!(*r.session.board(), before);
    std::fs::write(&src, b"changed")?;
    assert!(assets::import(tmp.path(), Model, &src, FORMAT).is_err());
    assert!(assets::import(tmp.path(), Cabinet, &src, FORMAT).is_err());
    assert_eq!(std::fs::read(&dest)?, LINEAR);
    assert!(r.act(UseAsset(true)).is_err());
    r.act(UseAsset(false))?;
    settle(&mut r)?;
    let fx = at.pedal(r.session.board()).unwrap();
    assert_eq!(fx.kind, Kind::Nam);
    assert!(!fx.enabled);
    r.act(Browse(Tab::Recent))?;
    settle(&mut r)?;
    assert_eq!(r.entries, [Entry::File(dest.clone())]);
    r.act(Undo)?;
    settle(&mut r)?;
    assert_eq!(*r.session.board(), before);
    r.act(Open(0))?;
    std::fs::remove_file(&dest)?;
    r.act(UseAsset(false))?;
    assert!(settle(&mut r).is_err());
    assert_eq!(*r.session.board(), before);
    assert_eq!(r.session.history(), (1, 1));
    Ok(())
}

#[test]
fn back_from_dual_ir_keeps_the_target_and_returns_through_the_effect_bank() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let slot = r.selected.unwrap();
    let end = Slot {
        lane: slot.lane,
        index: r.session.board().lanes[slot.lane].len(),
    };
    r.act(Add(end.lane))?;
    r.act(Insert(Kind::Ir, end))?;
    r.act(AssetTarget(slot, true))?;
    r.act(Cabinet(CabCommand::Open))?;
    assert!(r.cab.is_some());
    r.act(Back)?;
    assert!(r.cab.is_none() && r.page == Page::Asset(slot, true));
    r.act(Back)?;
    assert!(r.page == Page::Add(end.lane));
    r.act(Back)?;
    assert!(r.page == Page::Parameters);
    r.act(PickAsset(Kind::Ir, None))?;
    r.act(Back)?;
    assert!(r.page == Page::Parameters);
    settle(&mut r)?;
    assert_eq!(r.session.history(), (0, 0));
    Ok(())
}

#[test]
fn cabinet_insert_and_cancel_do_not_consume_undo_or_change_the_target() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let at = Slot { lane: 1, index: 0 };
    let before = r.session.board().clone();
    let src = tmp.path().join("room.wav");
    r.act(Insert(Kind::Ir, at))?;
    std::fs::write(&src, b"bad")?;
    r.import_file(src.clone())?;
    assert!(settle(&mut r).is_err());
    assert!(!tmp.path().join("cabs/room.wav").exists());
    let mut bytes = b"RIFF\x24\x02\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\x02\0\0\0\x40".to_vec();
    bytes.resize(556, 0);
    std::fs::write(&src, bytes)?;
    r.import_file(src)?;
    settle(&mut r)?;
    r.act(UseAsset(false))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert_eq!(*r.session.board(), before);
    assert_eq!(r.session.history(), (0, 0));
    r.act(Insert(Kind::Ir, at))?;
    r.act(Open(0))?;
    r.act(UseAsset(false))?;
    settle(&mut r)?;
    assert_eq!(at.pedal(r.session.board()).unwrap().kind, Kind::Ir);
    assert_eq!(r.selected, Some(at));
    assert_eq!(r.session.history(), (1, 0));
    assert!(r.message.contains("48000"));
    r.act(PickReplacement(at))?;
    r.act(Replace(Kind::Ir, at))?;
    assert!(r.page == Page::Asset(at, true));
    assert_eq!(r.session.history(), (1, 0));
    Ok(())
}

#[test]
fn routing_draft_applies_once_and_keeps_a_valid_selection() -> Result<()> {
    use rifflumen::editor::{Bus, RouteControl::*};
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Open(9))?;
    let before = r.session.board().clone();
    r.act(Select(Slot { lane: 0, index: 1 }))?;
    r.act(Routing)?;
    r.act(Merge(true))?;
    r.act(Merge(false))?;
    assert_eq!(r.draft.as_ref(), Some(&before));
    r.act(Merge(true))?;
    r.exact_route(Shared, "1")?;
    assert!(r.exact_route(Shared, "2").is_err());
    assert!(r.exact_route(Crossover, "1").is_err());
    r.exact_route(Crossover, "800")?;
    r.exact_route(Level(Bus::A), "-3")?;
    r.exact_route(Pan(Bus::B), "37")?;
    r.exact_route(Delay(Bus::B), "40")?;
    r.act(Draft(Phase(Bus::B), Change::Steps(1)))?;
    let candidate = r.draft.clone().unwrap();
    assert!(!r.can_save());
    assert!(r.act(Save).is_err());
    assert_eq!(candidate.routing.hz, 800);
    assert!(candidate.routing.branches[1].invert);
    assert_eq!(*r.session.board(), before);
    r.act(ApplyRoute)?;
    assert!(r.act(SetValue(0, 4)).is_err());
    settle(&mut r)?;
    assert_eq!(r.selected, Some(Slot { lane: 2, index: 0 }));
    assert_eq!(*r.session.board(), candidate);
    r.act(Undo)?;
    settle(&mut r)?;
    assert_eq!(*r.session.board(), before);
    r.act(Routing)?;
    r.act(Merge(true))?;
    r.act(ApplyRoute)?;
    r.act(Back)?;
    settle(&mut r)?;
    assert_eq!(*r.session.board(), before);
    assert_eq!(r.session.history(), (1, 1));
    Ok(())
}

#[test]
fn slot_writes_keep_the_save_point_and_refuse_stale_or_damaged_slots() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let dir = tmp.path().join("plugin");
    std::fs::create_dir_all(&dir)?;
    std::fs::write(dir.join("3.json"), b"bad")?;
    r.act(SetValue(0, 73))?;
    let before = r.session.board().clone();
    r.act(Slots)?;
    settle(&mut r)?;
    assert!(matches!(r.slots[2], ProgramSlot::Unavailable));
    assert!(r.write_slot(3, true).is_err());
    assert!(r.write_slot(0, false).is_err());
    r.act(WriteSlot(1))?;
    assert_eq!(library::slot(tmp.path(), 1)?, before);
    assert!(r.session.dirty());
    assert_eq!(r.entry(), Some(Entry::Factory(4)));
    assert!(r.write_slot(1, false).is_err());
    library::save(&factory(2), &dir.join("1.json"), true)?;
    assert!(r.write_slot(1, true).is_err());
    assert_eq!(library::slot(tmp.path(), 1)?, factory(2));
    r.act(Slots)?;
    settle(&mut r)?;
    r.write_slot(1, true)?;
    r.act(Open(2))?;
    r.act(Slots)?;
    settle(&mut r)?;
    r.act(ReadSlot(1))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &before);
    assert!(!r.session.dirty());
    assert!(r.entry().is_none());
    Ok(())
}

#[test]
fn cancelled_import_and_failed_history_load_leave_files_and_timeline_intact() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let src = tmp.path().join("test.nam");
    let dest = tmp.path().join("models/test.nam");
    std::fs::write(&src, LINEAR)?;
    let slot = r.selected.unwrap();
    r.act(Replace(Kind::Nam, slot))?;
    r.import_file(src.clone())?;
    r.act(Back)?;
    settle(&mut r)?;
    assert!(!dest.exists());
    r.act(Replace(Kind::Nam, slot))?;
    r.import_file(src)?;
    settle(&mut r)?;
    r.act(UseAsset(false))?;
    settle(&mut r)?;
    let tone = r.session.board().clone();
    let b = Slot { lane: 1, index: 0 };
    r.act(Move(slot, b))?;
    assert!(r.loading());
    assert_eq!(r.selected, Some(slot));
    settle(&mut r)?;
    assert_eq!(r.selected, Some(b));
    let moved = r.session.board().clone();
    std::fs::remove_file(&dest)?;
    r.act(Undo)?;
    assert!(r.loading() && settle(&mut r).is_err());
    assert_eq!(r.session.board(), &moved);
    assert_eq!(r.session.history(), (2, 0));
    std::fs::write(&dest, LINEAR)?;
    r.act(Undo)?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &tone);
    r.act(Redo)?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &moved);
    Ok(())
}

mod performance;
mod stage;

#[test]
fn locks_survive_recall_and_restart_without_modifying_saved_presets() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let before = r.session.board().clone();
    r.act(Action::Locks)?;
    for lock in Lock::ALL {
        r.act(ToggleLock(lock))?;
    }
    r.act(LockValue(Lock::Transpose, 0, -3))?;
    r.act(Gain(Global::Input, 7))?;
    assert_eq!(&before, r.session.board());
    assert_eq!(r.session.history(), (0, 0));
    r.act(Open(0))?;
    settle(&mut r)?;
    let locked = r.session.locks();
    assert_eq!(locked.get(Lock::Input), Some([7, 0, 0]));
    assert_eq!(locked.get(Lock::Transpose), Some([-3, 100, 0]));
    assert_eq!(r.session.board(), &factory(0));
    r.finish()?;
    let mut r = open(tmp.path());
    assert_eq!(r.session.locks(), locked);
    r.act(UnlockAll)?;
    assert_eq!(r.session.locks().count(), 0);
    assert_eq!(r.session.board(), &factory(0));
    assert!(!r.session.dirty());
    Ok(())
}

#[test]
fn all_desktop_formats_are_staged_and_follow_asset_programs_and_restart() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let board = r.session.board().clone();
    r.act(Audio)?;
    r.act(DraftFormat(Format {
        rate: 96000,
        size: 64,
    }))?;
    r.act(Back)?;
    r.act(Audio)?;
    assert_eq!(r.proposed, FORMAT);
    for rate in format::RATES {
        for size in format::BUFFERS {
            let next = Format { rate, size };
            r.act(DraftFormat(next))?;
            r.act(ApplyFormat)?;
            settle(&mut r)?;
            assert_eq!(r.session.format(), next);
            assert_eq!(r.session.board(), &board);
            assert_eq!(r.session.history(), (0, 0));
        }
    }
    let expected = r.session.format();
    r.act(DraftFormat(Format { size: 5, ..FORMAT }))?;
    assert!(r.act(ApplyFormat).is_err());
    assert_eq!(r.session.format(), expected);
    let file = tmp.path().join("program.json");
    library::save(&factory(0), &file, false)?;
    r.load_preset(file)?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &factory(0));
    r.finish()?;
    let r = open(tmp.path());
    assert_eq!(r.session.format(), expected);
    Ok(())
}

#[test]
fn wrong_model_rate_does_not_commit_the_new_format() -> Result<()> {
    use rifflumen::preset::{Pedal, Preset};
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join("head.nam");
    std::fs::write(&file, LINEAR)?;
    let mut board = Preset::empty("Model");
    board.lanes[0].push(Pedal::asset(Kind::Nam, file));
    let mut r = open(tmp.path());
    r.session.recall(board.clone())?;
    r.act(Audio)?;
    r.act(DraftFormat(Format {
        rate: 44100,
        size: 64,
    }))?;
    r.act(ApplyFormat)?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.board(), &board);
    assert_eq!(r.session.format(), FORMAT);
    r.act(DraftFormat(Format {
        rate: 48000,
        size: 64,
    }))?;
    r.act(ApplyFormat)?;
    settle(&mut r)?;
    assert_eq!(r.session.format().size, 64);
    Ok(())
}

#[test]
fn instruments_recall_locks_without_changing_the_program_and_survive_restart() -> Result<()> {
    use InstrumentEdit as I;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Gain(Global::Input, -4))?;
    r.act(Instruments)?;
    r.edit_instrument(I::Save, "  Bass  ")?;
    assert_eq!(r.session.locks().get(Lock::Input), Some([-4, 0, 0]));
    assert!(r.edit_instrument(I::Save, "BASS").is_err());
    assert!(r.edit_instrument(I::Save, "  ").is_err());
    r.act(ToggleLock(Lock::Transpose))?;
    r.act(LockValue(Lock::Transpose, 0, -2))?;
    r.act(Gain(Global::Input, 2))?;
    assert_eq!(r.shelf.instruments.active(&r.session), None);
    r.edit_instrument(I::Save, "主音吉他")?;
    r.act(Open(0))?;
    settle(&mut r)?;
    r.act(Instruments)?;
    let board = r.session.board().clone();
    let history = r.session.history();
    r.act(Master(-10))?;
    let db = r.session.master_db();
    r.act(LoadInstrument(0))?;
    assert!(r.session.locks().get(Lock::Transpose).is_none());
    assert_eq!(r.session.locks().get(Lock::Input), Some([-4, 0, 0]));
    r.edit_instrument(I::Rename(0), "Bass DI")?;
    r.act(LoadInstrument(1))?;
    assert_eq!(r.session.locks().get(Lock::Transpose), Some([-2, 100, 0]));
    r.act(ToggleLock(Lock::Gate))?;
    r.edit_instrument(I::Update(1), "")?;
    assert_eq!(r.session.board(), &board);
    assert_eq!(r.session.history(), history);
    assert_eq!(r.session.master_db(), db);
    assert!(!r.session.dirty());
    let locks = r.session.locks();
    r.finish()?;
    let mut r = open(tmp.path());
    r.act(Instruments)?;
    assert_eq!(r.shelf.instruments.entries()[0].name, "Bass DI");
    assert_eq!(r.shelf.instruments.active(&r.session), Some(1));
    r.edit_instrument(I::Remove(0), "")?;
    assert_eq!(r.shelf.instruments.active(&r.session), Some(0));
    r.edit_instrument(I::Remove(0), "")?;
    assert!(r.shelf.instruments.entries().is_empty());
    assert_eq!(r.session.locks(), locks);
    Ok(())
}

#[test]
fn instrument_profiles_switch_between_factory_link_and_private_chain_after_restart() -> Result<()> {
    use rifflumen::session::InstrumentTone as Mode;
    use InstrumentEdit as I;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Instruments)?;
    r.act(Compensation(1, 6))?;
    r.edit_instrument(I::Save, "Single coil")?;
    r.edit_instrument(I::Bind(0), "")?;
    r.act(Open(9))?;
    assert!(r.page == Page::Instruments);
    r.act(SetValue(0, 69))?;
    let chain = r.session.board().clone();
    assert_ne!(chain, factory(9));
    r.edit_instrument(I::CaptureChain(0), "")?;
    r.act(Compensation(3, -3))?;
    r.edit_instrument(I::Update(0), "")?;
    r.act(FlatCompensation)?;
    r.edit_instrument(I::Save, "Humbucker")?;
    r.act(Open(0))?;
    r.finish()?;

    let mut r = open(tmp.path());
    r.act(Instruments)?;
    r.act(InspectInstrument(0))?;
    assert_eq!(r.shelf.instruments.active(&r.session), Some(1));
    assert_eq!(r.session.board(), &factory(0));
    r.act(LoadInstrument(0))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &chain);
    assert!(r.session.source().is_none());
    assert!(r.overwrite().is_err());
    assert_eq!(r.session.locks().compensation(), [0, 6, 0, -3]);
    r.act(InstrumentTone(0, Mode::Preset))?;
    r.act(LoadInstrument(0))?;
    settle(&mut r)?;
    assert_eq!(r.session.source(), Some(&Entry::Factory(4)));
    assert_eq!(r.session.board(), &factory(4));
    r.act(LoadInstrument(1))?;
    assert_eq!(r.session.locks().compensation(), [0; 4]);
    assert_eq!(r.session.board(), &factory(4));
    r.act(InstrumentTone(0, Mode::Chain))?;
    r.act(LoadInstrument(0))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &chain);
    r.edit_instrument(I::ClearChain(0), "")?;
    assert_eq!(r.shelf.instruments.entries()[0].tone, Mode::Keep);
    assert!(r.act(InstrumentTone(0, Mode::Chain)).is_err());
    r.act(InstrumentTone(0, Mode::Preset))?;
    r.edit_instrument(I::Unbind(0), "")?;
    assert_eq!(r.shelf.instruments.entries()[0].tone, Mode::Keep);
    assert!(r.act(InstrumentTone(0, Mode::Preset)).is_err());
    Ok(())
}

#[test]
fn instrument_preset_links_follow_renames_and_file_changes_and_fail_safely() -> Result<()> {
    use InstrumentEdit as I;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.save_named("Glass", false)?;
    settle(&mut r)?;
    r.act(Instruments)?;
    r.act(Compensation(0, -3))?;
    r.edit_instrument(I::Save, "A")?;
    r.edit_instrument(I::Bind(0), "")?;
    r.save_named("Bright", true)?;
    settle(&mut r)?;
    let path = tmp.path().join("presets/Bright.json");
    assert_eq!(
        r.shelf.instruments.entries()[0].preset,
        Some(Entry::File(path.clone()))
    );
    r.act(Instruments)?;
    r.act(FlatCompensation)?;
    r.edit_instrument(I::Save, "B")?;
    r.finish()?;
    let mut r = open(tmp.path());
    settle(&mut r)?;
    r.act(Instruments)?;
    library::save(&factory(2), &path, true)?;
    r.act(LoadInstrument(0))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert_eq!(r.shelf.instruments.active(&r.session), Some(1));
    r.act(Instruments)?;
    r.act(LoadInstrument(0))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &factory(2));
    assert_eq!(r.session.source(), Some(&Entry::File(path.clone())));
    assert_eq!(r.session.locks().compensation(), [-3, 0, 0, 0]);
    r.act(LoadInstrument(1))?;
    r.act(Browse(Tab::Factory))?;
    r.act(Open(3))?;
    let history = r.session.history();
    std::fs::remove_file(&path)?;
    r.act(LoadInstrument(0))?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.board(), &factory(3));
    assert_eq!(r.session.locks().compensation(), [0; 4]);
    assert_eq!(r.shelf.instruments.active(&r.session), Some(1));
    assert_eq!(r.session.history(), history);
    Ok(())
}

#[test]
fn eq_point_drag_and_cut_edits_are_atomic_and_undoable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let slot = Slot {
        lane: 2,
        index: r.session.board().lanes[2].len(),
    };
    r.act(Insert(Kind::Peq, slot))?;
    let saved = r.session.board().clone();
    let history = r.session.history().0;
    r.act(Band(1))?;
    r.act(Gesture(3, true))?;
    for hz in [440, 570, 650] {
        r.act(EqPoint(slot, 1, [hz, -5]))?;
    }
    r.act(Gesture(3, false))?;
    assert_eq!(r.session.history().0, history + 1);
    assert_eq!(
        &slot.pedal(r.session.board()).unwrap().values[3..5],
        &[650, -5]
    );
    r.act(Undo)?;
    assert_eq!(&saved, r.session.board());
    r.act(Redo)?;
    r.set_exact(5, "1.4")?;
    assert!(r.set_exact(5, "NaN").is_err());
    assert_eq!(slot.pedal(r.session.board()).unwrap().values[5], 14);
    r.set_exact(13, "16000")?;
    r.set_exact(13, "OFF")?;
    assert_eq!(slot.pedal(r.session.board()).unwrap().values[13], 20001);
    r.act(Reset)?;
    assert_eq!(&saved, r.session.board());
    Ok(())
}

#[test]
fn dual_cabinet_exports_one_ir_and_reopens_the_mix() -> Result<()> {
    use CabCommand as C;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let at = Slot { lane: 1, index: 0 };
    r.act(Insert(Kind::Ir, at))?;
    let src = tmp.path().join("direct.wav");
    let mut bytes=b"RIFF\x24\x02\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\x02\0\0\0\x40".to_vec();
    bytes.resize(556, 0);
    std::fs::write(&src, bytes)?;
    r.import_file(src)?;
    settle(&mut r)?;
    r.act(Cabinet(C::Open))?;
    r.act(Open(0))?;
    r.act(Cabinet(C::Invert(1)))?;
    r.act(UseAsset(false))?;
    assert!(settle(&mut r).is_err());
    assert_eq!(r.session.history(), (0, 0));
    r.act(Cabinet(C::Blend(30)))?;
    r.act(Cabinet(C::Export))?;
    settle(&mut r)?;
    assert_eq!(r.session.history(), (0, 0));
    let draft = r.cab.as_ref().unwrap().mix.clone();
    r.act(UseAsset(false))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert_eq!(std::fs::read_dir(tmp.path().join("cabs"))?.count(), 2);
    r.act(PickAsset(Kind::Ir, Some((at, false))))?;
    let exported = r.shelf.cabinets[0].0.clone();
    let index = r
        .entries
        .iter()
        .position(|e| *e == Entry::File(exported.clone()))
        .unwrap();
    r.act(Open(index))?;
    r.act(Cabinet(C::Open))?;
    r.act(UseAsset(false))?;
    settle(&mut r)?;
    let saved = at.pedal(r.session.board()).unwrap().file.as_ref().unwrap();
    assert!(saved.is_file());
    assert_eq!(r.session.history(), (1, 0));
    r.act(PickAsset(Kind::Ir, Some((at, true))))?;
    r.act(Cabinet(C::Open))?;
    assert_eq!(r.cab.as_ref().unwrap().mix, draft);
    r.act(Back)?;
    r.act(Undo)?;
    settle(&mut r)?;
    assert!(at.pedal(r.session.board()).is_none());
    Ok(())
}

#[test]
fn mic_motion_uses_latest_response_and_never_edits_the_board() -> Result<()> {
    use CabCommand as C;
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    r.act(Insert(Kind::Ir, Slot { lane: 1, index: 0 }))?;
    for c in [C::Open, C::Visual, C::Model(2), C::Solo(0)] {
        r.act(Cabinet(c))?;
    }
    r.poll_cabinet();
    for x in 0..=70 {
        r.act(Cabinet(C::Place([x, 22])))?;
    }
    let start = Instant::now();
    while r.analyzing_cab() {
        r.poll_cabinet();
        std::thread::sleep(std::time::Duration::from_millis(1));
        assert!(start.elapsed().as_secs() < 5);
    }
    let d = r.cab.as_ref().unwrap();
    assert_eq!(d.curve, d.mix.response(48000)?);
    assert_eq!(r.session.history(), (0, 0));
    r.act(Back)?;
    assert!(!r.analyzing_cab());
    Ok(())
}

#[test]
fn model_catalog_search_tags_and_cycle_are_non_destructive() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let folder = tmp.path().join("models");
    std::fs::create_dir_all(&folder)?;
    let model = String::from_utf8(LINEAR.to_vec())?.replace(
        "{\"version",
        r#"{"metadata":{"gear_type":"full_rig","input_level_dbu":12.0,"tags":["bright"]},"version"#,
    );
    std::fs::write(folder.join("A.nam"), model)?;
    std::fs::write(folder.join("B.nam"), LINEAR)?;
    let mut r = open(tmp.path());
    r.act(Category(library::Category::Model))?;
    settle(&mut r)?;
    r.act(StepModel(true))?;
    let start = r.asset.clone();
    assert_eq!(r.model_info().unwrap().kind(), "Full Rig");
    assert_eq!(
        r.model_info()
            .unwrap()
            .metadata
            .as_ref()
            .unwrap()
            .input_level_dbu,
        Some(12.)
    );
    r.tag_model("Stage lead")?;
    r.filter("bright LEAD linear".into());
    assert_eq!(r.entries.len(), 1);
    r.filter(String::new());
    r.act(StepModel(false))?;
    assert_ne!(r.asset, start);
    r.act(StepModel(false))?;
    assert_eq!(r.asset, start);
    assert_eq!(r.tags(), "Stage lead");
    r.tag_model("")?;
    assert!(r.tags().is_empty());
    assert_eq!(r.session.history(), (0, 0));
    Ok(())
}

#[cfg(feature = "profiling")]
#[test]
fn model_audition_cycle_cancels_or_keeps_once() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let folder = tmp.path().join("models");
    std::fs::create_dir_all(&folder)?;
    for name in ["A", "B"] {
        std::fs::write(folder.join(format!("{name}.nam")), LINEAR)?;
    }
    let mut r = open(tmp.path());
    let at = Slot { lane: 0, index: 3 };
    let mut driver = r.session.start_offline()?;
    let original = r.session.board().clone();
    r.act(PickAsset(Kind::Nam, Some((at, true))))?;
    settle(&mut r)?;
    r.act(MatchPreview)?;
    for keep in [false, true] {
        r.act(Open(0))?;
        r.act(UseAsset(true))?;
        settle(&mut r)?;
        driver.block(&[0.1; 128]);
        assert!(r.audition.is_some() && r.preview_trim.is_some());
        r.act(StepModel(true))?;
        settle(&mut r)?;
        driver.block(&[0.1; 128]);
        assert!(r.asset.as_ref().unwrap().ends_with("B.nam"));
        assert_eq!(r.session.board(), &original);
        r.act(EndAudition(keep))?;
        driver.block(&[0.1; 128]);
        assert_eq!(r.session.history(), (usize::from(keep), 0));
    }
    assert!(at
        .pedal(r.session.board())
        .unwrap()
        .file
        .as_ref()
        .unwrap()
        .ends_with("B.nam"));
    Ok(())
}
mod matching;

mod studio;

#[test]
fn pick_response_is_local_to_the_selected_pedal_and_undoable() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    let stock = rig.session.board().clone();
    let amp = Slot { lane: 0, index: 3 };
    rig.act(Select(amp))?;
    rig.act(PickResponse(amp, true))?;
    let new = rig.session.board().clone();
    assert!(new.lanes[0][3].pick_response && !new.lanes[0][2].pick_response);
    rig.act(Reset)?;
    assert!(!rig.session.board().lanes[0][3].pick_response);
    rig.act(Undo)?;
    assert_eq!(rig.session.board(), &new);
    rig.act(Undo)?;
    assert_eq!(rig.session.board(), &stock);
    Ok(())
}

#[test]
fn captured_amp_stays_selected_and_calibrated_across_edits_and_restart() -> Result<()> {
    use rifflumen::preset::{Pedal, Preset};
    let tmp = tempfile::tempdir()?;
    let mut rig = open(tmp.path());
    let mut board = Preset::empty("Measured");
    for (kind, name, trim) in [
        (Kind::GreenDrive, "drive.nam", -6),
        (Kind::Brit2204, "head.nam", 0),
    ] {
        let file = tmp.path().join(name);
        std::fs::write(&file, LINEAR)?;
        board.lanes[0].push(Pedal::captured(kind, file, trim));
    }
    let path = tmp.path().join("presets/measured.json");
    library::save(&board, &path, false)?;
    rig.load_preset(path)?;
    settle(&mut rig)?;
    let amp = Slot { lane: 0, index: 1 };
    assert_eq!(rig.selected, Some(amp));
    let original = rig.session.board().clone();
    rig.act(SetValue(0, 65))?;
    assert!(!rig.loading());
    rig.act(PickResponse(amp, true))?;
    settle(&mut rig)?;
    let adjusted = rig.session.board().clone();
    assert_eq!(adjusted.lanes[0][1].values[0], 65);
    assert!(adjusted.lanes[0][1].pick_response);
    rig.act(Reset)?;
    settle(&mut rig)?;
    assert_eq!(rig.session.board(), &original);
    rig.act(Undo)?;
    settle(&mut rig)?;
    assert_eq!(rig.session.board(), &adjusted);
    rig.finish()?;
    let restored = open(tmp.path());
    assert_eq!(restored.session.board(), &adjusted);
    assert_eq!(restored.selected, Some(amp));
    Ok(())
}

#[test]
fn restoring_an_edited_pedal_keeps_other_edits_and_undo_restores_the_group() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut r = open(tmp.path());
    let amp = r.selected.unwrap();
    let other = Slot { lane: 0, index: 0 };
    r.act(Toggle(other))?;
    let reference = r.session.board().clone();
    r.act(SetValue(0, 74))?;
    r.act(SetValue(1, 22))?;
    r.act(PickResponse(amp, true))?;
    r.act(Toggle(amp))?;
    assert!(r.pedal_changed(amp));
    let edited = r.session.board().clone();
    r.act(RestorePedal(amp))?;
    assert_eq!(r.session.board(), &reference);
    assert!(r.pedal_changed(other) && !r.pedal_changed(amp));
    r.act(Undo)?;
    assert_eq!(r.session.board(), &edited);
    Ok(())
}

mod preset_packs;
