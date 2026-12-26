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
    target.lanes[2].push(filter(CENTERS, [5, -4, 3, 0]));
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

#[test]
fn reference_validates_gain_on_different_notes_and_preserves_saved_scene() -> Result<()> {
    let mut board = crate::preset::factory(4);
    board.input_db = 1;
    board.store_scene(0)?;
    let mut goal = board.clone();
    goal.input_db = 8;
    goal.level_db -= 3;
    let mut dry: Vec<_> = notes().into_iter().map(|s| s.map(|v| v * 0.13)).collect();
    // Leave the final pick and mute the strings long enough to check the returns.
    let rest = dry.len() - FORMAT.rate as usize / 5;
    dry[rest..].fill([0.; 2]);
    let mut target = vec![[0.; 2]; 173];
    target.extend(
        render(&goal, FORMAT, Locks::default(), &dry)?
            .into_iter()
            .map(|f| f.map(|v| -v)),
    );
    let report = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let review = report.validation.as_ref().unwrap();
    assert!(report.offset.abs_diff(173) < 12);
    assert!(report.correlation < -0.3);
    assert!(review.held_out_correlation < -0.3);
    assert!(review.held_out_offset.unsigned_abs() < 12);
    assert!(!review.needs_pause);
    assert!(!review.rejected, "{review:?}");
    assert!(review.input_change_db.abs_diff(7) <= 1, "{review:?}");
    assert!(report.error_after < report.error_before * 0.5);
    assert!(review.envelope_after_db < review.envelope_before_db);
    assert!(review.loudness_after_lu.abs() < 0.7);
    let data = report.measurements(FORMAT.rate);
    assert_eq!(data["input_db"][0], board.input_db);
    assert_eq!(data["input_db"][1], report.candidate.input_db);
    assert_eq!(
        data["before_minus_reference_db"].as_array().unwrap().len(),
        10
    );
    assert!(!data.to_string().contains(&board.name));
    assert!(data.get("candidate").is_none());
    let mut applied = report.candidate;
    applied.recall_scene(0)?;
    assert_eq!(
        render(&applied, FORMAT, Locks::default(), &dry)?,
        render(&board, FORMAT, Locks::default(), &dry)?
    );
    Ok(())
}

#[test]
fn holdout_rejects_training_only_eq_and_respects_the_input_lock() -> Result<()> {
    let board = Preset::empty("Dry");
    let dry = notes();
    let mut goal = board.clone();
    goal.lanes[2].push(filter(CENTERS, [5, -4, 4, 0]));
    let mut target = render(&goal, FORMAT, Locks::default(), &dry)?;
    let cut = dry.len() * 3 / 5;
    target[cut..].copy_from_slice(&dry[cut..]);
    let mut locks = Locks::default();
    locks.set(crate::dsp::locks::Lock::Input, Some([0; 3]))?;
    let report = match_reference(&board, FORMAT, locks, &dry, &target)?;
    assert!(report.validation.as_ref().unwrap().input_locked);
    assert!(report.validation.as_ref().unwrap().rejected);
    assert_eq!(report.gains, [0; 4]);
    assert_eq!(report.candidate, board);
    assert_eq!(report.after, report.before);
    Ok(())
}

#[test]
fn reference_needs_complete_clean_performances() -> Result<()> {
    let board = Preset::empty("DI");
    let mut dry = notes();
    let run = |a: &[Frame], b: &[Frame]| match_reference(&board, FORMAT, Locks::default(), a, b);
    assert!(run(&dry[..100], &dry).is_err());
    assert_eq!(run(&dry, &dry)?.candidate, board);
    let target = dry.clone();
    dry[500][1] = 1.;
    assert!(run(&dry, &target).is_err());
    dry[500] = target[500];
    dry[48000..].fill([0.; 2]);
    assert!(run(&dry, &target).is_err());
    Ok(())
}

#[test]
fn reference_separates_presence_and_air_and_matches_quieter_hardware() -> Result<()> {
    let board = Preset::empty("Dry");
    let dry = notes();
    let mut goal = board.clone();
    goal.lanes[2].push(filter([125, 1000, 4000, 8000], [2, -2, -6, 4]));
    goal.level_db = -12;
    let target = render(&goal, FORMAT, Locks::default(), &dry)?;
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    assert!(m.centers.contains(&4000));
    assert!(m.error_after < m.error_before * 0.5);
    assert!(m.validation.as_ref().unwrap().loudness_after_lu.abs() < 0.7);
    assert!((m.trim + 12).abs() <= 1);
    Ok(())
}

