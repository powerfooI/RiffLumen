//! Offline interaction tests. Use the actual render hitboxes and input dispatcher.
use super::{
    playing::{keys, Fixture},
    *,
};
use crossterm::event::MouseEvent;
use ratatui_core::buffer::Buffer;
use rifflumen::{editor::AssetTarget, preset::Pedal};

fn key(p: &mut Panel, s: &Settings, code: KeyCode) {
    assert!(!p.input(Event::Key(code.into()), s).unwrap().unwrap());
}
fn screen(p: &mut Panel, s: &Settings, w: u16, h: u16) -> String {
    let mut b = Buffer::empty(Rect::new(0, 0, w, h));
    view::draw(&mut b, p, s);
    b.content.iter().map(|c| c.symbol()).collect()
}
fn click(p: &mut Panel, s: &Settings, matches: impl Fn(Hit) -> bool) {
    screen(p, s, 110, 34);
    let &(rect, _) = p
        .deck
        .hits
        .iter()
        .find(|(_, hit)| matches(*hit))
        .expect("missing mouse target");
    let m = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: rect.x + rect.width / 2,
        row: rect.y + rect.height / 2,
        modifiers: KeyModifiers::NONE,
    };
    assert!(!p.input(Event::Mouse(m), s).unwrap().unwrap());
}
fn cabinet(s: &Settings) {
    let file = s.home.join("cabs/test.wav");
    let mut writer = hound::WavWriter::create(
        file,
        hound::WavSpec {
            channels: 1,
            sample_rate: s.rate,
            bits_per_sample: 16,
            sample_format: hound::SampleFormat::Int,
        },
    )
    .unwrap();
    writer.write_sample(16384i16).unwrap();
    writer.finalize().unwrap();
}

#[test]
fn insert_from_bank_starts_in_all_and_a_saved_asset_round_trips() {
    let f = Fixture::new("bank-collection");
    let s = &f.0;
    cabinet(s);
    let mut p = panel();
    keys(&mut p, s, "lf");
    key(&mut p, s, KeyCode::Esc);
    keys(&mut p, s, "x");
    p.insert_fx(Slot { lane: 1, index: 0 }, Kind::Ir, s)
        .unwrap();
    assert_eq!(p.tools.catalog.len(), 1);
    key(&mut p, s, KeyCode::Enter);
    assert_eq!(p.tools.page, Page::Chain);
    keys(&mut p, s, "s");
    key(&mut p, s, KeyCode::Enter);
    let file = s.home.join("presets/CRUNCH.json");
    let saved = library::load(&file).unwrap();
    assert_eq!(p.session.board(), &saved);
}

#[test]
fn switching_library_category_cannot_replace_a_head_with_a_cabinet() {
    for mouse in [false, true] {
        let f = Fixture::new(if mouse { "cab-mouse" } else { "cab-key" });
        let s = &f.0;
        cabinet(s);
        let mut p = panel();
        keys(&mut p, s, "5x");
        for _ in 0..4 {
            key(&mut p, s, KeyCode::Down);
        }
        keys(&mut p, s, "i");
        assert_eq!(p.tools.asset_target, AssetTarget::Replace(3));
        if mouse {
            click(&mut p, s, |hit| matches!(hit, Hit::Category(2)));
        } else {
            key(&mut p, s, KeyCode::Right);
        }
        key(&mut p, s, KeyCode::Enter);
        assert_eq!(p.session.board().lanes[0][3].kind, Kind::Brit2204);
        assert_eq!(p.session.board().lanes[0][4].kind, Kind::Ir);
    }
}

#[test]
fn compact_shortcuts_fit_in_both_languages() {
    let mut p = panel();
    let settings = Settings::default();
    key(&mut p, &settings, KeyCode::F(1));
    for lang in [Language::English, Language::Chinese] {
        p.lang = lang;
        let help = screen(&mut p, &settings, 40, 13);
        assert!(help.contains("Ctrl+Y"));
        assert!(!help.contains('…'), "{help}");
    }
}

