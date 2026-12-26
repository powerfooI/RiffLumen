use super::*;
use crate::excite::stimulus;
use rifflumen::preset;
use rifflumen_lab::archive::Origin;

const RATE: u32 = 48000;

fn cab_plan() -> serde_json::Value {
    json!({
        "original":"strike", "chain_check":"chain", "offset_frames":0,
        "cab":{"slot":5,"fit":"fit","check":"check","delay_frames":0}
    })
}

#[test]
fn reamp_compensation_applies_after_gate_and_excludes_serial_check() -> Result<()> {
    let preset = preset::factory(4);
    let mut plan = cab_plan();
    plan["serial_check"] = "serial".into();
    plan["reamp"] = json!({"input_db":12,"level_db":-18});
    let parse = |value: &serde_json::Value| -> Result<Plan> {
        let source: Plan = serde_json::from_value(value.clone())?;
        source.stages(&preset)?;
        Ok(source)
    };
    assert!(parse(&plan).is_err());
    plan["drive"] = json!({"slot":3,"fit":"drive/fit","check":"drive/check"});
    plan["amp"] = json!({"slot":4,"fit":"amp/fit","check":"amp/check"});
    let mut assembly = Assembly::new(&preset, parse(&plan)?.reamp)?;
    for (stage, slot, kind) in [
        (Stage::Drive, 3, Kind::Nam),
        (Stage::Amp, 4, Kind::Nam),
        (Stage::Cab, 5, Kind::Ir),
    ] {
        let path = if kind == Kind::Ir {
            "cab.wav"
        } else {
            "model.nam"
        };
        assembly.install(stage, slot, Pedal::asset(kind, path.into()));
    }
    let candidate = &assembly.candidate;
    candidate.validate()?;
    assert_eq!(candidate.input_db, 18);
    assert_eq!(candidate.level_db, -18);
    assert_eq!(candidate.lanes[0][..2], preset.lanes[0][..2]);
    assert_eq!(candidate.lanes[0][2].values[0], -6);
    assert_eq!(candidate.lanes[0][3].values[0], 0);
    assert_eq!(candidate.lanes[2], preset.lanes[2]);
    assert_eq!(assembly.stack.input_db, 0);
    assert_eq!(assembly.stack.level_db, 0);
    assert_eq!(assembly.stack.lanes[0].len(), 3);
    assert!(assembly.stack.pedals().all(|p| p.values[0] == 0));
    assembly.playable_strike(&preset, [3, 4, 5])?;
    for (i, role) in [Kind::GreenDrive, Kind::Brit2204, Kind::V30]
        .into_iter()
        .enumerate()
    {
        let live = &assembly.candidate.lanes[0][2 + i];
        let isolated = &assembly.stack.lanes[0][i];
        assert_eq!(live.kind, role);
        assert_eq!(live.values, Pedal::new(role).values);
        assert_eq!(live.capture.unwrap().input_db, if i == 0 { -6 } else { 0 });
        assert_eq!(isolated.capture.unwrap().input_db, 0);
    }
    assert_eq!(assembly.candidate.lanes[2], preset.lanes[2]);
    let mut missing = plan.clone();
    missing["serial_check"] = serde_json::Value::Null;
    assert!(parse(&missing).is_err());
    for (input, level) in [(12, -49), (12, 25), (-19, -18), (25, -18), (i16::MIN, 0)] {
        plan["reamp"] = json!({"input_db":input,"level_db":level});
        assert!(parse(&plan).is_err());
    }
    Ok(())
}

#[test]
fn invalid_slots_parallel_routes_and_bindings_are_not_replaced() -> Result<()> {
    let mut source: Plan = serde_json::from_value(cab_plan())?;
    let mut base = preset::factory(4);
    for slot in [0, 1, 4, 7] {
        source.cab.as_mut().unwrap().slot = slot;
        assert!(source.stages(&base).is_err());
    }
    source.cab.as_mut().unwrap().slot = 5;
    assert_eq!(source.stages(&base)?.len(), 1);
    base.lanes[1].push(Pedal::new(Kind::Gain));
    assert!(source.stages(&base).is_err());
    base.lanes[1].clear();
    base.store_scene(1)?;
    assert!(source.stages(&base).is_err());
    base.clear_scene(1)?;
    base.lanes[0][4].bind(0, 15);
    assert!(source.stages(&base).is_err());
    Ok(())
}

#[test]
fn copied_probes_and_stereo_returns_are_rejected_before_training() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dry = stimulus(55, 2, 0);
    let wet = stimulus(57, 2, 0);
    let dir = tmp.path().join("mono");
    archive::save(&dir, Origin::Synthetic, RATE, &dry, &wet)?;
    let original = archive::load(&dir)?;
    let mut other = archive::load(&dir)?;
    other.meta.sha256.clear();
    other.target = stimulus(88, 2, 2);
    other.dry.iter_mut().flatten().for_each(|v| *v *= -0.37);
    assert!(isolated(&other, &original).is_err());
    other.dry = stimulus(182, 2, 1);
    isolated(&other, &original)?;
    other.target[48000][1] += 0.01;
    assert!(isolated(&other, &original).is_err());
    Ok(())
}

fn render(preset: &Preset, dry: &[Frame]) -> Result<Vec<Frame>> {
    let mut rack = Rack::prepare(
        preset,
        Format {
            rate: RATE,
            size: 128,
        },
    )?;
    let mut wet = dry.to_vec();
    for block in wet.as_chunks_mut::<128>().0 {
        rack.process(block);
    }
    Ok(wet)
}

