use base64::{engine::general_purpose::STANDARD, Engine};
use rifflumen::{
    library,
    preset::{factory, Kind, Pedal, Preset},
    wav, Format, Rack,
};
use rifflumen_ampero::{convert, decode, Asset, Options, Reason, Routing, Status};
use std::{fs, path::Path, process::Command};
use tempfile::tempdir;

// Authored from the documented layout with empty ancillary records. No
// firmware bytes, editor presets, IRs or model data are in this fixture.
const FIXTURE: &[u8] = include_bytes!("fixtures/A00-1.prst");
const FORMAT: Format = Format {
    rate: 48000,
    size: 128,
};

// Mutate one of the fixture's little-endian sections, then encode a single
// LZO literal run so every variation also exercises the full reader.
fn modified(edit: impl FnOnce(&mut Vec<u8>)) -> Vec<u8> {
    let json = STANDARD.decode(FIXTURE.trim_ascii()).unwrap();
    let compressed: Vec<u8> = serde_json::from_slice(&json).unwrap();
    let mut raw = lzo::decompress(&compressed, 16384).unwrap();
    edit(&mut raw);
    let n = raw.len() - 19;
    let mut stream = vec![0; 1 + n / 255];
    stream.push((n % 255 + 1) as u8);
    stream.extend(raw);
    stream.extend([17, 0, 0]);
    STANDARD
        .encode(serde_json::to_vec(&stream).unwrap())
        .into_bytes()
}

fn section(mut raw: &mut [u8], id: u8) -> &mut [u8] {
    loop {
        let len = u32::from_le_bytes(raw[4..8].try_into().unwrap()) as usize;
        if raw[0] == id {
            return &mut raw[8..8 + len];
        }
        raw = &mut raw[8 + len..];
    }
}

fn write_wave(path: &Path) {
    let spec = hound::WavSpec {
        channels: 1,
        sample_rate: 48000,
        bits_per_sample: 32,
        sample_format: hound::SampleFormat::Float,
    };
    let mut writer = hound::WavWriter::create(path, spec).unwrap();
    for i in 0..1024 {
        writer.write_sample((i as f32 * 0.05).sin() * 0.2).unwrap();
    }
    writer.finalize().unwrap();
}

// Individual editor exports keep their own controls and level mapping.
fn exported_strike() -> Preset {
    let mut preset = factory(4);
    preset.input_db = 0;
    preset.level_db = 3; // Legacy compensation for an individual export.
    preset.lanes[0][3] = Pedal::new(Kind::Brit2204);
    preset.lanes[2] = vec![Pedal::new(Kind::DualDelay), Pedal::new(Kind::Concert)];
    preset
}

#[test]
fn strike_converts_reloads_and_renders() {
    let tmp = tempdir().unwrap();
    let input = tmp.path().join("A00-1.prst");
    fs::write(&input, FIXTURE).unwrap();
    let out = tmp.path().join("out");
    let reports = convert(&input, &out, &Options::default()).unwrap();
    let report = &reports[0];
    assert_eq!(report.status, Status::Success);
    assert_eq!(report.patch.as_ref().unwrap().routing, Routing::Serial);
    assert!(report
        .warnings
        .iter()
        .any(|w| w.reason == Reason::Approximation && w.slot == "A4"));
    let preset = library::load(&out.join("A00-1.json")).unwrap();
    preset.validate().unwrap();
    assert_eq!(preset.name, "Fixture 01");
    let mut expected = exported_strike();
    expected.name = preset.name.clone();
    assert_eq!(preset, expected);
    assert!(!preset.lanes[0][1].enabled);
    assert!(preset.lanes[1].is_empty());
    assert_eq!(preset.lanes[2][0].kind, Kind::DualDelay);
    assert_eq!(preset.lanes[2][1].kind, Kind::Concert);
    let dry = tmp.path().join("dry.wav");
    write_wave(&dry);
    let rack = Rack::prepare(&preset, FORMAT).unwrap();
    let peak = wav::render(rack, &dry, &tmp.path().join("wet.wav"), 1., true).unwrap();
    assert!(peak.is_finite() && peak > 0.);
    assert_eq!(fs::read(input).unwrap(), FIXTURE);
}

#[test]
fn reads_nondefault_controls_and_display_order() {
    let data = modified(|raw| {
        section(raw, 4).swap(0, 1);
        let s = section(raw, 5);
        s[0..4].copy_from_slice(&46.6f32.to_le_bytes());
        s[6070..6072].copy_from_slice(&97u16.to_le_bytes());
        s[612..616].copy_from_slice(&7f32.to_le_bytes());
        s[624..628].copy_from_slice(&21f32.to_le_bytes());
        s[700..704].copy_from_slice(&28f32.to_le_bytes());
    });
    let patch = decode(&data).unwrap();
    let p = patch.to_preset(&Options::default(), &mut vec![]).unwrap();
    assert_eq!(p.lanes[0][0].kind, Kind::MagicWah);
    assert!(!p.lanes[0][0].enabled);
    assert_eq!(p.lanes[0][1].values[0], 47);
    assert_eq!(
        p.lanes[2][0].values,
        [97, 30, 13, 40, 7, 21, 400, 10000, 50]
    );
    assert_eq!(p.lanes[2][1].values, [60, 45, 28, 75, 50, 50]);
}

