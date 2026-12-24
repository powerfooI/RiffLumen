use super::*;
use rifflumen::{
    preset::Preset,
    session::{Song, MAX_SONGS},
};
use std::time::Duration;
use Cue::*;

fn measure(r: &mut Rig) -> Result<()> {
    let start = Instant::now();
    while r.stage.measure_at.is_some() || r.session.comparison().pending() {
        r.poll_levels(Instant::now())?;
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(!r.poll_levels(Instant::now())?);
    Ok(())
}

#[test]
fn exiting_an_untouched_comparison_keeps_preexisting_undo_and_redo() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(SetValue(0, 68))?;
    let first = r.session.board().clone();
    r.act(SetValue(0, 72))?;
    r.act(Undo)?;
    assert_eq!(r.session.history(), (1, 1));
    r.act(Stage(Compare))?;
    assert!(r.session.side_b() && r.session.comparison_is_duplicate());
    r.act(Back)?;
    assert!(r.session.comparison_is_duplicate());
    r.act(Stage(Keep))?;
    assert!(r.session.alternate().is_none() && !r.session.side_b());
    assert_eq!(r.session.history(), (1, 1));
    assert_eq!(r.session.board(), &first);
    r.act(Undo)?;
    assert_eq!(r.session.board(), &factory(4));
    Ok(())
}

#[test]
fn an_edited_copy_needs_confirmation_even_after_undo_or_switching_sides() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Stage(Compare))?;
    r.act(Back)?;
    r.act(SetValue(0, 68))?;
    assert!(!r.session.comparison_is_duplicate());
    r.act(Undo)?;
    assert_eq!(r.session.alternate(), Some(r.session.board()));
    assert!(!r.session.comparison_is_duplicate());
    r.act(Stage(Swap))?;
    assert!(!r.session.comparison_is_duplicate());
    r.act(Stage(Swap))?;
    r.act(Stage(Keep))?;
    assert_eq!(r.session.history(), (0, 1));
    Ok(())
}

#[test]
fn comparison_keeps_independent_sources_histories_and_monitor_controls() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Mute)?;
    r.act(Master(-8))?;
    r.act(SetValue(0, 68))?;
    let first = r.session.board().clone();
    r.act(Stage(Compare))?;
    assert!(r.page == Page::Compare && r.session.side_b());
    assert_eq!(r.session.board(), &first);
    assert_eq!(r.session.history(), (0, 0));
    r.act(Open(2))?;
    assert!(r.page == Page::Compare);
    assert_eq!(r.entry(), Some(Entry::Factory(2)));
    r.act(Back)?;
    r.act(Stage(Swap))?;
    assert_eq!(r.session.board(), &first);
    assert_eq!(r.entry(), Some(Entry::Factory(4)));
    r.act(Undo)?;
    assert_eq!(r.session.board(), &factory(4));
    assert_eq!(r.session.alternate(), Some(&factory(2)));
    r.act(Stage(Compare))?;
    r.act(Stage(Swap))?;
    r.act(Stage(Keep))?;
    assert_eq!(r.session.board(), &factory(2));
    assert!(r.session.alternate().is_none() && !r.session.side_b());
    assert!(r.session.muted() && r.session.master_db() == -8);
    assert!(r.page == Page::Parameters);
    r.act(Undo)?;
    assert_eq!(r.session.board(), &first);
    Ok(())
}

#[test]
fn loudness_work_is_debounced_and_only_changes_monitor_trim() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let base = Preset::empty("Reference");
    r.session.recall(base.clone())?;
    r.act(Stage(Compare))?;
    r.act(Stage(Match))?;
    for level in 1..=9 {
        r.act(Gain(Global::Level, level))?;
        assert!(!r.poll_levels(Instant::now())?);
    }
    assert!(!r.session.comparison().pending());
    r.act(GainGesture(Global::Level, false))?;
    measure(&mut r)?;
    let loud = r.session.board().clone();
    assert_eq!(loud.level_db, 9);
    assert!((r.session.comparison().trim + 9.).abs() < 0.02);
    r.act(Stage(Swap))?;
    assert_eq!(r.session.comparison().trim, 0.);
    assert_eq!(*r.session.board(), base);
    r.act(Stage(Swap))?;
    assert_eq!(*r.session.board(), loud);
    assert!((r.session.comparison().trim + 9.).abs() < 0.02);
    r.act(Stage(Match))?;
    assert_eq!(r.session.comparison().trim, 0.);
    assert_eq!(r.session.master_db(), 0);
    Ok(())
}

