use super::*;
use library::Entry;
use rifflumen::persistence::Access;
use std::fs;

pub(super) struct Fixture(pub(super) Settings);
impl Fixture {
    pub(super) fn new(name: &str) -> Self {
        let home = std::env::temp_dir().join(format!("rl-play-{}-{name}", std::process::id()));
        fs::create_dir(&home).unwrap();
        library::initialize(&home).unwrap();
        Self(Settings {
            home,
            ..Settings::default()
        })
    }
}
impl Drop for Fixture {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0.home);
    }
}
pub(super) fn keys(p: &mut Panel, s: &Settings, chars: &str) {
    for c in chars.chars() {
        assert!(!p.dispatch(KeyCode::Char(c).into(), s).unwrap());
    }
}
fn ctrl(p: &mut Panel, s: &Settings, c: char) {
    let key = KeyEvent::new(KeyCode::Char(c), KeyModifiers::CONTROL);
    assert!(!p.dispatch(key, s).unwrap());
}

#[test]
fn sides_keep_different_dirty_boards_and_history_without_touching_the_transport() {
    let mut p = panel();
    let s = Settings::default();
    p.session.set_muted(true);
    p.session.set_master_db(-13);
    p.session.set_region(2.5, 4.5).unwrap();
    keys(&mut p, &s, "5]");
    let a = p.session.board().clone();
    assert!(p.session.dirty());
    keys(&mut p, &s, "a0");
    assert!(p.session.side_b());
    assert_eq!(p.session.alternate(), Some(&a));
    p.dispatch(KeyCode::Tab.into(), &s).unwrap();
    assert_eq!(p.session.board(), &a);
    ctrl(&mut p, &s, 'z');
    assert_eq!(p.session.board(), &factory(4));
    assert!(!p.session.dirty());
    p.dispatch(KeyCode::F(7).into(), &s).unwrap();
    assert_eq!(p.session.board(), &factory(9));
    ctrl(&mut p, &s, 'z');
    assert_eq!(p.session.board(), &a);
    ctrl(&mut p, &s, 'y');
    p.dispatch(KeyCode::Left.into(), &s).unwrap();
    ctrl(&mut p, &s, 'y');
    assert_eq!(p.session.board(), &a);
    keys(&mut p, &s, "c");
    assert!(p.session.alternate().is_none());
    assert_eq!(p.tools.page, Page::Board);
    assert_eq!(p.session.master_db(), -13);
    assert!(p.session.muted() && p.session.transport().mix().repeat);
    assert_eq!(p.session.transport().region(), (2.5, 4.5));
}
#[test]
fn history_is_bounded_transactional_and_tracks_the_save_point() {
    let mut p = panel();
    for i in 0..72 {
        let mut next = p.session.board().clone();
        next.input_db = (i % 2) + 1;
        p.session.apply(next).unwrap();
    }
    assert_eq!(p.session.history(), (64, 0));
    let dir = tempfile::tempdir().unwrap();
    p.session
        .save_as(
            dir.path(),
            "edited",
            rifflumen::session::SaveTarget::Preset,
            false,
        )
        .unwrap();
    p.session.undo().unwrap();
    assert!(p.session.dirty());
    let old = p.session.board().clone();
    let mut broken = old.clone();
    broken.level_db = 2000;
    assert!(p.session.apply(broken).is_err());
    assert_eq!(p.session.history(), (63, 1));
    assert_eq!(p.session.board(), &old);
    p.session.redo().unwrap();
    assert!(!p.session.dirty());
    p.session.undo().unwrap();
    p.session.apply(factory(5)).unwrap();
    assert_eq!(p.session.history(), (64, 0));
}
#[test]
fn favorites_and_recents_survive_restore_and_only_show_indexed_files() {
    let f = Fixture::new("shelf");
    let s = &f.0;
    let file = s.home.join("presets/A07-2 Dual.json");
    library::save(&factory(9), &file, false).unwrap();
    let mut p = panel();
    let store = p.open_store(s);
    keys(&mut p, s, "5l/dual*");
    assert_eq!(p.tools.catalog.len(), 2);
    p.dispatch(KeyCode::Enter.into(), s).unwrap();
    assert_eq!(p.session.board(), &factory(9));
    keys(&mut p, s, "5");
    store.finish(p.snapshot()).unwrap();
    let mut p = panel();
    assert!(matches!(p.open_store(s).access(), Access::Writable));
    keys(&mut p, s, "lf");
    assert_eq!(p.tools.catalog.len(), 1);
    assert_eq!(p.tools.catalog.get(0), Some(&Entry::File(file.clone())));
    keys(&mut p, s, "f");
    assert_eq!(p.tools.catalog.len(), 2);
    assert_eq!(p.tools.catalog.get(0), Some(&Entry::Factory(4)));
    fs::remove_file(file).unwrap();
    keys(&mut p, s, "u");
    assert_eq!(p.tools.catalog.len(), 1);
    keys(&mut p, s, "ff");
    assert!(p.tools.catalog.is_empty());
}