#[test]
fn cabinet_roundtrip_preserves_stereo_post_and_blocks_a_worse_complete_chain() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let root = tmp.path();
    let mut cab = Preset::empty("Cabinet");
    cab.lanes[0].push(Pedal::new(Kind::V30));
    for (id, seed) in [("fit", 811), ("check", 929)] {
        let dry = stimulus(seed, 2, 0);
        archive::save(
            &root.join(id),
            Origin::Synthetic,
            RATE,
            &dry,
            &render(&cab, &dry)?,
        )?;
    }
    let base = preset::factory(4);
    let dry = stimulus(3291, 2, 2);
    let wet = render(&base, &dry)?;
    assert!(wet.iter().any(|s| (s[0] - s[1]).abs() > 0.0001));
    archive::save(&root.join("chain"), Origin::Synthetic, RATE, &dry, &wet)?;
    let plan = root.join("plan.json");
    let mut with_picks = cab_plan();
    with_picks["picking_check"] = "picks".into();
    let picks = demo::picking_probe();
    archive::save(
        &root.join("picks"),
        Origin::Synthetic,
        RATE,
        &picks,
        &render(&base, &picks)?,
    )?;
    fs::write(&plan, with_picks.to_string())?;
    let attempt = |out: &str| {
        run(&[
            plan.display().to_string(),
            root.join(out).display().to_string(),
        ])
    };
    attempt("first")?;
    assert!(!root.join("first/review/take-0-0.wav").exists());
    let review: serde_json::Value =
        serde_json::from_reader(fs::File::open(root.join("first/picking/report.json"))?)?;
    let pick = &review["rows"]["Pick dynamics"]["fixed"];
    assert_eq!(pick["offset_frames"], 0);
    assert_eq!(pick["picks_per_group"], 4);
    assert!(pick["candidate"]["attack_db"].as_f64().unwrap().abs() < 0.05);
    assert!(attempt("first").is_err());
    fs::rename(root.join("first"), root.join("moved"))?;
    let hybrid = library::load(&root.join("moved/preset.json"))?;
    assert_eq!(hybrid.input_db, base.input_db);
    assert_eq!(hybrid.level_db, base.level_db);
    assert_eq!(hybrid.lanes[2], base.lanes[2]);
    assert_eq!(hybrid.lanes[0][..4], base.lanes[0][..4]);
    assert_eq!(hybrid.lanes[0][4].kind, Kind::Ir);
    let predicted = render(&hybrid, &dry)?;
    let error: f32 = wet
        .iter()
        .flatten()
        .zip(predicted.iter().flatten())
        .map(|(a, b)| (a - b).powi(2))
        .sum();
    let power: f32 = wet.iter().flatten().map(|v| v * v).sum();
    assert!(error / power < 0.0001);

    // A valid isolated IR is insufficient if the independent full rig is off.
    let quiet: Vec<_> = wet.iter().map(|s| s.map(|v| v * 0.25)).collect();
    archive::save(&root.join("quiet"), Origin::Synthetic, RATE, &dry, &quiet)?;
    let mut bad = cab_plan();
    bad["chain_check"] = "quiet".into();
    fs::write(&plan, bad.to_string())?;
    assert!(attempt("rejected")
        .unwrap_err()
        .to_string()
        .contains("Loudness"));
    assert!(!root.join("rejected/preset.json").exists());
    assert!(root.join("rejected/review/report.json").is_file());
    Ok(())
}

#[test]
fn reuse_rejects_failed_mismatched_or_retimed_models() -> Result<()> {
    let root = tempfile::tempdir()?;
    let source = root.path();
    let output = source.join("output");
    archive::create_dir(&output)?;
    let expected =
        json!({"stage":"drive","rate":48000,"fit_sha256":"fit","delay_frames":4,"accepted":true});
    for (key, value) in [
        ("stage", json!("amp")),
        ("rate", json!(44100)),
        ("fit_sha256", json!("other")),
        ("serial_training", json!({"serial_fit_sha256":"different"})),
        ("delay_frames", json!(5)),
        ("accepted", json!(false)),
    ] {
        let mut result = expected.clone();
        result[key] = value;
        fs::write(source.join("result.json"), result.to_string())?;
        assert!(reuse(source, &output, &expected)
            .unwrap_err()
            .to_string()
            .contains("Previous model"));
    }
    assert!(fs::read_dir(output)?.next().is_none());
    Ok(())
}

#[test]
fn serial_reference_is_independent_and_bound_to_plan() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let dir = tmp.path().join("demo");
    let root = dir.as_path();
    demo(root)?;
    let mut plan: serde_json::Value = serde_json::from_slice(&fs::read(root.join("plan.json"))?)?;
    let validate = |plan: &serde_json::Value| validate_plan(root, plan.to_string().as_bytes());
    plan["serial_check"] = "drive/check".into();
    assert!(validate(&plan).is_err());
    plan["serial_check"] = "serial".into();
    let save = |seed| {
        archive::save(
            &root.join("serial"),
            Origin::Synthetic,
            RATE,
            &stimulus(seed, 3, 0),
            &stimulus(782, 3, 1),
        )
    };

    let snapshot = validate(&plan)?;
    assert!(snapshot.contains_key("serial"));
    plan["captures"] = serde_json::to_value(snapshot)?;
    fs::rename(root.join("serial"), root.join("before"))?;
    save(755)?;
    assert!(validate(&plan).is_err());
    Ok(())
}
