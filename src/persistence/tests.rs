use super::*;
use crate::{library::Entry, preset::factory, Format};
use std::time::Duration;

fn session() -> Session {
    Session::new(
        factory(1),
        Format {
            rate: 48_000,
            size: 128,
        },
        0,
        vec![],
        vec![],
    )
}

fn snapshot<'a>(session: &'a Session, shelf: &'a Shelf) -> Snapshot<'a> {
    Snapshot {
        session,
        shelf,
        language: Language::Chinese,
        compact: true,
    }
}

#[test]
fn old_files_restore_without_new_fields_and_keep_relative_paths() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let path = home.join(FILE);
    // v1 sessions from before setlists and trails were introduced.
    let data = serde_json::json!({
        "version": 1, "language": "zh-CN", "compact": true,
        "gain_db": 12, "input": null, "output": {"id":"offline","channel":0},
        "board": factory(4), "saved": factory(2), "matching": true,
        "shelf": { "favorites": [Entry::File("models/amp.nam".into())], "recent": [] },
    });
    fs::write(&path, data.to_string())?;
    let mut s = session();
    let (store, loaded) = Store::open(home, &mut s, Overrides::default());
    let prefs = loaded?.unwrap();
    assert_eq!(prefs.language, Some(Language::Chinese));
    assert!(prefs.compact && prefs.route_missing && s.trails() && s.comparison().enabled);
    assert!(!s.is_monitoring());
    assert_eq!(s.master_db(), 0);
    assert_eq!(s.board(), &factory(4));
    assert_eq!(s.saved(), &factory(2));
    assert!(prefs.shelf.setlist().is_empty());
    assert_eq!(
        prefs.shelf.favorites(),
        &[Entry::File(home.join("models/amp.nam"))]
    );
    store.finish(snapshot(&s, &prefs.shelf))?;
    let saved: serde_json::Value = serde_json::from_slice(&fs::read(path)?)?;
    assert_eq!(saved["shelf"]["favorites"], data["shelf"]["favorites"]);
    assert_eq!(saved["language"], "zh");
    Ok(())
}

#[test]
fn instrument_links_and_chain_assets_move_with_the_library() -> Result<()> {
    use crate::preset::{Kind, Pedal, Preset};
    let old = tempfile::tempdir()?;
    let new = tempfile::tempdir()?;
    let mut s = session();
    let mut shelf = Shelf::default();
    let bank = &mut shelf.instruments;
    bank.save(&mut s, "Tour")?;
    bank.bind_preset(0, Some(Entry::File(old.path().join("presets/Glass.json"))))?;
    let mut board = Preset::empty("Tour");
    board.lanes[2].push(Pedal::asset(Kind::Ir, old.path().join("cabs/room.wav")));
    bank.store_chain(0, &Session::new(board, s.format(), 0, vec![], vec![]))?;

    // Unavailable files must not prevent the rest of the library from opening.
    State::capture(old.path(), snapshot(&s, &shelf))?.write(&new.path().join(FILE))?;
    let loaded = State::read(new.path(), FILE, &mut s, Overrides::default())?.unwrap();
    let saved = &loaded.shelf.instruments.entries()[0];
    assert_eq!(
        saved.preset,
        Some(Entry::File(new.path().join("presets/Glass.json")))
    );
    assert_eq!(
        saved.chain.as_ref().unwrap().lanes[2][0].file,
        Some(new.path().join("cabs/room.wav"))
    );
    Ok(())
}

#[test]
fn only_the_owner_can_resolve_a_pending_copy_and_commit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let mut s = session();
    let mut shelf = Shelf::default();
    let (mut store, restored) = Store::open(home, &mut s, Overrides::default());
    assert!(restored?.is_none());
    let now = Instant::now();
    shelf.visit(Entry::Factory(4));
    s.apply(factory(4))?;
    shelf.append_song(&s)?;
    s.set_master_db(25);
    store.poll(snapshot(&s, &shelf), true, now)?;
    store.poll(snapshot(&s, &shelf), false, now + Duration::from_secs(2))?;
    drop(store); // wait for the worker but simulate an unclean exit
    let copy = fs::read(home.join(RECOVERY))?;

    let mut s = session();
    let (mut owner, loaded) = Store::open(home, &mut s, Overrides::default());
    assert!(loaded?.is_none() && owner.needs_recovery());
    let mut other = session();
    let (mut second, _) = Store::open(home, &mut other, Overrides::default());
    assert!(matches!(second.access(), Access::Busy));
    assert!(second.discard().is_err());
    assert!(second.recover(&mut other).is_err());
    second.finish(snapshot(&other, &Shelf::default()))?;
    owner.poll(snapshot(&s, &shelf), true, now)?;
    assert!(!owner.pending());
    owner.finish(snapshot(&s, &shelf))?;
    assert!(!home.join(FILE).exists());
    assert_eq!(fs::read(home.join(RECOVERY))?, copy);

    let (mut owner, _) = Store::open(home, &mut s, Overrides::default());
    let restored = owner.recover(&mut s)?;
    assert!(matches!(owner.access(), Access::Writable));
    assert!(owner.discard().is_err());
    assert_eq!(s.master_db(), 0);
    assert!(!s.is_monitoring());
    assert_eq!(s.board(), &factory(4));
    assert_eq!(s.saved(), &factory(1));
    assert_eq!(restored.shelf.setlist(), &[factory(4)]);
    assert_eq!(restored.shelf.recent(), &[Entry::Factory(4)]);
    owner.finish(snapshot(&s, &restored.shelf))?;
    assert!(home.join(FILE).exists());
    assert!(!home.join(RECOVERY).exists());
    Ok(())
}

