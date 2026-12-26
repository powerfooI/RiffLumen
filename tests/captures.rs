//! Deterministic fixtures exercise the captured path without any hardware files.
use rifflumen::{
    preset::{Kind, Pedal, Preset},
    Format, Frame, Rack, Result,
};
use std::path::Path;

fn rig(dir: &Path, captured: bool) -> Result<Preset> {
    let mut board = Preset::empty("Measured stages");
    for (name, kind, trim) in [("drive", Kind::GreenDrive, -6), ("head", Kind::Brit2204, 0)] {
        let file = dir.join(format!("{name}.nam"));
        std::fs::write(&file, br#"{"version":"0.7.0","architecture":"Linear","sample_rate":48000,"config":{"receptive_field":2,"bias":false},"weights":[0.1,0.65]}"#)?;
        board.lanes[0].push(if captured {
            Pedal::captured(kind, file, trim)
        } else {
            Pedal::asset(Kind::Nam, file).with(&[trim])
        });
    }
    let file = dir.join("cab.wav");
    let mut ir = hound::WavWriter::create(
        &file,
        hound::WavSpec {
            channels: 1,
            sample_rate: 48000,
            bits_per_sample: 32,
            sample_format: hound::SampleFormat::Float,
        },
    )?;
    for i in 0..768 {
        ir.write_sample(match i {
            0 => 0.78f32,
            301 => -0.14,
            _ => 0.,
        })?;
    }
    ir.finalize()?;
    board.lanes[0].push(if captured {
        Pedal::captured(Kind::V30, file, 0)
    } else {
        Pedal::asset(Kind::Ir, file)
    });
    Ok(board)
}

fn output(rack: &mut Rack) -> Vec<Frame> {
    let mut data: Vec<_> = (0..4096)
        .map(|i| {
            let x = (i as f32 * 0.021).sin() * 0.08 + (i as f32 * 0.43).cos() * 0.05;
            [x, x * 0.7]
        })
        .collect();
    for block in data.chunks_mut(rack.format().size) {
        rack.process(block);
    }
    assert!(data.iter().flatten().all(|v| v.is_finite()));
    data
}

#[test]
fn measured_position_matches_raw_assets_including_trim_and_tail() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let raw = rig(tmp.path(), false)?;
    let measured = rig(tmp.path(), true)?;
    for size in [64, 128, 256, 512] {
        let format = Format { size, rate: 48000 };
        let mut model = Rack::prepare(&raw, format)?;
        let mut pedal = Rack::prepare(&measured, format)?;
        assert_eq!(pedal.tail(), model.tail());
        let expected = output(&mut model);
        assert!(expected.iter().any(|x| x[0].abs() > 0.001));
        assert_eq!(output(&mut pedal), expected);
        pedal.reset();
        assert_eq!(output(&mut pedal), expected);
    }
    Ok(())
}

#[test]
fn every_knob_changes_the_running_rack_and_can_return_to_the_measurement() -> Result<()> {
    let tmp = tempfile::tempdir()?;
    let mut board = rig(tmp.path(), true)?;
    let format = Format {
        size: 128,
        rate: 48000,
    };
    let neutral = output(&mut Rack::prepare(&board, format)?);
    for (slot, fx) in board.lanes[0].iter().enumerate() {
        for (index, p) in fx.kind.parameters().iter().enumerate() {
            let mut rack = Rack::prepare(&board, format)?;
            rack.set_value(
                0,
                slot,
                index,
                if p.default == p.max { p.min } else { p.max },
            );
            let changed = output(&mut rack);
            assert!(
                changed[512..]
                    .iter()
                    .zip(&neutral[512..])
                    .any(|(a, b)| (a[0] - b[0]).abs() > 1e-4),
                "{:?} {}",
                fx.kind,
                p.name
            );
            rack.set_value(0, slot, index, p.default);
            output(&mut rack);
            rack.reset();
            assert_eq!(output(&mut rack), neutral);
        }
    }
    for slot in [0, 1] {
        board.lanes[0][slot].pick_response = true;
        let mut rack = Rack::prepare(&board, format)?;
        let dynamic = output(&mut rack);
        assert_ne!(dynamic, neutral);
        rack.reset();
        assert_eq!(output(&mut rack), dynamic);
        board.lanes[0][slot].pick_response = false;
    }
    Ok(())
}

#[test]
fn captured_roles_cannot_turn_an_unrelated_pedal_into_a_file_loader() {
    let mut board = Preset::empty("Invalid");
    let mut missing = Pedal::captured(Kind::Brit2204, "a.nam".into(), 0);
    missing.file = None;
    for invalid in [
        missing,
        Pedal::captured(Kind::Gain, "a.nam".into(), 0),
        Pedal::captured(Kind::Nam, "a.nam".into(), 0),
        Pedal::captured(Kind::GreenDrive, "a.wav".into(), 0),
        Pedal::captured(Kind::Brit2204, "a.nam".into(), 19),
        Pedal::captured(Kind::V30, "a.nam".into(), 0),
        Pedal::captured(Kind::V30, "a.wav".into(), 1),
        Pedal::asset(Kind::Brit2204, "a.nam".into()),
    ] {
        board.lanes[0] = vec![invalid];
        assert!(board.validate().is_err());
    }
}

#[cfg(feature = "sharing")]
#[test]
fn pack_round_trip_preserves_roles_and_automatic_replacement() -> Result<()> {
    use rifflumen::{
        editor::AssetTarget,
        library::{self, sharing},
    };
    let tmp = tempfile::tempdir()?;
    let pack = tmp.path().join("pack");
    let board = rig(tmp.path(), true)?;
    sharing::pack(&board, &pack)?;
    let imported = library::load(&sharing::import(&pack, &tmp.path().join("library"))?)?;
    for (a, b) in imported.pedals().zip(board.pedals()) {
        assert_eq!(
            (a.kind, a.capture, &a.values),
            (b.kind, b.capture, &b.values)
        );
        assert!(a.display_file().is_none());
    }
    let effects = &imported.lanes[0];
    assert_eq!(
        AssetTarget::Auto.resolve(effects, Kind::Nam),
        AssetTarget::Replace(1)
    );
    assert_eq!(
        AssetTarget::Auto.resolve(effects, Kind::Ir),
        AssetTarget::Replace(2)
    );
    let format = Format {
        size: 128,
        rate: 48000,
    };
    assert_eq!(
        output(&mut Rack::prepare(&imported, format)?),
        output(&mut Rack::prepare(&board, format)?)
    );
    Ok(())
}