#[test]
fn resume_restores_unsaved_board_and_explicit_overrides_win() {
    let mut f = Fixture::new("restore");
    let mut p = panel();
    let store = p.open_store(&f.0);
    keys(&mut p, &f.0, "5]n-f");
    p.lang = Language::Chinese;
    store.finish(p.snapshot()).unwrap();
    let mut resumed = panel();
    assert!(matches!(
        resumed.open_store(&f.0).access(),
        Access::Writable
    ));
    assert_eq!(resumed.lang, Language::Chinese);
    assert_eq!(resumed.session.board(), p.session.board());
    assert_eq!(resumed.session.saved(), &factory(4));
    assert!(
        resumed.session.dirty() && resumed.session.comparison().enabled && resumed.deck.compact
    );
    assert_eq!(resumed.session.master_db(), -1);
    assert!(!resumed.session.is_monitoring());
    let mut cli = panel();
    f.0.explicit = crate::Overrides {
        board: true,
        language: true,
        gain: true,
        ..Default::default()
    };
    assert!(matches!(cli.open_store(&f.0).access(), Access::Writable));
    assert_eq!(cli.session.board(), &factory(1));
    assert_eq!(cli.session.master_db(), 0);
    assert_eq!(cli.lang, Language::English);
    fs::write(f.0.home.join("session.json"), "{").unwrap();
    assert!(matches!(cli.open_store(&f.0).access(), Access::Protected));
    assert!(!cli.session.is_monitoring());
}

#[test]
fn unavailable_devices_and_models_do_not_start_or_boost_a_fallback_monitor() {
    let f = Fixture::new("unavailable");
    let mut p = panel();
    let store = p.open_store(&f.0);
    p.session.set_master_db(23);
    store.finish(p.snapshot()).unwrap();
    let path = f.0.home.join("session.json");
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    state["output"] = serde_json::json!({"id":"unplugged","channel":3});
    fs::write(&path, state.to_string()).unwrap();
    let mut fallback = panel();
    assert!(matches!(
        fallback.open_store(&f.0).access(),
        Access::Writable
    ));
    assert_eq!(fallback.session.master_db(), 0);
    assert!(!fallback.session.is_monitoring());

    state["output"] = serde_json::Value::Null;
    let missing = Preset::external(None, Some(&f.0.home.join("missing.wav")), false);
    state["board"] = serde_json::to_value(missing).unwrap();
    fs::write(&path, state.to_string()).unwrap();
    let mut p = panel();
    let store = p.open_store(&f.0);
    assert!(matches!(store.access(), Access::Protected));
    assert_eq!(p.session.master_db(), 0);
    assert_eq!(p.session.board(), &factory(1));
    assert!(!p.session.is_monitoring());
    store.finish(p.snapshot()).unwrap();
    assert_eq!(fs::read_to_string(path).unwrap(), state.to_string());
}

#[test]
fn an_unsupported_session_survives_a_normal_quit() {
    let f = Fixture::new("future");
    let mut seed = panel();
    seed.open_store(&f.0).finish(seed.snapshot()).unwrap();
    let path = f.0.home.join("session.json");
    let mut state: serde_json::Value = serde_json::from_slice(&fs::read(&path).unwrap()).unwrap();
    state["version"] = 2.into();
    let original = state.to_string();
    fs::write(&path, &original).unwrap();
    let mut p = panel();
    let store = p.open_store(&f.0);
    assert!(matches!(store.access(), Access::Protected));
    keys(&mut p, &f.0, "5]");
    store.finish(p.snapshot()).unwrap();
    let actual = fs::read_to_string(path).unwrap();
    assert!(actual == original, "the newer session was overwritten");
}