#[test]
fn parallel_and_split_mix_use_b_as_a_branch() {
    for (nodes, counts) in [([0, 0, 0], [6, 2, 0]), ([6, 0, 3], [4, 3, 2])] {
        let data = modified(|raw| {
            let route = section(raw, 6);
            [route[2], route[4], route[6]] = nodes;
            route[456..458].copy_from_slice(&[1, 4]);
        });
        let patch = decode(&data).unwrap();
        let p = patch.to_preset(&Options::default(), &mut vec![]).unwrap();
        assert_eq!(p.lanes.each_ref().map(Vec::len), counts);
        assert_eq!(p.lanes[1].last().unwrap().kind, Kind::Concert);
        if !p.lanes[2].is_empty() {
            assert_eq!(p.lanes[0][0], p.lanes[1][0]);
            assert_eq!(p.lanes[2][0].kind, Kind::V30);
        }
        p.validate().unwrap();
    }
}

#[test]
fn extra_scenes_are_reported_and_selectable() {
    let data = modified(|raw| {
        let s = section(raw, 5);
        s[6081] = 1;
        s[6407..6411].copy_from_slice(b"Lead");
        s.copy_within(..1200, 1200);
        s.copy_within(6000..6012, 6012);
        s[6013] = 1;
        s[6062..6064].copy_from_slice(&50u16.to_le_bytes());
        s[6072..6074].copy_from_slice(&135u16.to_le_bytes());
        s[1500..1504].copy_from_slice(&75f32.to_le_bytes());
    });
    let patch = decode(&data).unwrap();
    assert_eq!(patch.scenes[1].name, "Lead");
    let mut warnings = vec![];
    let p = patch
        .to_preset(
            &Options {
                scene: 2,
                ..Options::default()
            },
            &mut warnings,
        )
        .unwrap();
    assert!(warnings
        .iter()
        .any(|w| w.reason == Reason::UnsupportedScene));
    assert!(p.lanes[0][1].enabled);
    assert_eq!(p.lanes[0][3].values[0], 75);
    assert_eq!(p.lanes[2][0].values[0], 135);
    assert!(patch
        .to_preset(
            &Options {
                scene: 3,
                ..Options::default()
            },
            &mut vec![]
        )
        .is_err());
}

#[test]
fn older_export_without_scene_names_uses_the_same_controls() {
    let bytes = modified(|raw| {
        section(raw, 1)[0] = 1;
        // Drop the last tag, the scene names and the extended file header.
        raw.truncate(raw.len() - 89);
        let end = raw.len() - (8 + 540 + 8 + 170 + 8 + 91);
        raw.drain(end - 40..end);
        raw[end - 6439 - 4..end - 6439].copy_from_slice(&6399u32.to_le_bytes());
        raw.drain(14..18);
        raw[4..8].copy_from_slice(&6u32.to_le_bytes());
    });
    let patch = decode(&bytes).unwrap();
    assert_eq!(patch.revision, 1);
    assert!(patch.scenes[0].name.is_empty());
    let p = patch.to_preset(&Options::default(), &mut vec![]).unwrap();
    assert_eq!(p.lanes, exported_strike().lanes);
}

#[test]
fn invalid_records_never_become_dry_presets() {
    for bytes in [
        vec![],
        vec![0; 131073],
        b"bad base64".to_vec(),
        STANDARD.encode(b"[13,0]").into_bytes(),
        modified(|raw| raw.truncate(raw.len() - 2)),
        modified(|raw| raw.truncate(raw.len() - 89)),
        modified(|raw| raw[4..8].fill(255)),
        modified(|raw| section(raw, 1)[0] = 7),
        modified(|raw| section(raw, 4)[2] = 0),
        modified(|raw| section(raw, 5)[6000] = 2),
        modified(|raw| section(raw, 5)[..4].copy_from_slice(&f32::NAN.to_le_bytes())),
        modified(|raw| section(raw, 6)[2] = 17),
    ] {
        assert!(decode(&bytes).is_err());
    }
    let all_unknown = modified(|raw| section(raw, 4)[24..].fill(42));
    let mut warnings = vec![];
    assert!(decode(&all_unknown)
        .unwrap()
        .to_preset(&Options::default(), &mut warnings)
        .is_err());
    assert_eq!(
        warnings
            .iter()
            .filter(|w| w.reason == Reason::UnsupportedBlock)
            .count(),
        12
    );
}

