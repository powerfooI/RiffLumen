use super::{
    playing::{keys, Fixture},
    *,
};
use rifflumen::persistence::Access;
use std::fs;

const RECOVERY: &str = "recovery.json";

#[test]
fn crash_copy_debounces_edits_restores_safely_and_is_retired_on_clean_exit() {
    let f = Fixture::new("recovery");
    let s = &f.0;
    let now = Instant::now();
    let path = s.home.join(RECOVERY);
    let mut p = panel();
    p.open_store(s).finish(p.snapshot()).unwrap();
    let original = fs::read(s.home.join("session.json")).unwrap();
    let mut backup = p.open_store(s);
    p.tools.collection = 1;
    backup.poll(p.snapshot(), true, now).unwrap();
    assert!(!backup.pending());
    keys(&mut p, s, "5]");
    backup.poll(p.snapshot(), true, now).unwrap();
    p.tools.shelf.append_song(&p.session).unwrap();
    p.session.set_master_db(24);
    backup
        .poll(p.snapshot(), true, now + Duration::from_secs(1))
        .unwrap();
    backup
        .poll(p.snapshot(), false, now + Duration::from_secs(2))
        .unwrap();
    assert!(!path.exists());
    backup
        .poll(p.snapshot(), false, now + Duration::from_secs(3))
        .unwrap();
    assert!(matches!(panel().open_store(s).access(), Access::Busy));
    drop(backup);
    assert!(path.exists());
    assert_eq!(fs::read(s.home.join("session.json")).unwrap(), original);
    let mut resumed = panel();
    let mut next = resumed.open_store(s);
    assert!(resumed.deck.recovering);
    resumed.recover(&mut next).unwrap();
    assert_eq!(resumed.session.board(), p.session.board());
    assert_eq!(resumed.session.saved(), &factory(4));
    assert_eq!(resumed.tools.shelf.setlist(), p.tools.shelf.setlist());
    assert!(!resumed.session.is_monitoring());
    assert_eq!(resumed.session.master_db(), 0);
    next.finish(resumed.snapshot()).unwrap();
    assert!(!path.exists());
    assert_ne!(fs::read(s.home.join("session.json")).unwrap(), original);
}

#[test]
fn continuous_edits_checkpoint_and_a_failed_final_save_keeps_the_copy() {
    let f = Fixture::new("continuous");
    let s = &f.0;
    let mut p = panel();
    let mut backup = p.open_store(s);
    let start = Instant::now();
    for i in 0..=10 {
        keys(&mut p, s, if i % 2 == 0 { "5" } else { "4" });
        backup
            .poll(p.snapshot(), true, start + Duration::from_secs(i))
            .unwrap();
    }
    assert!(backup.pending());
    fs::create_dir(s.home.join("session.json")).unwrap();
    assert!(backup.finish(p.snapshot()).is_err());
    assert!(s.home.join(RECOVERY).exists());
}

#[test]
fn explicit_board_defers_recovery_and_invalid_copy_never_replaces_a_session() {
    let mut f = Fixture::new("recovery-error");
    let mut p = panel();
    let path = f.0.home.join(RECOVERY);
    fs::write(&path, "{").unwrap();
    f.0.explicit.board = true;
    assert!(matches!(p.open_store(&f.0).access(), Access::Deferred));
    assert!(!p.deck.recovering);
    f.0.explicit.board = false;
    let mut store = p.open_store(&f.0);
    assert!(p.recover(&mut store).is_err());
    assert_eq!(p.session.board(), &factory(1));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    store.discard().unwrap();
    assert!(!path.exists());
}

#[test]
fn valid_crash_copy_remains_accessible_if_the_normal_session_cannot_load() {
    let f = Fixture::new("recovery-protected");
    let s = &f.0;
    let mut edited = panel();
    let clean = edited.open_store(s);
    keys(&mut edited, s, "5]");
    let copy = s.home.join(RECOVERY);
    clean.finish(edited.snapshot()).unwrap();
    fs::rename(s.home.join("session.json"), &copy).unwrap();
    let original = fs::read(&copy).unwrap();
    let normal = s.home.join("session.json");
    fs::write(&normal, "{").unwrap();

    let mut resumed = panel();
    let mut backup = resumed.open_store(s);
    assert!(resumed.deck.recovering);
    resumed.recover(&mut backup).unwrap();
    assert_eq!(resumed.session.board(), edited.session.board());
    assert!(!resumed.session.is_monitoring());
    let now = Instant::now();
    keys(&mut resumed, s, "4");
    backup.poll(resumed.snapshot(), true, now).unwrap();
    backup
        .poll(resumed.snapshot(), false, now + Duration::from_secs(3))
        .unwrap();
    backup.finish(resumed.snapshot()).unwrap();
    assert_eq!(fs::read_to_string(normal).unwrap(), "{");
    assert_eq!(fs::read(copy).unwrap(), original);
}

#[test]
fn a_new_writer_uses_the_last_owners_committed_board() {
    let f = Fixture::new("recovery-owner");
    let s = &f.0;
    let mut owner = panel();
    let writer = owner.open_store(s);
    keys(&mut owner, s, "5]");
    let mut next = panel();
    assert!(matches!(next.open_store(s).access(), Access::Busy));
    assert_ne!(owner.session.board(), next.session.board());
    writer.finish(owner.snapshot()).unwrap();
    let mut second = next.open_store(s);
    assert_eq!(next.session.board(), owner.session.board());
    second.poll(next.snapshot(), true, Instant::now()).unwrap();
    assert!(!second.pending());
}
