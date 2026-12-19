use super::{
    playing::{keys, Fixture},
    *,
};
use crate::tui::{recovery::Recovery, state::RECOVERY};
use std::fs;

#[test]
fn crash_copy_debounces_edits_restores_safely_and_is_retired_on_clean_exit() {
    let f = Fixture::new("recovery");
    let s = &f.0;
    let now = Instant::now();
    let path = s.home.join(RECOVERY);
    let mut p = panel();
    p.remember(s).unwrap();
    let original = fs::read(s.home.join("session.json")).unwrap();
    let mut backup = Recovery::open(&mut p, s).unwrap().unwrap();
    p.tools.shelf.filter = 1;
    backup.poll(&p, s, true, now).unwrap();
    assert!(!backup.pending());
    keys(&mut p, s, "5]");
    backup.poll(&p, s, true, now).unwrap();
    p.tools.shelf.setlist.push(p.session.board().clone());
    p.session.set_master_db(24);
    backup
        .poll(&p, s, true, now + Duration::from_secs(1))
        .unwrap();
    backup
        .poll(&p, s, false, now + Duration::from_secs(2))
        .unwrap();
    assert!(!path.exists());
    backup
        .poll(&p, s, false, now + Duration::from_secs(3))
        .unwrap();
    backup.join().unwrap();
    assert!(path.exists());
    assert!(Recovery::open(&mut panel(), s).unwrap().is_none());
    drop(backup);
    assert_eq!(fs::read(s.home.join("session.json")).unwrap(), original);
    let mut resumed = panel();
    let mut next = Recovery::open(&mut resumed, s).unwrap().unwrap();
    assert!(resumed.deck.recovering);
    resumed.recover(s).unwrap();
    assert_eq!(resumed.session.board(), p.session.board());
    assert_eq!(resumed.session.saved(), &factory(4));
    assert_eq!(resumed.tools.shelf.setlist, p.tools.shelf.setlist);
    assert!(!resumed.session.is_monitoring());
    assert_eq!(resumed.session.master_db(), 0);
    next.finish(&resumed, s).unwrap();
    assert!(!path.exists());
    assert_ne!(fs::read(s.home.join("session.json")).unwrap(), original);
}

#[test]
fn continuous_edits_checkpoint_and_a_failed_final_save_keeps_the_copy() {
    let f = Fixture::new("continuous");
    let s = &f.0;
    let mut p = panel();
    let mut backup = Recovery::open(&mut p, s).unwrap().unwrap();
    let start = Instant::now();
    for i in 0..=10 {
        keys(&mut p, s, if i % 2 == 0 { "5" } else { "4" });
        backup
            .poll(&p, s, true, start + Duration::from_secs(i))
            .unwrap();
    }
    backup.join().unwrap();
    assert!(s.home.join(RECOVERY).exists());
    fs::create_dir(s.home.join("session.json")).unwrap();
    assert!(backup.finish(&p, s).is_err());
    assert!(s.home.join(RECOVERY).exists());
}

#[test]
fn explicit_board_defers_recovery_and_invalid_copy_never_replaces_a_session() {
    let mut f = Fixture::new("recovery-error");
    let mut p = panel();
    let path = f.0.home.join(RECOVERY);
    fs::write(&path, "{").unwrap();
    f.0.explicit.board = true;
    assert!(Recovery::open(&mut p, &f.0).unwrap().is_none());
    assert!(!p.deck.recovering);
    f.0.explicit.board = false;
    let _guard = Recovery::open(&mut p, &f.0).unwrap().unwrap();
    assert!(p.recover(&f.0).is_err());
    assert_eq!(p.session.board(), &factory(1));
    assert_eq!(fs::read_to_string(&path).unwrap(), "{");
    super::super::recovery::discard(&f.0).unwrap();
    assert!(!path.exists());
}

#[test]
fn valid_crash_copy_remains_accessible_if_the_normal_session_cannot_load() {
    let f = Fixture::new("recovery-protected");
    let s = &f.0;
    let mut edited = panel();
    keys(&mut edited, s, "5]");
    let copy = s.home.join(RECOVERY);
    edited
        .snapshot(s)
        .unwrap()
        .write(&copy, edited.lang)
        .unwrap();
    let original = fs::read(&copy).unwrap();
    let normal = s.home.join("session.json");
    fs::write(&normal, "{").unwrap();

    let mut resumed = panel();
    let mut backup = Recovery::open(&mut resumed, s).unwrap().unwrap();
    assert!(resumed.deck.recovering);
    resumed.recover(s).unwrap();
    assert_eq!(resumed.session.board(), edited.session.board());
    assert!(!resumed.session.is_monitoring());
    let now = Instant::now();
    keys(&mut resumed, s, "4");
    backup.poll(&resumed, s, true, now).unwrap();
    backup
        .poll(&resumed, s, false, now + Duration::from_secs(3))
        .unwrap();
    backup.finish(&resumed, s).unwrap();
    assert_eq!(fs::read_to_string(normal).unwrap(), "{");
    assert_eq!(fs::read(copy).unwrap(), original);
}

#[test]
fn a_new_writer_uses_the_last_owners_committed_board() {
    let f = Fixture::new("recovery-owner");
    let s = &f.0;
    let mut owner = panel();
    let mut writer = Recovery::open(&mut owner, s).unwrap().unwrap();
    keys(&mut owner, s, "5]");
    let mut next = panel();
    assert!(Recovery::open(&mut next, s).unwrap().is_none());
    assert_ne!(owner.session.board(), next.session.board());
    writer.finish(&owner, s).unwrap();
    drop(writer);
    let mut second = Recovery::open(&mut next, s).unwrap().unwrap();
    assert_eq!(next.session.board(), owner.session.board());
    second.poll(&next, s, true, Instant::now()).unwrap();
    assert!(!second.pending());
}