#[test]
fn an_invalid_session_cannot_be_replaced_even_if_recovery_succeeds() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let mut s = session();
    let shelf = Shelf::default();
    let saved = home.join(FILE);
    let copy = home.join(RECOVERY);
    fs::write(&saved, "{")?;
    State::capture(home, snapshot(&s, &shelf))?.write(&copy)?;
    let original = fs::read(&copy)?;
    s.set_master_db(10);
    let (mut store, result) = Store::open(home, &mut s, Overrides::default());
    assert!(result.is_err());
    assert_eq!(s.master_db(), 0);
    assert!(matches!(
        store.access(),
        Access::RecoveryPending { read_only: true }
    ));
    store.recover(&mut s)?;
    assert!(matches!(store.access(), Access::Protected));
    s.recall(factory(2))?;
    store.poll(snapshot(&s, &shelf), true, Instant::now())?;
    assert!(!store.pending());
    store.finish(snapshot(&s, &shelf))?;
    assert_eq!(fs::read_to_string(saved)?, "{");
    assert_eq!(fs::read(copy)?, original);
    Ok(())
}

#[test]
fn reverting_to_the_clean_board_after_recovery_counts_as_an_edit() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let home = dir.path();
    let shelf = Shelf::default();
    let mut s = session();
    State::capture(home, snapshot(&s, &shelf))?.write(&home.join(FILE))?;
    s.recall(factory(4))?;
    State::capture(home, snapshot(&s, &shelf))?.write(&home.join(RECOVERY))?;

    let (mut owner, _) = Store::open(home, &mut s, Overrides::default());
    let restored = owner.recover(&mut s)?;
    assert_eq!(s.board(), &factory(4));
    s.recall(factory(1))?;
    let now = Instant::now();
    owner.poll(snapshot(&s, &restored.shelf), true, now)?;
    assert!(owner.pending());
    owner.poll(
        snapshot(&s, &restored.shelf),
        false,
        now + Duration::from_secs(2),
    )?;
    drop(owner);
    let (mut next, _) = Store::open(home, &mut s, Overrides::default());
    next.recover(&mut s)?;
    assert_eq!(s.board(), &factory(1));
    Ok(())
}

#[test]
fn command_line_format_overrides_are_independent_and_invalid_snapshots_are_atomic() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let file = tmp.path().join(FILE);
    let source = session();
    let mut state = State::capture(tmp.path(), snapshot(&source, &Shelf::default()))?;
    let mut v = serde_json::to_value(&state)?;
    for (rate, buffer, expected) in [
        (true, false, (48000, 64)),
        (false, true, (44100, 128)),
        (false, false, (44100, 64)),
    ] {
        v["format"] = serde_json::json!({"rate":44100,"size":64});
        std::fs::write(&file, serde_json::to_vec(&v)?)?;
        let mut s = session();
        State::read(
            tmp.path(),
            FILE,
            &mut s,
            Overrides {
                rate,
                buffer,
                ..Default::default()
            },
        )?;
        assert_eq!((s.format().rate, s.format().size), expected);
    }
    v["format"]["size"] = 12.into();
    v["board"] = serde_json::to_value(factory(2))?;
    state = serde_json::from_value(v)?;
    state.write(&file)?;
    let mut s = session();
    assert!(State::read(tmp.path(), FILE, &mut s, Overrides::default()).is_err());
    assert_eq!(s.board(), source.board());
    assert_eq!(s.format(), source.format());
    Ok(())
}
