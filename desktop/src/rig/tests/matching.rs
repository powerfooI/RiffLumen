use super::*;
use rifflumen::preset::Preset;
use Cue::*;

fn pair(dir: &Path, board: &Preset) -> Result<(PathBuf, PathBuf)> {
    use rifflumen::{
        practice::loudness,
        preset::{Kind, Pedal},
        wav, Rack,
    };
    let dry = dir.join("Studio DI.wav");
    let reference = dir.join("Reference Stack.wav");
    // 2 seconds of mono 48 kHz PCM16 reference plucks.
    let mut wav=b"RIFF\x24\xee\x02\0WAVEfmt \x10\0\0\0\x01\0\x01\0\x80\xbb\0\0\0\x77\x01\0\x02\0\x10\0data\0\xee\x02\0".to_vec();
    for v in loudness::reference(FORMAT.rate) {
        wav.extend_from_slice(&((v * 32768.) as i16).to_le_bytes());
    }
    std::fs::write(&dry, wav)?;
    let mut target = board.clone();
    target.lanes[2]
        .push(Pedal::new(Kind::Peq).with(&[125, 4, 8, 500, -5, 8, 2000, 3, 8, 8000, -4, 8]));
    target.level_db -= 3;
    wav::render(Rack::prepare(&target, FORMAT)?, &dry, &reference, 1., true)?;
    Ok((dry, reference))
}

#[test]
fn matching_is_cancelable_and_edits_only_the_selected_side() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let original = Preset::empty("Test");
    r.session.recall(original.clone())?;
    let (dry, reference) = pair(dir.path(), &original)?;
    r.act(Stage(Compare))?;
    r.act(Stage(ToneMatch))?;
    r.match_file(false, dry.clone());
    r.match_file(true, reference);
    r.act(Stage(AnalyzeMatch))?;
    r.act(Back)?;
    settle(&mut r)?;
    assert!(r.page == Page::Compare && r.match_report().is_none());
    assert_eq!(r.session.board(), &original);
    r.act(Stage(ToneMatch))?;
    r.act(Stage(AnalyzeMatch))?;
    settle(&mut r)?;
    let report = r.match_report().unwrap();
    assert!(report.error_after < report.error_before);
    let candidate = report.candidate.clone();
    assert_eq!(r.session.board(), &original);
    assert_eq!(r.session.history(), (0, 0));
    r.act(Stage(ApplyMatch))?;
    settle(&mut r)?;
    assert!(r.page == Page::Compare);
    assert_eq!(r.session.board(), &candidate);
    assert_eq!(r.session.alternate(), Some(&original));
    assert_eq!(r.session.history(), (1, 0));
    assert_eq!(
        r.selected.unwrap().pedal(&candidate).unwrap().kind,
        Kind::Peq
    );
    assert!(!r.session.transport().decoding());
    r.act(Stage(ReplayMatch))?;
    let start = Instant::now();
    while !r.session.poll_track()? {
        assert!(start.elapsed().as_secs() < 5);
        std::thread::sleep(std::time::Duration::from_millis(2));
    }
    assert_eq!(r.session.transport().path(), Some(dry.as_path()));
    assert!(r.session.transport().reamp());
    r.act(Stage(Swap))?;
    assert_eq!(r.session.board(), &original);
    r.act(Stage(Swap))?;
    r.act(Undo)?;
    assert_eq!(r.session.board(), &original);
    Ok(())
}

#[test]
fn dynamic_calibration_is_opt_in_reversible_and_never_falls_back_to_the_mic() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let mut r = open(dir.path());
    let board = Preset::empty("Dry");
    r.session.recall(board.clone())?;
    let (di, reference) = pair(dir.path(), &board)?;
    r.act(Stage(Compare))?;
    r.act(Stage(ToneMatch))?;
    r.match_file(false, di);
    r.match_file(true, reference);
    r.act(Stage(MatchSource(MatchMode::Usb)))?;
    assert!(r.reference_channels().is_none());
    assert!(r.reference_blocker().is_some());
    assert!(r.act(Stage(AnalyzeMatch)).is_err());
    assert!(!r.loading() && !r.session.has_audio_output());
    r.act(Stage(MatchSource(MatchMode::Reference)))?;
    r.act(Stage(AnalyzeMatch))?;
    settle(&mut r)?;
    let m = r.match_report().unwrap();
    let v = m.validation.as_ref().unwrap();
    assert!(!v.rejected);
    assert!(m.error_after < m.error_before);
    assert_eq!(r.session.history(), (0, 0));
    let accepted = m.candidate.clone();
    let review = |cmd| Stage(Review(cmd));
    r.act(review(ListenCommand::Panel))?;
    assert_eq!(r.listening().unwrap().audio.count(), 3);
    r.act(review(ListenCommand::Blind))?;
    r.act(review(ListenCommand::Select(2)))?;
    let listening = r.listening().unwrap();
    assert!(listening.open && listening.blind && !listening.playing());
    let order = listening.order;
    let mut sorted = order;
    sorted.sort();
    assert_eq!(sorted, [0, 1, 2]);
    assert!(r.act(review(ListenCommand::Toggle)).is_err());
    r.act(review(ListenCommand::Reveal))?;
    let listening = r.listening().unwrap();
    assert!(!listening.blind && listening.selected == 2);
    assert_eq!(listening.order, order);
    r.act(Back)?;
    assert!(r.page == Page::ToneMatch && !r.listening().unwrap().open);
    assert_eq!(r.session.history(), (0, 0));
    r.act(Stage(ApplyMatch))?;
    settle(&mut r)?;
    assert!(r.listening().is_none());
    assert_eq!(r.session.board(), &accepted);
    assert_eq!(r.session.alternate(), Some(&board));
    assert_eq!(r.session.history(), (1, 0));
    r.act(Undo)?;
    assert_eq!(r.session.board(), &board);
    assert!(!r.session.has_audio_output());
    Ok(())
}
