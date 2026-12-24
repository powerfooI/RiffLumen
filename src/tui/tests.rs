mod acceptance;
mod playing;
mod recovery;
use super::*;

fn panel() -> Panel {
    let settings = Settings::default();
    Panel {
        lang: Language::default(),
        session: Session::new(
            factory(1),
            settings.format(),
            settings.gain_db,
            vec![],
            vec![],
        ),
        deck: Deck::new(),
        tools: Tools::default(),
        message: String::new(),
    }
}
#[test]
fn incremental_meter_frames_match_full_redraws_and_preserve_hit_targets() {
    use ratatui_core::{backend::TestBackend, buffer::Buffer};
    let s = Settings::default();
    let mut p = panel();
    let mut display = display::Display::default();
    let mut backend = TestBackend::new(110, 34);
    for (w, h, compact) in [
        (110, 34, false),
        (188, 56, false),
        (188, 56, true),
        (40, 13, true),
        (68, 22, false),
    ] {
        backend.resize(w, h);
        p.deck.compact = compact;
        for lang in [Language::English, Language::Chinese] {
            p.lang = lang;
            p.tools.page = Page::Board;
            display
                .refresh(&mut backend, &mut p, &s, true, false)
                .unwrap();
            let hits = p.deck.hits.len();
            for level in [0.5, 1.01, 0.00002, 0.] {
                p.deck.meters[0].level = level;
                p.deck.meters[0].clip_until = (level > 1.).then(Instant::now);
                p.deck.meters[1].level = level * 0.01;
                display
                    .refresh(&mut backend, &mut p, &s, false, true)
                    .unwrap();
                assert_eq!(hits, p.deck.hits.len());
                let mut full = Buffer::empty(Rect::new(0, 0, w, h));
                view::draw(&mut full, &mut p, &s);
                assert_eq!(display.frame(), &full);
            }
            p.tools.page = Page::Chain;
            display
                .refresh(&mut backend, &mut p, &s, true, false)
                .unwrap();
            let frozen = display.frame().clone();
            p.deck.meters[0].level = 0.8;
            display
                .refresh(&mut backend, &mut p, &s, false, true)
                .unwrap();
            assert_eq!(display.frame(), &frozen);
        }
    }
}

#[test]
fn diagnostics_and_limiter_warning_fit_both_languages_and_layouts() {
    use ratatui_core::buffer::Buffer;
    let mut p = panel();
    let settings = Settings::default();
    p.deck.limiting = true;
    for lang in [Language::English, Language::Chinese] {
        p.lang = lang;
        for (w, h) in [(40, 13), (110, 34)] {
            let mut buf = Buffer::empty(Rect::new(0, 0, w, h));
            p.tools.page = Page::Performance;
            view::draw(&mut buf, &mut p, &settings);
            let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
            for label in ["P99", "POST", "XRUN", lang.red_label()] {
                assert!(text.replace(' ', "").contains(label), "{label} missing");
            }
            p.tools.page = Page::Board;
            buf.reset();
            view::draw(&mut buf, &mut p, &settings);
            let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(text.contains("LIMIT"));
        }
    }
}