#[test]
fn modal_help_and_language_never_type_into_names_or_search() {
    let f = Fixture::new("modal-keys");
    let s = &f.0;
    for page in [Page::Save, Page::Library] {
        let mut p = panel();
        keys(&mut p, s, if page == Page::Save { "s" } else { "l/" });
        keys(&mut p, s, "my Q 录音");
        keys(&mut p, s, "音色音色音色音色音色音色音色音色尾声");
        assert!(screen(&mut p, s, 40, 13).replace(' ', "").contains("尾声▏"));
        let original = (p.tools.save.name.clone(), p.tools.query.clone());
        click(&mut p, s, |h| matches!(h, Hit::Key(KeyCode::F(1))));
        assert!(p.deck.help);
        key(&mut p, s, KeyCode::F(6));
        key(&mut p, s, KeyCode::Esc);
        assert!(!p.deck.help);
        assert_eq!(p.tools.page, page);
        assert_eq!((p.tools.save.name.clone(), p.tools.query.clone()), original);
        key(&mut p, s, KeyCode::F(1));
        assert!(p.deck.help);
        key(&mut p, s, KeyCode::Esc);
        click(&mut p, s, |h| matches!(h, Hit::Key(KeyCode::Esc)));
        if page == Page::Save {
            assert_eq!(p.tools.page, Page::Board);
        } else {
            assert!(p.tools.query.is_none());
        }
    }
}

#[test]
fn overwrite_requires_a_second_press_and_keeps_the_name_visible() {
    let f = Fixture::new("overwrite");
    let s = &f.0;
    let mut p = panel();
    let name = "我的音色".repeat(8) + "尾声";
    let file = s.home.join("presets").join(format!("{name}.json"));
    library::save(&factory(0), &file, false).unwrap();
    keys(&mut p, s, "s");
    key(&mut p, s, KeyCode::Delete);
    keys(&mut p, s, &name);
    key(&mut p, s, KeyCode::Enter);
    assert!(p.tools.save.confirm);
    let mut repeat = KeyEvent::from(KeyCode::Enter);
    repeat.kind = KeyEventKind::Repeat;
    p.dispatch(repeat, s).unwrap();
    assert_eq!(library::load(&file).unwrap(), factory(0));
    assert!(screen(&mut p, s, 40, 13).replace(' ', "").contains("尾声▏"));
    key(&mut p, s, KeyCode::Enter);
    assert_eq!(p.session.board(), &library::load(&file).unwrap());
    assert!(!p.session.dirty());
}

#[test]
fn all_user_slots_can_be_saved_and_recalled_independently() {
    let f = Fixture::new("user-slots");
    let s = &f.0;
    let mut p = panel();
    for i in 0..library::PLUGIN_SLOTS {
        p.recall(factory(i)).unwrap();
        keys(&mut p, s, "s");
        for _ in 0..=i {
            key(&mut p, s, KeyCode::Tab);
        }
        key(&mut p, s, KeyCode::Enter);
    }
    for i in 0..library::PLUGIN_SLOTS {
        key(&mut p, s, KeyCode::F(i as u8 + 2));
        assert_eq!(p.session.board(), &factory(i));
    }
}

#[test]
fn built_in_effect_controls_are_editable_and_undoable_without_a_device() {
    let f = Fixture::new("fx-controls");
    let s = &f.0;
    let mut p = panel();
    for &kind in Kind::ALL {
        if kind.needs_file() {
            continue;
        }
        p.recall(Preset::empty("QA")).unwrap();
        keys(&mut p, s, "x");
        p.insert_fx(Slot { lane: 0, index: 0 }, kind, s).unwrap();
        assert_eq!(p.session.board().lanes[0], [Pedal::new(kind)]);
        for (i, spec) in kind.parameters().iter().enumerate() {
            assert_eq!(p.tools.param, i);
            let original = p.session.board().clone();
            let direction = if spec.default == spec.max {
                KeyCode::Left
            } else {
                KeyCode::Right
            };
            key(&mut p, s, direction);
            assert_ne!(p.session.board(), &original, "{kind:?} {}", spec.name);
            for (w, h) in [(40, 13), (78, 22), (117, 35)] {
                screen(&mut p, s, w, h);
            }
            p.session.undo().unwrap();
            assert_eq!(p.session.board(), &original);
            key(&mut p, s, KeyCode::Tab);
        }
        keys(&mut p, s, "VVV");
        assert_eq!(p.tools.lane, 0);
        key(&mut p, s, KeyCode::Enter);
        assert!(!p.session.board().lanes[0][0].enabled);
        key(&mut p, s, KeyCode::Delete);
        assert_eq!(p.session.board().pedals().count(), 0);
        key(&mut p, s, KeyCode::Esc);
    }
}

#[test]
fn practice_header_bypass_does_not_set_a_loop_marker() {
    let s = Settings::default();
    let mut p = panel();
    keys(&mut p, &s, "bj");
    assert!(p.session.bypassed());
    p.session.set_region(1., 2.).unwrap();
    click(&mut p, &s, |h| matches!(h, Hit::Key(KeyCode::Char('b'))));
    assert!(!p.session.bypassed());
    assert_eq!(p.session.transport().region(), (1., 2.));
    key(&mut p, &s, KeyCode::BackTab);
    assert_eq!(p.tools.jam, 5);
    key(&mut p, &s, KeyCode::Right);
    assert_eq!(p.session.transport().semitones(), 1);
}