#[test]
fn missing_assets_warn_and_replacements_survive_moving_the_pack() {
    let tmp = tempdir().unwrap();
    let input = tmp.path().join("user.prst");
    let bytes = modified(|raw| {
        let ids = section(raw, 4);
        ids[36..40].copy_from_slice(&0x0f000000u32.to_le_bytes());
        ids[40..44].copy_from_slice(&0x0a100005u32.to_le_bytes());
    });
    fs::write(&input, bytes).unwrap();
    let out = tmp.path().join("out");
    let report = convert(&input, &out, &Options::default())
        .unwrap()
        .remove(0);
    assert_eq!(report.status, Status::Partial);
    for slot in ["A4", "A5"] {
        assert!(report
            .warnings
            .iter()
            .any(|w| w.reason == Reason::MissingAsset && w.slot == slot));
    }
    let ir = tmp.path().join("cab.wav");
    let nam = tmp.path().join("head.nam");
    write_wave(&ir);
    let options = Options {
        scene: 1,
        assets: vec![
            Asset {
                slot: "A5".into(),
                kind: Kind::Ir,
                path: ir.clone(),
            },
            Asset {
                slot: "A4".into(),
                kind: Kind::Nam,
                path: nam.clone(),
            },
        ],
    };
    let report = convert(&input, &tmp.path().join("missing"), &options)
        .unwrap()
        .remove(0);
    assert_eq!(report.status, Status::Partial);
    assert!(!library::load(report.output.as_ref().unwrap())
        .unwrap()
        .pedals()
        .any(|p| p.kind == Kind::Nam));
    fs::write(&nam, r#"{"version":"0.5.4","architecture":"Linear","config":{"receptive_field":1,"bias":false},"weights":[1.0],"sample_rate":48000}"#).unwrap();
    let pack = tmp.path().join("pack");
    let report = convert(&input, &pack, &options).unwrap().remove(0);
    assert_eq!(report.status, Status::Success);
    fs::remove_file(ir).unwrap();
    fs::remove_file(nam).unwrap();
    let moved = tmp.path().join("moved");
    fs::rename(pack.join("user"), &moved).unwrap();
    let preset = library::load(&moved.join("preset.json")).unwrap();
    assert!(preset.pedals().any(|p| p.kind == Kind::Ir));
    assert!(preset.pedals().any(|p| p.kind == Kind::Nam));
    Rack::prepare(&preset, FORMAT).unwrap();
}

#[test]
fn mixed_batch_cli_continues_and_protects_existing_files() {
    let tmp = tempdir().unwrap();
    let root = tmp.path();
    fs::write(root.join("01.prst"), b"broken").unwrap();
    fs::write(root.join("02.PRST"), FIXTURE).unwrap();
    let bad_block = modified(|raw| {
        section(raw, 4)[32..36].copy_from_slice(&0xdeadbeefu32.to_le_bytes());
        section(raw, 5)[0..4].copy_from_slice(&123f32.to_le_bytes());
    });
    fs::write(root.join("03.prst"), bad_block).unwrap();
    assert!(convert(root, root, &Options::default()).is_err());
    let out = root.join("out");
    let output = Command::new(env!("CARGO_BIN_EXE_rifflumen-ampero"))
        .arg("convert")
        .arg(root)
        .arg("--out")
        .arg(&out)
        .output()
        .unwrap();
    assert!(!output.status.success());
    assert!(String::from_utf8(output.stdout)
        .unwrap()
        .contains("1 succeeded, 1 partial, 1 failed"));
    assert!(!out.join("01.json").exists());
    let preset = library::load(&out.join("03.json")).unwrap();
    assert_eq!(preset.lanes[0].len(), 5);
    assert_eq!(preset.lanes[0][0].values[0], 100);
    let report: serde_json::Value =
        serde_json::from_slice(&fs::read(out.join("reports/03.json")).unwrap()).unwrap();
    assert!(report["source"].as_str().unwrap().ends_with("03.prst"));
    for (slot, reason) in [("A3", "unsupported_block"), ("A1", "out_of_range")] {
        assert!(report["warnings"]
            .as_array()
            .unwrap()
            .iter()
            .any(|w| w["slot"] == slot && w["reason"] == reason));
    }
    fs::remove_file(out.join("reports/02.json")).unwrap();
    fs::write(out.join("02.json"), b"existing preset").unwrap();
    let rerun = convert(root, &out, &Options::default()).unwrap();
    assert!(rerun.iter().all(|r| r.status == Status::Failure));
    assert_eq!(fs::read(out.join("02.json")).unwrap(), b"existing preset");
}
