use super::*;
use rifflumen::{
    library,
    preset::{factory, FACTORY},
};

fn builtin() -> Baseline {
    serde_json::from_str(include_str!("builtin.json")).unwrap()
}

#[test]
fn plucks_match_the_reviewed_factory_levels_spectra_and_envelopes() {
    // Keep the fast path for local debug builds. CI also runs all seven probes in release.
    let gold = builtin();
    gold.validate(STANDARD).unwrap();
    assert_eq!(gold.tones.len(), FACTORY.len());
    let source = Probe::Plucks.signal(STANDARD);
    for (i, &name) in FACTORY.iter().enumerate() {
        let (output, _) = bench::process(name, &factory(i), STANDARD, &source, 2666.67).unwrap();
        let measured = Tone::measure(&output, STANDARD.rate, Probe::Plucks);
        let target = &gold.tones[name][&Probe::Plucks];
        assert_eq!(measured.changes(target), Vec::<&str>::new(), "{name}");
    }
}

#[test]
fn regression_checks_catch_envelope_stereo_and_harmonic_changes_independently() {
    let base = builtin();
    let expected = &base.tones["STRIKE"][&Probe::Sine];
    let mut other = builtin();
    let value = other
        .tones
        .get_mut("STRIKE")
        .unwrap()
        .get_mut(&Probe::Sine)
        .unwrap();
    value.audio.envelope_db[3..6].fill(-100.);
    assert_eq!(value.changes(expected), ["envelope"]);
    value.audio.thd_percent = None;
    assert_eq!(value.changes(expected), ["envelope", "THD"]);
    value.audio.rms_dbfs += 1.;
    assert_eq!(value.changes(expected), ["RMS", "envelope", "THD"]);

    let mut signal = Probe::Sine.signal(STANDARD);
    let mono = Tone::measure(&signal, STANDARD.rate, Probe::Sine);
    assert!(mono.audio.thd_percent.unwrap() < 0.01);
    for sample in &mut signal {
        sample[1] *= -1.;
    }
    let inverted = Tone::measure(&signal, STANDARD.rate, Probe::Sine);
    assert_eq!(inverted.changes(&mono), ["side RMS"]);
}

#[test]
fn rejects_wrong_source_format_and_incomplete_baselines() {
    let mut gold = builtin();
    assert!(gold
        .validate(Format {
            rate: 44100,
            ..STANDARD
        })
        .is_err());
    assert!(gold
        .validate(Format {
            size: 256,
            ..STANDARD
        })
        .is_err());
    gold.version += 1;
    assert!(gold.validate(STANDARD).is_err());
    gold.version = VERSION;
    gold.tones.get_mut("CLEAN").unwrap().remove(&Probe::Bend);
    assert!(gold.validate(STANDARD).is_err());
}

#[test]
fn custom_bank_exports_lossless_audio_and_writes_a_report_before_failing() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let root = dir.path();
    let bank = root.join("bank");
    fs::create_dir(&bank)?;
    let bank_str = bank.to_str().unwrap();
    let file = bank.join("A&B.json");
    library::save(&factory(0), &file, false)?;
    let first = root.join("first");
    run(bank_str, &first, &["--audio".into()])?;
    let path = first.join("baseline.json");
    let bytes = fs::read(&path)?;
    assert!(!String::from_utf8_lossy(&bytes).contains("p99"));
    let (rate, frames) = crate::compare::read(&first.join("input-bend.wav"))?;
    assert_eq!(rate, STANDARD.rate);
    assert_eq!(frames, Probe::Bend.signal(STANDARD));
    let wet = crate::compare::read(&first.join("001-bend.wav"))?.1;
    assert_eq!(wet.len(), frames.len());
    assert_ne!(wet, frames);
    assert!(run(bank_str, &first, &[]).is_err());
    let options = ["--baseline".into(), path.to_str().unwrap().to_owned()];
    let same = root.join("same");
    run(bank_str, &same, &options)?;
    assert_eq!(fs::read(same.join("baseline.json"))?, bytes);

    library::save(&factory(1), &file, true)?;
    let changed = root.join("changed");
    assert!(run(bank_str, &changed, &options).is_err());
    let page = fs::read_to_string(changed.join("index.html"))?;
    assert!(page.contains("A&amp;B") && page.contains("spectrum"));
    assert!(changed.join("report.json").is_file());

    fs::rename(&file, bank.join("new.json"))?;
    let renamed = root.join("renamed");
    assert!(run(bank_str, &renamed, &options).is_err());
    let page = fs::read_to_string(renamed.join("index.html"))?;
    assert!(page.contains("Missing preset") && page.contains("added preset"));
    Ok(())
}