fn measure(p: &mut Panel) {
    let start = Instant::now();
    loop {
        p.poll_match().unwrap();
        if !p.session.comparison().pending() {
            break;
        }
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(3));
    }
}
#[test]
fn matching_only_attenuates_and_follows_the_selected_side() {
    let s = Settings::default();
    let mut p = panel();
    let original = Preset::empty("unity");
    p.recall(original.clone()).unwrap();
    keys(&mut p, &s, "an");
    let mut louder = original.clone();
    louder.level_db = 9;
    p.session.apply(louder.clone()).unwrap();
    measure(&mut p);
    assert!((p.session.comparison().trim + 9.).abs() < 0.01);
    assert_eq!(p.session.board(), &louder);
    p.session.set_bypassed(true);
    p.swap().unwrap();
    assert!(p.session.bypassed());
    assert_eq!(p.session.comparison().trim, 0.);
    measure(&mut p);
    assert_eq!(p.session.comparison().trim, 0.);
    assert_eq!(p.session.board(), &original);
    p.swap().unwrap();
    assert!((p.session.comparison().trim + 9.).abs() < 0.01);
    keys(&mut p, &s, "n");
    measure(&mut p);
    assert_eq!(p.session.comparison().trim, 0.);
    assert_eq!(p.session.master_db(), 0);
}

#[test]
fn clicking_stars_filters_and_comparison_cards_routes_to_the_right_side() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    use ratatui_core::buffer::Buffer;
    let f = Fixture::new("pointer");
    let mut p = panel();
    let s = &f.0;
    let click = |p: &mut Panel, hit: fn(Hit) -> bool| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 110, 34));
        view::draw(&mut buf, p, s);
        let (a, _) = p.deck.hits.iter().find(|(_, h)| hit(*h)).unwrap();
        let e = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: a.x + a.width / 2,
            row: a.y + a.height / 2,
            modifiers: KeyModifiers::NONE,
        });
        assert!(!p.input(e, s).unwrap().unwrap());
    };
    keys(&mut p, s, "al");
    click(&mut p, |h| matches!(h, Hit::Favorite(4)));
    assert_eq!(p.tools.page, Page::Library);
    click(&mut p, |h| matches!(h, Hit::Collection(1)));
    assert_eq!(p.tools.catalog.len(), 1);
    click(&mut p, |h| matches!(h, Hit::Row(0)));
    assert_eq!(p.tools.page, Page::Compare);
    assert_eq!(p.session.board(), &factory(4));
    click(&mut p, |h| matches!(h, Hit::Key(KeyCode::Left)));
    assert_eq!(p.session.board(), &factory(1));
    click(&mut p, |h| matches!(h, Hit::Key(KeyCode::Right)));
    assert_eq!(p.session.board(), &factory(4));
    click(&mut p, |h| matches!(h, Hit::Key(KeyCode::Char('n'))));
    assert!(p.session.comparison().enabled);
}

#[test]
fn changed_reference_rejects_stale_results_and_keeps_silent_takes_unmatched() {
    let f = Fixture::new("dry");
    let s = &f.0;
    let mut p = panel();
    let file = s.home.join("takes/demo-dry.wav");
    let mut wav = hound::WavWriter::create(
        &file,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    for _ in 0..24000 {
        wav.write_sample(0i16).unwrap();
    }
    wav.finalize().unwrap();
    keys(&mut p, s, "5an");
    p.poll_match().unwrap();
    assert!(p.session.comparison().pending());
    p.load_track(file, true).unwrap();
    let start = Instant::now();
    while p.session.transport().decoding() {
        p.session.poll_track().unwrap();
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(3));
    }
    measure(&mut p);
    assert!(p.session.comparison().level(p.session.board()).is_none());
    assert_eq!(p.session.comparison().trim, 0.);
    assert_eq!(p.tools.page, Page::Compare);
}