pub(super) fn isolated_strike_notes() -> Vec<Frame> {
    let unit = FORMAT.rate as usize / 1000;
    let mut dry = vec![[0.; 2]; 3000 * unit];
    for (note, slot) in notes()
        .chunks_exact(250 * unit)
        .zip(dry.chunks_exact_mut(600 * unit))
    {
        for (src, dest) in note.iter().zip(slot).take(200 * unit) {
            *dest = src.map(|s| s * 0.13);
        }
    }
    dry
}

#[test]
fn a_louder_return_alone_does_not_revoice_strike() -> Result<()> {
    let board = crate::preset::factory(4);
    let dry = isolated_strike_notes();
    let mut target = render(&board, FORMAT, Locks::default(), &dry)?;
    // Identical notes. Only the returns in the gaps are 12 dB louder.
    let ms = FORMAT.rate as usize / 1000;
    for note in target.chunks_exact_mut(600 * ms) {
        for sample in note[240 * ms..560 * ms].as_flattened_mut() {
            *sample *= 4.;
        }
    }
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let trial = &m.validation.as_ref().unwrap().trial;
    assert_eq!(trial.input_db, board.input_db, "{trial:?}");
    assert_eq!(trial.eq_db, [0; 4], "{trial:?}");
    assert_eq!(trial.output_db, board.level_db);
    assert_eq!(m.candidate, board);
    Ok(())
}

#[test]
fn hardware_fit_preserves_retuned_strike_on_a_renamed_bank_copy() -> Result<()> {
    let mut board = crate::preset::factory(4);
    board.name = "A00-1 copy".into();
    let mut hotter = board.clone();
    hotter.input_db += 6;
    hotter.level_db -= 5;
    let dry = isolated_strike_notes();
    let target = render(&hotter, FORMAT, Locks::default(), &dry)?;
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let trial = &m.validation.as_ref().unwrap().trial;
    assert!(
        trial.input_db <= crate::preset::STRIKE_INPUT_DB,
        "{trial:?}"
    );
    assert_eq!(m.candidate.lanes[0], board.lanes[0]);
    assert!(m.candidate.lanes[2].starts_with(&board.lanes[2]));
    Ok(())
}

#[test]
fn strike_rejects_the_old_dark_post_eq_even_if_it_improves_spectral_error() -> Result<()> {
    let board = crate::preset::factory(4);
    let mut darker = board.clone();
    darker.lanes[2].push(filter([125, 500, 2000, 4000], [2, 1, -4, -4]));
    let dry = isolated_strike_notes();
    let target = render(&darker, FORMAT, Locks::default(), &dry)?;
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let v = m.validation.as_ref().unwrap();
    assert!(v.trial.spectral_error_db < m.error_before);
    assert!(v.trial.strike.as_ref().unwrap().too_dark());
    assert!(v.rejected, "{v:?}");
    assert_eq!(m.candidate, board);
    Ok(())
}

#[test]
fn strike_guards_still_allow_matching_a_quieter_reference() -> Result<()> {
    let board = crate::preset::factory(4);
    let mut quieter = board.clone();
    quieter.level_db -= 4;
    let dry = isolated_strike_notes();
    let target = render(&quieter, FORMAT, Locks::default(), &dry)?;
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let v = m.validation.as_ref().unwrap();
    let check = v.trial.strike.as_ref().unwrap();
    assert!(!v.rejected);
    assert!(check.presence_change_db.abs() < 0.01);
    assert!(check.return_change_db.unwrap().abs() < 0.01);
    assert_eq!(m.candidate, quieter);
    Ok(())
}

#[test]
fn strike_guards_follow_the_audible_path_through_bypassed_pedals() -> Result<()> {
    let stock = crate::preset::factory(4);
    let mut board = stock.clone();
    let mut bypass = Pedal::new(Kind::Tilt).with(&[12]);
    bypass.enabled = false;
    board.lanes[2].push(bypass);
    let dry = isolated_strike_notes();
    let render = |p: &Preset| render(p, FORMAT, Locks::default(), &dry);
    assert_eq!(render(&stock)?, render(&board)?);
    let mut dark = stock.clone();
    dark.lanes[2].push(filter([125, 500, 2000, 4000], [2, 1, -4, -4]));
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &render(&dark)?)?;
    assert_eq!(m.candidate, board);
    let mut hot = stock;
    hot.input_db += 6;
    hot.level_db -= 5;
    let m = match_reference(&board, FORMAT, Locks::default(), &dry, &render(&hot)?)?;
    assert!(m.validation.unwrap().trial.input_db <= board.input_db);
    Ok(())
}