#[test]
fn a_silent_dry_take_invalidates_both_estimates_without_leaving_comparison() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let dry = dir.path().join("takes/silence-dry.wav");
    std::fs::create_dir_all(dry.parent().unwrap())?;
    let mut wav=b"RIFF\xa4\xbb\0\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\x80\xbb\0\0".to_vec();
    wav.resize(48044, 0);
    std::fs::write(&dry, wav)?;
    r.act(Stage(Compare))?;
    r.act(Open(0))?;
    r.act(Stage(Match))?;
    measure(&mut r)?;
    assert!(r.session.comparison().level(r.session.board()).is_some());
    r.act(Category(library::Category::Recording))?;
    settle(&mut r)?;
    r.act(Open(0))?;
    let start = Instant::now();
    while !r.session.poll_track()? {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(Duration::from_millis(2));
    }
    r.schedule_levels(false);
    measure(&mut r)?;
    assert!(r.page == Page::Compare && r.session.transport().reamp());
    let cmp = r.session.comparison();
    assert_eq!(cmp.trim, 0.);
    assert!(cmp.level(r.session.board()).is_none());
    assert!(cmp.level(r.session.alternate().unwrap()).is_none());
    r.act(PracticeCommand(Jam::Repeat))?;
    r.act(Stage(Swap))?;
    assert!(r.session.transport().mix().repeat);
    assert_eq!(r.session.transport().path(), Some(dry.as_path()));
    Ok(())
}

#[test]
fn scene_trio_recall_clear_and_session_preferences_round_trip() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let before = r.session.board().clone();
    r.act(Stage(Scenes))?;
    assert!(r.act(Stage(Recall(1))).is_err());
    r.act(Stage(Seed))?;
    assert!(r.act(Stage(Seed)).is_err());
    assert!(r.session.board().scene_matches(1));
    r.act(Stage(Recall(0)))?;
    assert_eq!(r.session.board().input_db, before.input_db - 9);
    r.act(Stage(Store(2)))?;
    assert!(r.session.board().scene_matches(2));
    r.act(Stage(Clear(2)))?;
    assert!(r.session.board().scenes[2].is_none());
    r.act(Undo)?;
    assert!(r.session.board().scene_matches(2));
    r.act(Stage(Trails))?;
    r.act(Stage(Match))?;
    r.act(Stage(Append))?;
    let board = r.session.board().clone();
    r.finish()?;
    let mut restored = open(dir.path());
    assert_eq!(restored.shelf.setlist(), std::slice::from_ref(&board));
    assert_eq!(restored.session.board(), &board);
    assert!(restored.session.comparison().enabled && !restored.session.trails());
    assert!(restored.stage.measure_at.is_some());
    restored.act(Practice)?;
    restored.act(Stage(Recall(1)))?;
    assert!(restored.page == Page::Practice);
    assert!(restored.session.board().scene_matches(1));
    Ok(())
}

#[test]
fn setlist_wraps_reorders_and_preserves_unsaved_snapshots() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    r.act(Stage(Setlist))?;
    r.act(Stage(StepSong(Song::Next)))?;
    r.act(Stage(Append))?;
    r.act(Open(1))?;
    assert!(r.page == Page::Setlist);
    r.act(Stage(Append))?;
    r.act(Stage(MoveSong(0)))?;
    assert_eq!(r.shelf.setlist(), [factory(1), factory(4)]);
    assert!(r.act(Stage(MoveSong(2))).is_err());
    r.act(Stage(StepSong(Song::Previous)))?;
    assert_eq!(r.entry(), Some(Entry::Factory(4)));
    r.act(Stage(StepSong(Song::Next)))?;
    assert_eq!(r.entry(), Some(Entry::Factory(1)));
    r.act(Stage(RemoveSong(0)))?;
    r.act(Stage(RemoveSong(0)))?;
    assert_eq!(r.stage.song, 0);
    assert_eq!(r.session.board(), &factory(1));
    for _ in 0..MAX_SONGS {
        r.act(Stage(Append))?;
    }
    assert!(r.act(Stage(Append)).is_err());
    assert_eq!(r.shelf.setlist().len(), MAX_SONGS);
    Ok(())
}

#[test]
fn broken_model_or_cancelled_job_cannot_move_the_cursor_or_switch_tones() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let file = dir.path().join("amp.nam");
    std::fs::write(&file, LINEAR)?;
    let amp = Preset::external(Some(&file), None, false);
    r.session.recall(amp.clone())?;
    r.act(Stage(Append))?;
    r.act(Stage(Compare))?;
    r.act(Open(0))?;
    r.act(Stage(Setlist))?;
    r.act(Stage(Append))?;
    let history = r.session.history();
    r.act(Stage(LoadSong(0)))?;
    assert!(r.loading());
    r.act(Back)?;
    settle(&mut r)?;
    std::fs::remove_file(&file)?;
    for cue in [Swap, LoadSong(0)] {
        r.act(Stage(cue))?;
        assert!(r.loading() && settle(&mut r).is_err());
        assert_eq!(r.stage.song, 1);
        assert_eq!(r.session.board(), &factory(0));
        assert_eq!(r.session.history(), history);
        assert_eq!(r.session.alternate(), Some(&amp));
    }
    std::fs::write(&file, LINEAR)?;
    r.act(Stage(Swap))?;
    settle(&mut r)?;
    assert_eq!(r.session.board(), &amp);
    r.act(Stage(Swap))?;
    r.act(Stage(LoadSong(0)))?;
    settle(&mut r)?;
    assert_eq!(r.stage.song, 0);
    assert_eq!(r.session.board(), &amp);
    Ok(())
}