#[test]
fn english_pages_and_live_language_switch() {
    use crossterm::event::MouseEvent;
    use ratatui_core::buffer::Buffer;

    let mut p = panel();
    let settings = Settings {
        home: "test-library".into(),
        ..Settings::default()
    };
    p.session.set_master_db(-11);
    p.session.set_muted(true);
    let render = |p: &mut Panel| {
        let mut buf = Buffer::empty(Rect::new(0, 0, 110, 34));
        view::draw(&mut buf, p, &settings);
        buf.content.iter().map(|c| c.symbol()).collect::<String>()
    };
    for (page, title) in [
        (Page::Board, "F6 EN"),
        (Page::Chain, "SIGNAL CHAIN"),
        (Page::Add, "ADD EFFECT"),
        (Page::Library, "LOCAL LIBRARY"),
        (Page::Jam, "PRACTICE"),
        (Page::Looper, "LOOPER"),
        (Page::Routing, "ROUTING"),
        (Page::Setlist, "SETLIST"),
        (Page::Scenes, "SCENES"),
        (Page::Calibrate, "GAIN CALIBRATION"),
        (Page::Save, "SAVE PRESET"),
    ] {
        p.tools.page = page;
        let screen = render(&mut p);
        assert!(screen.contains(title), "{page:?}");
        assert!(
            !screen
                .chars()
                .any(|ch| ('\u{4e00}'..='\u{9fff}').contains(&ch)),
            "{page:?}"
        );
    }

    p.tools.page = Page::Board;
    p.tools.begin_save("My 音色");
    p.tools.save.confirm = true;
    p.dispatch(KeyCode::F(6).into(), &settings).unwrap();
    assert_eq!(p.lang, Language::Chinese);
    assert!(render(&mut p).contains("SAVE AS"));
    assert_eq!(p.tools.page, Page::Save);
    assert_eq!(p.tools.save.name, "My 音色");
    assert!(p.tools.save.confirm);

    p.dispatch(KeyCode::Esc.into(), &settings).unwrap();
    p.tools.page = Page::Library;
    p.tools.query = Some("音色 ABC".into());
    let mut repeat = KeyEvent::from(KeyCode::F(6));
    repeat.kind = KeyEventKind::Repeat;
    p.dispatch(repeat, &settings).unwrap();
    assert_eq!(p.lang, Language::Chinese);
    for help in [false, true] {
        if help {
            assert_eq!(p.tools.query.as_deref(), Some("音色 ABC"));
            p.dispatch(KeyCode::Esc.into(), &settings).unwrap();
            p.dispatch(KeyCode::F(1).into(), &settings).unwrap();
        }
        let _ = render(&mut p);
        let (area, _) = p
            .deck
            .hits
            .iter()
            .find(|(_, hit)| matches!(hit, Hit::Key(KeyCode::F(6))))
            .unwrap();
        let click = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: area.x,
            row: area.y,
            modifiers: KeyModifiers::NONE,
        });
        let before = p.lang;
        assert!(!p.input(click, &settings).unwrap().unwrap());
        assert_ne!(before, p.lang);
        assert_eq!(p.deck.help, help);
    }
    assert_eq!(p.tools.page, Page::Library);
    assert_eq!(p.session.master_db(), -11);
    assert!(p.session.muted());
}

