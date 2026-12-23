use super::*;

const FORMAT: Format = Format {
    rate: 48_000,
    size: 128,
};
fn notes() -> Vec<Frame> {
    loudness::reference(FORMAT.rate)
        .into_iter()
        .map(|x| [x; 2])
        .collect()
}

#[test]
fn recovers_post_eq_and_delayed_inverted_target_without_changing_scene() -> Result<()> {
    let mut board = Preset::empty("Clean");
    board.store_scene(0)?;
    let mut target = board.clone();
    target.lanes[2].push(filter([5, -4, 3, 0]));
    target.level_db = -3;
    let x = notes();
    let mut y = vec![[0.; 2]; 235];
    y.extend(
        render(&target, FORMAT, Locks::default(), &x)?
            .into_iter()
            .map(|f| f.map(|v| -v)),
    );
    let m = fit(&board, FORMAT, Locks::default(), &x, &y)?;
    assert!(m.correlation < -0.7);
    // The EQ phase response shifts the correlation peak slightly.
    assert!(m.offset.abs_diff(235) <= 6);
    let mut shifted = vec![[0.; 2]; 235];
    shifted.extend_from_slice(&x);
    assert_eq!(align(&x, &shifted, FORMAT.rate as usize).0, 235);
    assert!(
        m.error_after < m.error_before * 0.45,
        "{} {} {:?}",
        m.error_before,
        m.error_after,
        m.gains
    );
    assert!(m.gains.iter().all(|v| v.abs() <= 6));
    assert!((m.trim + 3).abs() <= 1);
    let mut applied = m.candidate;
    assert_eq!(applied.lanes[2].last().unwrap().kind, Kind::Peq);
    applied.recall_scene(0)?;
    assert_eq!(render(&applied, FORMAT, Locks::default(), &x)?, x);
    Ok(())
}

#[test]
fn no_op_silence_unrelated_recordings_and_headroom() -> Result<()> {
    let board = Preset::empty("Clean");
    let x = notes();
    let run = |y: &[Frame]| fit(&board, FORMAT, Locks::default(), &x, y);
    assert_eq!(run(&x)?.candidate, board);
    assert!(run(&vec![[0.; 2]; x.len()]).is_err());
    let y: Vec<_> = (0..x.len())
        .map(|i| [(i as f32 * 1.45).sin() * 0.1; 2])
        .collect();
    assert!(run(&y).is_err());
    let y: Vec<_> = x.iter().map(|f| f.map(|v| v * 5.)).collect();
    let m = run(&y)?;
    assert_eq!(m.trim, 6);
    assert_eq!(m.gains, [0; 4]);
    let hot: Vec<_> = x.iter().map(|f| f.map(|v| v * 3.)).collect();
    let m = fit(&board, FORMAT, Locks::default(), &hot, &y)?;
    let out = render(&m.candidate, FORMAT, Locks::default(), &hot)?;
    assert!(out
        .as_flattened()
        .iter()
        .all(|v| v.abs() <= crate::dsp::db(-1.)));
    Ok(())
}

#[test]
fn file_validation_and_global_input_lock() -> Result<()> {
    use crate::dsp::locks::Lock;
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("notes.wav");
    let write = |rate, n| -> Result<()> {
        let mut wav = hound::WavWriter::create(&path, wav::float_spec(rate, 1))?;
        for x in notes().iter().take(n) {
            wav.write_sample(x[0])?;
        }
        wav.finalize()?;
        Ok(())
    };
    let board = Preset::empty("Dry");
    let mut locks = Locks::default();
    locks.set(Lock::Input, Some([-4, 0, 0]))?;
    let run = || analyze(&board, FORMAT, locks, &path, &path);
    write(44100, 96000)?;
    assert!(run().is_err());
    write(48000, 100)?;
    assert!(run().is_err());
    write(48000, 96000)?;
    let m = run()?;
    assert_eq!(m.trim, 4);
    assert_eq!(m.gains, [0; 4]);
    Ok(())
}