#[test]
fn shifted_brackets_match_shifted_arrows_in_the_chain() {
    let s = Settings::default();
    let mut p = panel();
    keys(&mut p, &s, "x");
    let start = p.session.board().input_db;
    keys(&mut p, &s, "}");
    assert_eq!(p.session.board().input_db, start + 5);
    p.dispatch(KeyEvent::new(KeyCode::Left, KeyModifiers::SHIFT), &s)
        .unwrap();
    assert_eq!(p.session.board().input_db, start);
    keys(&mut p, &s, "{");
    assert_eq!(p.session.board().input_db, start - 5);
}

#[test]
fn stopped_transport_rejects_live_actions_and_bypass_cancels_calibration() {
    let f = Fixture::new("transport");
    let s = &f.0;
    let mut p = panel();
    for c in ['g', 'r'] {
        assert!(p.dispatch(KeyCode::Char(c).into(), s).is_err());
    }
    keys(&mut p, s, "u");
    assert!(p.dispatch(KeyCode::Enter.into(), s).is_err());
    assert!(p.dispatch(KeyCode::Char('w').into(), s).is_err());
    assert!(library::scan(&s.home, Category::Recording)
        .unwrap()
        .is_empty());
    assert!(!p.session.is_monitoring());
    p.tools.page = Page::Calibrate;
    keys(&mut p, s, "b");
    assert_eq!(p.tools.page, Page::Board);
    assert!(p.session.bypassed());
    assert_eq!(p.session.board(), &factory(1));
}

#[test]
fn deleting_a_shared_slot_keeps_the_first_routing_step_and_undo_in_sync() {
    let f = Fixture::new("shared-slots");
    let s = &f.0;
    let mut p = panel();
    let store = p.open_store(s);
    keys(&mut p, s, "6w]]wx");
    key(&mut p, s, KeyCode::Down);
    let original = p.session.board().clone();
    assert_eq!(original.routing.prefix, 2);
    let before = p.session.history().0;
    key(&mut p, s, KeyCode::Delete);
    assert_eq!(p.session.board().lanes[0].len(), 1);
    assert_eq!(p.session.board().routing.prefix, 1);
    assert_eq!(p.session.history().0, before + 1);
    store.finish(p.snapshot()).unwrap();
    let mut restored = panel();
    let _store = restored.open_store(s);
    assert_eq!(restored.session.board(), p.session.board());
    keys(&mut p, s, "xw[");
    assert_eq!(p.session.board().routing.prefix, 0);
    assert_eq!(p.session.history().0, before + 2);
    p.session.undo().unwrap();
    assert_eq!(p.session.board().routing.prefix, 1);
    p.session.undo().unwrap();
    assert_eq!(p.session.board(), &original);
    p.session.redo().unwrap();
    assert_eq!(p.session.board().routing.prefix, 1);
    p.session.redo().unwrap();
    assert_eq!(p.session.board().routing.prefix, 0);
}

#[test]
fn dragging_a_pedal_and_moving_it_by_key_commit_the_same_edit() {
    let s = Settings::default();
    let mut keyboard = panel();
    let mut mouse = panel();
    for p in [&mut keyboard, &mut mouse] {
        keys(p, &s, "6w]]wx");
        key(p, &s, KeyCode::Down);
    }
    let before = mouse.session.board().clone();
    let history = mouse.session.history().0;
    keys(&mut keyboard, &s, "V");
    screen(&mut mouse, &s, 110, 34);
    let cell = |slot| {
        let (rect, _) = mouse
            .deck
            .hits
            .iter()
            .find(|(_, h)| matches!(h,Hit::Pedal(s) if *s == slot))
            .unwrap();
        (rect.x + 1, rect.y)
    };
    let from = cell(Slot { lane: 0, index: 0 });
    let gap = cell(Slot { lane: 1, index: 2 });
    let left = MouseButton::Left;
    for (kind, (column, row)) in [
        (MouseEventKind::Down(left), from),
        (MouseEventKind::Drag(left), gap),
        (MouseEventKind::Up(left), gap),
    ] {
        let event = MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        };
        let _ = mouse.input(Event::Mouse(event), &s).transpose().unwrap();
    }
    assert_eq!(keyboard.session.board(), mouse.session.board());
    for p in [&mut keyboard, &mut mouse] {
        assert_eq!(p.session.history().0, history + 1);
        assert_eq!(p.session.board().routing.prefix, 1);
        assert_eq!((p.tools.lane, p.tools.row), (1, 3));
        p.session.undo().unwrap();
        assert_eq!(p.session.board(), &before);
    }
}