#[test]
fn layouts_fit_small_normal_and_wide_terminals() {
    use ratatui_core::buffer::Buffer;
    let mut p = panel();
    let s = Settings::default();
    for (w, h) in [
        (1, 1),
        (39, 12),
        (40, 13),
        (52, 15),
        (56, 16),
        (67, 21),
        (68, 22),
        (76, 22),
        (80, 24),
        (89, 27),
        (90, 28),
        (98, 32),
        (105, 34),
        (130, 41),
        (188, 56),
    ] {
        for lang in [Language::English, Language::Chinese] {
            p.lang = lang;
            for mode in 0..16 {
                p.tools.page = match mode {
                    4 => Page::Chain,
                    5 => Page::Add,
                    6 => Page::Library,
                    7 => Page::Jam,
                    8 => Page::Save,
                    9 => Page::Calibrate,
                    10 => Page::Compare,
                    11 => Page::Performance,
                    12 => Page::Scenes,
                    13 => Page::Looper,
                    14 => Page::Routing,
                    15 => Page::Setlist,
                    _ => Page::Board,
                };
                p.session = Session::new(
                    if mode == 1 {
                        Preset::external(
                            Some(std::path::Path::new("很长的模型名字\x1b[2J\n.nam")),
                            None,
                            false,
                        )
                    } else {
                        factory(1)
                    },
                    s.format(),
                    s.gain_db,
                    vec![],
                    vec![],
                );
                p.deck.compact = mode == 2;
                p.deck.help = mode == 3;
                let area = Rect::new(0, 0, w, h);
                let mut buf = Buffer::empty(area);
                view::draw(&mut buf, &mut p, &s);
                assert!(buf
                    .content
                    .iter()
                    .all(|c| !c.symbol().chars().any(char::is_control)));
                assert!(p
                    .deck
                    .hits
                    .iter()
                    .all(|(r, _)| r.right() <= w && r.bottom() <= h));
                if w >= 40 && h >= 13 {
                    let (switch, _) = p
                        .deck
                        .hits
                        .iter()
                        .find(|(_, hit)| matches!(hit, Hit::Key(KeyCode::F(6))))
                        .expect("every page should offer language switching");
                    if !p.deck.help {
                        for (area, hit) in &p.deck.hits {
                            if !matches!(hit, Hit::Key(KeyCode::F(6))) {
                                assert!(
                                    !area.intersects(*switch),
                                    "overlapping language button at {w} × {h}"
                                );
                            }
                        }
                    }
                }
                if w >= 40 && h >= 13 && p.tools.page == Page::Chain {
                    for kind in Kind::ALL {
                        assert_eq!(
                            p.deck
                                .hits
                                .iter()
                                .filter(|(_, hit)| matches!(hit,Hit::Bank(k) if k==kind))
                                .count(),
                            1
                        );
                    }
                }
                if w >= 40 && !p.deck.help && p.tools.page == Page::Board {
                    assert_eq!(
                        p.deck
                            .hits
                            .iter()
                            .filter(|(_, a)| matches!(a, Hit::Knob(_)))
                            .count(),
                        4
                    );
                    assert_eq!(
                        p.deck
                            .hits
                            .iter()
                            .filter(|(_, a)| matches!(a, Hit::Switch(_)))
                            .count(),
                        4
                    );
                }
            }
        }
    }
}

#[test]
fn file_pedal_choices_render_and_failed_changes_keep_the_old_setting() {
    let settings = Settings::default();
    let mut p = panel();
    let missing = std::env::temp_dir().join(format!("rl-{}-unavailable.nam", std::process::id()));
    let mut board = Preset::external(Some(&missing), Some(&missing.with_extension("wav")), false);
    board.lanes[0][0].set(2, 2);
    board.lanes[0][1].set(1, 1);
    board.lanes[0][1].set(2, 1);
    p.session = Session::new(board.clone(), settings.format(), 0, vec![], vec![]);
    p.tools.page = Page::Chain;
    for (w, h) in [(52, 16), (80, 24), (130, 40)] {
        for (row, knob, label) in [(1, 2, "Reference"), (2, 1, "8192"), (2, 2, "On")] {
            p.tools.select(0, row);
            for _ in 0..knob {
                p.dispatch(KeyCode::Tab.into(), &settings).unwrap();
            }
            let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, w, h));
            view::draw(&mut buf, &mut p, &settings);
            let text: String = buf.content.iter().map(|cell| cell.symbol()).collect();
            assert!(text.contains(label), "{w}x{h} missing {label}");
            let (r, _) = p
                .deck
                .hits
                .iter()
                .find(|(_, hit)| matches!(hit,Hit::Parameter(i) if *i==knob))
                .unwrap();
            let scroll = Event::Mouse(crossterm::event::MouseEvent {
                kind: MouseEventKind::ScrollDown,
                column: r.x + 1,
                row: r.y,
                modifiers: KeyModifiers::NONE,
            });
            assert!(p.input(scroll, &settings).unwrap().is_err());
            assert_eq!(p.session.board(), &board);
        }
    }
}