#[test]
fn holdout_requires_the_same_performance_at_the_original_offset() -> Result<()> {
    let board = crate::preset::factory(4);
    let dry = isolated_strike_notes();
    let split = dry.len() * 3 / 5;
    let mut goal = board.clone();
    goal.level_db -= 4;
    let run = |target: &[Frame]| match_reference(&board, FORMAT, Locks::default(), &dry, target);
    let mut target = render(&goal, FORMAT, Locks::default(), &dry)?;
    for (i, frame) in target[split..].iter_mut().enumerate() {
        *frame = [(i as f32 * std::f32::consts::TAU * 1700. / FORMAT.rate as f32).sin() * 0.003; 2];
    }
    let drift = |result: Result<Report>| {
        matches!(
            result
                .err()
                .as_deref()
                .and_then(|e| e.downcast_ref::<Diagnostic>()),
            Some(Diagnostic::MatchDrift)
        )
    };
    assert!(
        drift(run(&target)),
        "unrelated audio must not validate a level change"
    );
    goal.lanes[2].push(filter([125, 500, 2000, 4000], [-3, -2, 4, 4]));
    let mut target = render(&goal, FORMAT, Locks::default(), &dry)?;
    assert!(!run(&target)?.validation.unwrap().rejected);
    let slip = FORMAT.rate as usize * 180 / 1000;
    target.copy_within(split..dry.len() - slip, split + slip);
    target[split..split + slip].fill([0.; 2]);
    assert!(drift(run(&target)), "the last passage slipped by 180 ms");
    Ok(())
}

#[test]
fn continuous_strike_needs_a_pause_for_tone_changes_but_not_level() -> Result<()> {
    let mut board = crate::preset::factory(4);
    let mut dry = isolated_strike_notes();
    for i in 9600..dry.len() {
        dry[i] = dry[i % 9600];
    }
    let run = |p: &Preset, shape| {
        let mut goal = p.clone();
        goal.level_db -= 4;
        if shape {
            goal.lanes[2].push(filter([125, 500, 2000, 4000], [-3, -2, 4, 4]));
        }
        let target = render(&goal, FORMAT, Locks::default(), &dry)?;
        match_reference(p, FORMAT, Locks::default(), &dry, &target)
    };
    let m = run(&board, true)?;
    let v = m.validation.unwrap();
    assert!(v.trial.strike.unwrap().return_change_db.is_none());
    assert!(v.rejected && v.needs_pause);
    assert_eq!(m.candidate, board);
    let level = run(&board, false)?;
    assert_eq!(level.trim, -4);
    let v = level.validation.unwrap();
    assert!(!v.rejected && !v.needs_pause);
    for p in &mut board.lanes[2] {
        p.enabled = false;
    }
    let dry_rack = run(&board, true)?;
    assert!(!dry_rack.validation.unwrap().rejected);
    assert_ne!(dry_rack.candidate, board);
    Ok(())
}

#[test]
fn pick_loops_use_only_aligned_validation_attacks_and_share_full_take_gain() -> Result<()> {
    let board = Preset::empty("Dynamic check");
    let rate = FORMAT.rate as usize;
    let mut dry = vec![[0.; 2]; rate * 5];
    for i in 0..16 {
        let start = rate / 10 + i * rate * 3 / 10;
        let level = if i >= 10 && i % 2 == 0 { 0.02 } else { 0.1 };
        for (j, x) in dry[start..start + rate / 5].iter_mut().enumerate() {
            *x = [level * (j as f32 * (0.027 + i as f32 * 0.003)).sin(); 2];
        }
    }
    let mut target = vec![[0.; 2]; 137];
    target.extend(dry.iter().map(|x| x.map(|s| s * 0.5)));
    let (report, clips) = review_reference(&board, FORMAT, Locks::default(), &dry, &target)?;
    let picks = report
        .validation
        .as_ref()
        .unwrap()
        .picking
        .as_ref()
        .unwrap();
    assert_eq!(picks.picks_per_group, 2);
    assert!(picks.attack_delta_db.iter().all(|v| v.abs() < 0.01));
    assert_eq!(clips.region(0), Some(0..clips.frames()));
    assert!(clips.region(3).is_none());
    let [soft, hard] = [1, 2].map(|i| {
        let range = clips.region(i).unwrap();
        assert!(range.start >= rate * 3 && range.end <= clips.frames());
        range
            .map(|j| clips.sample(1, j)[0].abs())
            .fold(0., f32::max)
    });
    assert!((hard / soft - 5.).abs() < 0.02);
    assert!(report.measurements(FORMAT.rate)["validation"]["picking"]["input_span_db"].is_number());
    // Even a varied training section cannot produce evidence in a flat holdout.
    dry.reverse();
    let (report, clips) = review_reference(&board, FORMAT, Locks::default(), &dry, &dry)?;
    assert!(report.validation.unwrap().picking.is_none());
    assert!(clips.region(1).is_none());
    Ok(())
}