#[test]
fn navigating_history_or_swapping_to_a_missing_asset_is_transactional() {
    let f = Fixture::new("failed-load");
    let file = f.0.home.join("cabs/test.wav");
    let mut wav = hound::WavWriter::create(
        &file,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    wav.write_sample(20000i16).unwrap();
    wav.finalize().unwrap();
    let mut p = panel();
    p.recall(Preset::external(None, Some(&file), false))
        .unwrap();
    p.swap().unwrap();
    p.recall(factory(4)).unwrap();
    let before = p.session.history();
    fs::remove_file(file).unwrap();
    assert!(p.swap().is_err());
    assert!(p.session.side_b());
    assert!(p.session.undo().is_err());
    assert_eq!(p.session.history(), before);
    assert_eq!(p.session.board(), &factory(4));
}

#[test]
fn scenes_store_recall_undo_and_reload_without_changing_monitor_state() {
    let f = Fixture::new("scene");
    let mut p = panel();
    let store = p.open_store(&f.0);
    p.session.set_master_db(-11);
    p.session.set_muted(true);
    keys(&mut p, &f.0, "5vd");
    assert_eq!(p.tools.page, Page::Scenes);
    assert!(p.session.board().scene_matches(1));
    let rhythm = p.session.board().clone();
    keys(&mut p, &f.0, "1");
    let clean = p.session.board().clone();
    assert!(clean.scene_matches(0));
    assert_ne!(clean, rhythm);
    assert!(!clean.lanes[0][2].enabled);
    ctrl(&mut p, &f.0, 'z');
    assert_eq!(p.session.board(), &rhythm);
    keys(&mut p, &f.0, "3p");
    assert!(p.session.board().scene_matches(2));
    assert!(!p.session.trails());
    assert!(p.session.muted());
    assert_eq!(p.session.master_db(), -11);
    p.dispatch(KeyCode::Delete.into(), &f.0).unwrap();
    assert!(p.session.board().scenes[2].is_none());
    keys(&mut p, &f.0, "w");
    store.finish(p.snapshot()).unwrap();
    let mut other = panel();
    assert!(matches!(other.open_store(&f.0).access(), Access::Writable));
    assert!(!other.session.trails());
    other.dispatch(KeyCode::F(10).into(), &f.0).unwrap();
    assert_eq!(other.session.board(), &clean);
}

#[test]
fn scene_snapshots_follow_pedals_and_validate_before_recall() {
    let f = Fixture::new("scene-move");
    let mut p = factory(4);
    assert!(!serde_json::to_string(&p).unwrap().contains("scenes"));
    p.seed_scenes().unwrap();
    assert!(p.seed_scenes().is_err());
    Slot { lane: 0, index: 2 }
        .move_to(&mut p, Slot { lane: 1, index: 0 })
        .unwrap();
    p.lanes[1][0].set(1, 15);
    p.lanes[1].push(rifflumen::preset::Pedal::new(Kind::Gain).with(&[-3]));
    let path = f.0.home.join("presets/test.json");
    library::save(&p, &path, false).unwrap();
    let mut saved = library::load(&path).unwrap();
    saved.recall_scene(0).unwrap();
    assert!(!saved.lanes[1][0].enabled);
    assert_eq!(saved.lanes[1][0].values[1], 80);
    assert_eq!(saved.lanes[1][1].values[0], -3);
    saved.lanes[1][0].scenes[0].as_mut().unwrap().values[1] = 2000;
    assert!(saved.validate().is_err());
    let before = saved.clone();
    assert!(saved.recall_scene(0).is_err());
    assert_eq!(before, saved);
}

#[test]
fn learned_scene_cc_only_fires_on_press_and_respects_other_bindings() {
    use rifflumen::midi::Message::Control;
    let s = Settings {
        midi: Some(0),
        ..Settings::default()
    };
    let mut p = panel();
    keys(&mut p, &s, "5vd1z");
    let cc = |value| Control { number: 80, value };
    p.midi_events([cc(127), cc(0)], &s).unwrap();
    assert_eq!(p.session.board().scene_cc, [Some(80), None, None]);
    keys(&mut p, &s, "3z");
    assert!(p.midi_events([cc(127)], &s).is_err());
    p.midi_events([cc(0), cc(127)], &s).unwrap();
    assert!(p.session.board().scene_matches(0));
    keys(&mut p, &s, "2");
    p.midi_events([cc(123), cc(64), cc(0)], &s).unwrap();
    assert!(p.session.board().scene_matches(1));
    p.midi_events([cc(64)], &s).unwrap();
    assert!(p.session.board().scene_matches(0));
    keys(&mut p, &s, "w");
    assert_eq!(p.session.board().scene_cc[0], Some(80));
    keys(&mut p, &s, "u]");
    assert_eq!(p.session.board().scene_cc[0], Some(80));
    p.dispatch(KeyCode::Delete.into(), &s).unwrap();
    assert_eq!(p.session.board().scene_cc[0], None);
}

#[test]
fn midi_batches_preserve_history_calibration_and_the_scene_boundary() -> Result<()> {
    use rifflumen::midi::Message::Control;
    let s = Settings {
        midi: Some(0),
        ..Settings::default()
    };
    let mut p = panel();
    keys(&mut p, &s, "2x");
    p.tools.select(0, 1);
    let before = p.session.board().clone();
    let history = p.session.history().0;
    keys(&mut p, &s, "z");
    let drive = |value| Control { number: 11, value };
    p.midi_events([drive(0), drive(64), drive(127)], &s)?;
    assert_eq!(p.session.board().lanes[0][0].values[0], 18);
    assert_eq!(p.session.history(), (history + 1, 0));
    p.session.undo()?;
    assert_eq!(p.session.board(), &before);
    p.session.redo()?;

    p.tools.page = Page::Calibrate;
    p.midi_events(
        [
            drive(127),
            Control {
                number: 12,
                value: 1,
            },
        ],
        &s,
    )?;
    assert!(p.tools.page == Page::Calibrate);
    assert_eq!(p.session.history(), (history + 1, 0));
    p.midi_events([drive(0)], &s)?;
    assert!(p.tools.page == Page::Board);

    keys(&mut p, &s, "vw]");
    let scene = p.session.board().scene_cc[0].unwrap();
    let history = p.session.history().0;
    p.midi_events(
        [
            drive(127),
            Control {
                number: scene,
                value: 127,
            },
        ],
        &s,
    )?;
    assert!(p.session.board().scene_matches(0));
    assert_eq!(p.session.history(), (history + 2, 0));
    p.session.undo()?;
    assert_eq!(p.session.board().lanes[0][0].values[0], 18);
    Ok(())
}

#[test]
fn a_single_expression_sweep_controls_opposing_parameters_and_a_switch() {
    use rifflumen::midi::Message::Control;
    let s = Settings {
        midi: Some(0),
        ..Settings::default()
    };
    let mut p = panel();
    keys(&mut p, &s, "2x");
    p.tools.select(0, 1);
    let cc = |value| Control { number: 11, value };
    keys(&mut p, &s, "z");
    p.midi_events([cc(127)], &s).unwrap();
    keys(&mut p, &s, "y");
    p.midi_events([cc(0)], &s).unwrap();
    // After setting heel to the max, move the parameter with the keyboard.
    keys(&mut p, &s, &"[".repeat(30));
    keys(&mut p, &s, "Y");
    p.tools.select(0, 2);
    keys(&mut p, &s, "z");
    p.midi_events([cc(0)], &s).unwrap();
    keys(&mut p, &s, "Z");
    p.midi_events([cc(0)], &s).unwrap();
    let b = p.session.board();
    assert_eq!(b.lanes[0][0].values[0], 18);
    assert_eq!(b.lanes[0][1].values[0], 0);
    assert!(!b.lanes[0][1].enabled);
    let roundtrip: Preset = serde_json::from_str(&serde_json::to_string(b).unwrap()).unwrap();
    assert_eq!(b, &roundtrip);
    p.midi_events([cc(64), cc(127)], &s).unwrap();
    let b = p.session.board();
    assert_eq!(b.lanes[0][0].values[0], -12);
    assert_eq!(b.lanes[0][1].values[0], 100);
    assert!(b.lanes[0][1].enabled);
    let mut invalid = b.clone();
    invalid.lanes[0][0].expression[0] = Some([-50, 50]);
    assert!(invalid.validate().is_err());
    p.tools.select(0, 1);
    keys(&mut p, &s, "u");
    assert_eq!(p.session.board().lanes[0][0].expression[0], None);
}

#[test]
fn routing_edits_and_setlist_snapshots_survive_restore_and_midi() {
    use rifflumen::midi::Message;
    let s = Fixture::new("setlist");
    let mut p = panel();
    let store = p.open_store(&s.0);
    keys(&mut p, &s.0, "6w]");
    assert_eq!(p.session.board().routing.prefix, 1);
    p.dispatch(KeyCode::Down.into(), &s.0).unwrap();
    keys(&mut p, &s.0, "]");
    let saved = p.session.board().clone();
    assert_eq!(saved.routing.hz, 800);
    ctrl(&mut p, &s.0, 'z');
    assert_eq!(p.session.board().routing.hz, 0);
    ctrl(&mut p, &s.0, 'y');
    keys(&mut p, &s.0, "wdw5w");
    p.dispatch(KeyCode::Left.into(), &s.0).unwrap();
    assert_eq!(p.tools.shelf.setlist(), [factory(4), saved.clone()]);
    store.finish(p.snapshot()).unwrap();
    let mut q = panel();
    assert!(matches!(q.open_store(&s.0).access(), Access::Writable));
    keys(&mut q, &s.0, "d");
    let next = Message::Control {
        number: 94,
        value: 127,
    };
    q.midi_events([next, next], &s.0).unwrap();
    assert_eq!(q.session.board(), &saved);
    q.dispatch(KeyCode::Delete.into(), &s.0).unwrap();
    q.dispatch(KeyCode::Enter.into(), &s.0).unwrap();
    assert_eq!(q.session.board(), &factory(4));
    assert_eq!(q.tools.shelf.setlist().len(), 1);
}

#[test]
fn models_and_cabinets_have_independent_favorite_views() {
    let f = Fixture::new("asset-favorites");
    for name in ["models/amp.nam", "cabs/mic.wav"] {
        fs::write(f.0.home.join(name), []).unwrap();
    }
    let mut p = panel();
    keys(&mut p, &f.0, "l");
    for _ in 0..2 {
        p.dispatch(KeyCode::Right.into(), &f.0).unwrap();
        keys(&mut p, &f.0, "f");
        assert!(p.tools.catalog.is_empty());
        keys(&mut p, &f.0, "ff*f");
        assert_eq!(p.tools.catalog.len(), 1);
    }
    assert_eq!(p.tools.shelf.favorites().len(), 2);
}

#[test]
fn practice_and_looper_restore_the_same_click_volume_and_tempo() {
    let s = Settings::default();
    let mut p = panel();
    keys(&mut p, &s, "jk");
    assert_eq!(p.session.transport().mix().click, 25);
    for key in [KeyCode::Down, KeyCode::Down, KeyCode::Right, KeyCode::Right] {
        p.dispatch(key.into(), &s).unwrap();
    }
    keys(&mut p, &s, "ku");
    assert_eq!(p.tools.page, Page::Looper);
    assert_eq!(p.session.transport().mix().click, 0);
    keys(&mut p, &s, "k");
    assert_eq!(p.session.transport().mix().click, 35);
    p.dispatch(KeyCode::Right.into(), &s).unwrap();
    keys(&mut p, &s, "kjk");
    assert_eq!(p.tools.page, Page::Jam);
    assert_eq!(p.session.transport().mix().bpm, 101);
    assert_eq!(p.session.transport().mix().click, 35);
}

#[test]
fn midi_and_keyboard_apply_the_same_looper_and_song_rules() {
    use rifflumen::{midi::Message, Diagnostic};
    let s = Settings::default();
    let mut pedal = panel();
    let mut keyboard = panel();
    for p in [&mut pedal, &mut keyboard] {
        keys(p, &s, "d5w6w");
    }
    let press = |number| Message::Control { number, value: 127 };
    for (cc, key) in [(94, KeyCode::PageDown), (93, KeyCode::PageUp)] {
        pedal.midi_events([press(cc), press(cc)], &s).unwrap();
        keyboard.dispatch(key.into(), &s).unwrap();
        assert_eq!(pedal.tools.song, keyboard.tools.song);
        assert_eq!(pedal.session.board(), keyboard.session.board());
    }
    for p in [&mut pedal, &mut keyboard] {
        keys(p, &s, "du");
    }
    for (cc, key) in [
        (90, KeyCode::Enter),
        (91, KeyCode::Char('p')),
        (92, KeyCode::Char('y')),
    ] {
        let a = pedal.midi_events([press(cc)], &s).unwrap_err();
        let b = keyboard.dispatch(key.into(), &s).unwrap_err();
        for error in [a, b] {
            assert!(matches!(
                error.downcast_ref::<Diagnostic>(),
                Some(Diagnostic::MonitorRequired)
            ));
            assert_eq!(
                crate::terminal_text::describe(Language::Chinese, error.as_ref()),
                Language::Chinese.monitor_record()
            );
        }
    }
}