#[test]
fn dual_delay_knobs_follow_tabs_and_clickable_pages() {
    let mut p = panel();
    let settings = Settings::default();
    p.recall(factory(4)).unwrap();
    p.tools.page = Page::Chain;
    p.tools.select(2, 1);
    for (w, h) in [(52, 16), (80, 24), (104, 28), (130, 40)] {
        for i in 0..9 {
            let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, w, h));
            view::draw(&mut buf, &mut p, &settings);
            assert_eq!(p.tools.param, i);
            assert!(p
                .deck
                .hits
                .iter()
                .any(|(_, hit)| matches!(hit, Hit::Parameter(k) if *k == i)));
            p.dispatch(KeyCode::Tab.into(), &settings).unwrap();
        }
    }
    assert_eq!(p.tools.param, 0);
    let mut buf = ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, 130, 40));
    view::draw(&mut buf, &mut p, &settings);
    let (r, _) = p
        .deck
        .hits
        .iter()
        .find(|(_, hit)| matches!(hit, Hit::Parameter(3)))
        .unwrap();
    let click = Event::Mouse(crossterm::event::MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: r.x + 1,
        row: r.y,
        modifiers: KeyModifiers::NONE,
    });
    assert!(!p.input(click, &settings).unwrap().unwrap());
    assert_eq!(p.tools.param, 3);
    p.dispatch(KeyCode::Right.into(), &settings).unwrap();
    assert_eq!(p.session.board().lanes[2][0].values[3], 41);
    p.dispatch(KeyCode::BackTab.into(), &settings).unwrap();
    assert_eq!(p.tools.param, 2);
}

#[test]
fn dragging_from_the_bank_previews_then_commits_once_and_can_be_cancelled() {
    use crossterm::event::MouseEvent;
    use MouseEventKind::{Down, Drag, Up};
    let mut p = panel();
    let settings = Settings::default();
    p.tools.page = Page::Chain;
    let draw = |p: &mut Panel| {
        view::draw(
            &mut ratatui_core::buffer::Buffer::empty(Rect::new(0, 0, 104, 28)),
            p,
            &settings,
        );
    };
    let pointer = |p: &mut Panel, kind, (column, row)| {
        let event = Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        });
        assert!(!p.input(event, &settings).unwrap().unwrap());
        draw(p);
    };
    draw(&mut p);
    let find = |accept: fn(Hit) -> bool| {
        let (rect, _) = p.deck.hits.iter().find(|(_, hit)| accept(*hit)).unwrap();
        (rect.x + 1, rect.y)
    };
    let chorus = find(|h| matches!(h, Hit::Bank(Kind::Chorus)));
    let b = find(|h| matches!(h, Hit::Pedal(Slot { lane: 1, index: 0 })));
    let a = find(|h| matches!(h, Hit::Pedal(Slot { lane: 0, index: 0 })));
    let left = MouseButton::Left;
    pointer(&mut p, Down(left), chorus);
    pointer(&mut p, Drag(left), b);
    assert!(p.session.board().lanes[1].is_empty());
    pointer(&mut p, Up(left), b);
    assert_eq!(p.session.board().lanes[1].len(), 1);
    let saved = p.session.board().clone();
    pointer(&mut p, Down(left), b);
    pointer(&mut p, Drag(left), a);
    pointer(&mut p, Up(left), (0, 0));
    assert_eq!(p.session.board(), &saved);
    pointer(&mut p, Down(left), b);
    pointer(&mut p, Up(left), a);
    assert!(p.session.board().lanes[1].is_empty());
    assert_eq!(p.session.board().lanes[0][0], saved.lanes[1][0]);
}

#[test]
fn monitoring_starts_at_unity_with_stream_closed() {
    let mut p = panel();
    assert!(!p.session.is_monitoring());
    assert_eq!(p.session.master_db(), 0);
    p.recall(factory(4)).unwrap();
    assert_eq!(p.session.master_db(), 0);
}

#[test]
fn master_keys_stop_at_symmetric_limits() {
    let mut p = panel();
    let s = Settings::default();
    for (key, count, target) in [('+', 61, 60), ('-', 121, -60), ('+', 60, 0)] {
        for _ in 0..count {
            p.dispatch(KeyCode::Char(key).into(), &s).unwrap();
        }
        assert_eq!(p.session.master_db(), target);
    }
    assert!(!p.session.dirty());
}

#[test]
fn presets_and_individual_switches_preserve_master_and_mute() {
    let mut p = panel();
    p.session.set_muted(true);
    p.session.set_master_db(-24);
    p.session.change(0, None).unwrap();
    p.session.change(1, None).unwrap();
    p.session.change(2, None).unwrap();
    assert!(p.session.dials().drive_off && p.session.dials().tone_off && p.session.dials().echo);
    p.recall(factory(2)).unwrap();
    assert_eq!(*p.session.board(), factory(2));
    assert!(p.session.muted());
    assert_eq!(p.session.master_db(), -24);
    p.deck.knob = 2;
    for _ in 0..100 {
        p.session.change(2, Some(-1)).unwrap();
    }
    assert_eq!(p.session.dials().level, 0);
    assert!(!p.session.dials().echo);
    p.session.change(2, None).unwrap();
    assert!(p.session.dials().echo && p.session.dials().level > 0);
}

#[test]
fn peak_decays_and_clip_indicator_expires() {
    let now = Instant::now();
    let mut meter = Meter::default();
    meter.tick(1., now, 0.);
    meter.tick(0., now + Duration::from_millis(200), 0.5);
    assert_eq!(meter.level, 0.5);
    assert!(meter.clip_until.is_some());
    meter.tick(0., now + Duration::from_secs(1), 0.1);
    assert!(meter.clip_until.is_none());
}

#[test]
fn meters_keep_pre_and_post_limiter_peaks_separate() {
    let mut deck = Deck::new();
    deck.tick(Some(Levels {
        input: 0.5,
        output: 2.,
        protected: 0.8912509,
        reduction_db: 7.0206,
        limiting: true,
    }));
    assert_eq!(
        deck.meters.each_ref().map(|m| m.level),
        [0.5, 2., 0.8912509]
    );
    assert_eq!(deck.reduction_db, 7.0206);
    assert!(deck.limiting);
    deck.tick(None);
    assert_eq!(deck.meters.each_ref().map(|m| m.level), [0.; 3]);
    assert!(!deck.limiting);
}

#[test]
fn release_desktop_locks_from_the_board() {
    let mut locks = rifflumen::dsp::locks::Locks::default();
    locks
        .set(rifflumen::dsp::locks::Lock::Input, Some([5, 0, 0]))
        .unwrap();
    let settings = Settings::default();
    let mut p = panel();
    p.session.set_locks(locks).unwrap();
    p.dispatch(
        KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
        &settings,
    )
    .unwrap();
    assert_eq!(p.session.locks().count(), 0);
}

#[test]
fn terminal_shows_and_clears_instrument_eq_even_without_global_locks() {
    use ratatui_core::buffer::Buffer;
    let mut p = panel();
    let settings = Settings::default();
    for lang in [Language::English, Language::Chinese] {
        p.lang = lang;
        for held in [false, true] {
            let mut locks = p.session.locks();
            locks.set_compensation([0, -2, 1, 0]).unwrap();
            if held {
                locks
                    .set(rifflumen::dsp::locks::Lock::Input, Some([3, 0, 0]))
                    .unwrap();
            }
            p.session.set_locks(locks).unwrap();
            let mut buf = Buffer::empty(Rect::new(0, 0, 110, 34));
            view::draw(&mut buf, &mut p, &settings);
            let text = buf.content.iter().map(|c| c.symbol()).collect::<String>();
            assert!(text.contains("EQ") && text.contains("Ctrl+G"));
            p.dispatch(
                KeyEvent::new(KeyCode::Char('g'), KeyModifiers::CONTROL),
                &settings,
            )
            .unwrap();
            assert_eq!(p.session.locks(), Default::default());
        }
    }
}
