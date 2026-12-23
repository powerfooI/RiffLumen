use rifflumen::{
    dsp::peq::Response,
    preset::{Kind, Pedal, Preset},
    Format, Rack, Result,
};

fn prepare(pedal: Pedal, rate: u32, size: usize) -> Rack {
    let mut board = Preset::empty("Equalizer");
    board.lanes[0].push(pedal);
    Rack::prepare(&board, Format { rate, size }).unwrap()
}

#[test]
fn flat_response_is_bit_exact_and_filter_endpoints_can_be_disabled() {
    let base = Pedal::new(Kind::Peq);
    let mut rack = prepare(base.clone(), 48000, 128);
    let source = std::array::from_fn::<_, 128, _>(|i| [i as f32 * 0.001, -0.35]);
    let mut block = source;
    rack.process(&mut block);
    assert_eq!(block, source);
    for (n, freq) in [(12, 100), (13, 8000)] {
        let mut pedal = base.clone();
        pedal.set(n, freq);
        let response = Response::from_pedal(&pedal, 48000).unwrap();
        assert!((response.gain_db(freq.into()) + 3.0103).abs() < 0.001);
        rack.set_value(0, 0, n, freq);
        rack.process(&mut block);
        assert_ne!(block, source);
        rack.set_value(0, 0, n, Kind::Peq.off_value(n).unwrap());
        rack.process(&mut block);
        block = source;
        rack.process(&mut block);
        assert_eq!(block, source);
    }
    let boosted = Pedal::new(Kind::Peq).with(&[1000, 12, 10]);
    assert!(
        (Response::from_pedal(&boosted, 48000)
            .unwrap()
            .gain_db(1000.)
            - 12.)
            .abs()
            < 0.001
    );
}

#[test]
fn rendered_stereo_sweep_agrees_with_the_plot_at_each_desktop_rate() {
    let pedal =
        Pedal::new(Kind::Peq).with(&[96, 5, 8, 420, -6, 20, 1450, 4, 6, 6200, -5, 35, 64, 9600]);
    for rate in [44100, 48000, 96000] {
        let response = Response::from_pedal(&pedal, rate).unwrap();
        let mut rack = prepare(pedal.clone(), rate, 128);
        for hz in [32, 64, 96, 420, 1000, 1450, 6200, 9600, 14000] {
            rack.reset();
            let mut energy = 0.;
            let samples = rate as usize;
            for start in (0..samples).step_by(128) {
                let mut block = std::array::from_fn::<_, 128, _>(|i| {
                    let t = (start + i) as f64 / rate as f64;
                    [(std::f64::consts::TAU * t * hz as f64).sin() as f32, 0.]
                });
                rack.process(&mut block);
                for (i, [l, r]) in block.into_iter().enumerate() {
                    assert_eq!(r, 0.);
                    if (samples / 2..samples).contains(&(start + i)) {
                        energy += f64::from(l).powi(2);
                    }
                }
            }
            let measured = 10. * (energy * 4. / samples as f64).log10();
            let target = f64::from(response.gain_db(hz as f32));
            assert!(
                (measured - target).abs() < 0.02,
                "{rate}/{hz} measured {measured} expected {target}"
            );
        }
    }
}

#[test]
fn automation_remains_finite_and_reset_discards_all_filter_memory() {
    for rate in [32000, 44100, 96000, 192000] {
        let mut rack = prepare(Pedal::new(Kind::Peq), rate, 64);
        for step in 0..128 {
            for (i, spec) in Kind::Peq.parameters().iter().enumerate() {
                rack.set_value(0, 0, i, if step % 2 == 0 { spec.max } else { spec.min });
            }
            let mut frames = [[0.12, -0.1]; 64];
            rack.process(&mut frames);
            assert!(frames
                .as_flattened()
                .iter()
                .all(|x| x.is_finite() && x.abs() < 100.));
        }
        rack.reset();
        let mut silence = [[0.; 2]; 64];
        rack.process(&mut silence);
        assert_eq!(silence, [[0.; 2]; 64]);
    }
}

#[test]
fn legacy_midi_arrays_and_new_cut_bindings_round_trip_with_scenes() -> Result<()> {
    let mut legacy = Pedal::new(Kind::DualDelay);
    legacy.bind(8, 31);
    legacy.expression[8] = Some([10, 50]);
    let mut json = serde_json::to_value(&legacy)?;
    assert_eq!(json["extra_midi"].as_array().unwrap().len(), 6);
    assert_eq!(json["expression"].as_array().unwrap().len(), 9);
    assert_eq!(serde_json::from_value::<Pedal>(json.clone())?, legacy);
    json["extra_midi"]
        .as_array_mut()
        .unwrap()
        .push(serde_json::Value::Null);
    assert!(serde_json::from_value::<Pedal>(json).is_err());
    let mut board = Preset::empty("Test");
    let mut eq = Pedal::new(Kind::Peq);
    eq.bind(13, 50);
    eq.expression[13] = Some([2500, 18000]);
    eq.set(13, 7200);
    board.lanes[0].push(eq);
    board.store_scene(0)?;
    board.validate()?;
    let mut saved: Preset = serde_json::from_slice(&serde_json::to_vec(&board)?)?;
    saved.lanes[0][0].set(13, 10000);
    saved.recall_scene(0)?;
    assert_eq!(board, saved);
    Ok(())
}

#[test]
fn shelves_notch_slopes_and_legacy_defaults() -> Result<()> {
    use rifflumen::dsp::peq::{Shape, Slope};
    let mut pedal = Pedal::new(Kind::Peq).with(&[1000, 6, 7]);
    let old = serde_json::to_value(&pedal)?;
    assert!(old.get("voicing").is_none());
    assert_eq!(serde_json::from_value::<Pedal>(old)?, pedal);
    for (shape, hz) in [(Shape::LowShelf, 20.), (Shape::HighShelf, 18000.)] {
        pedal.voicing.bands[0] = shape;
        let response = Response::from_pedal(&pedal, 48000).unwrap();
        assert!((response.gain_db(hz) - 6.).abs() < 0.01);
        assert!((response.gain_db(1000.) - 3.).abs() < 0.01);
    }
    pedal.voicing.bands[0] = Shape::Notch;
    pedal.set(1, 0);
    assert!(Response::from_pedal(&pedal, 48000).unwrap().gain_db(1000.) < -90.);
    pedal.voicing.bands[0] = Shape::Bell;
    for (slope, db) in [
        (Slope::Six, 20.),
        (Slope::Twelve, 40.),
        (Slope::TwentyFour, 80.),
    ] {
        for (slot, hz) in [(12, 1000), (13, 6500)] {
            pedal.voicing.cuts[slot - 12] = slope;
            pedal.set(slot, hz);
            let response = Response::from_pedal(&pedal, 48000).unwrap();
            assert!((response.gain_db(hz as f32) + 3.0103).abs() < 0.001);
            if slot == 12 {
                assert!((response.gain_db(100.) + db).abs() < 0.1);
            }
            assert_eq!(
                serde_json::from_slice::<Pedal>(&serde_json::to_vec(&pedal)?)?,
                pedal
            );
            pedal.set(slot, Kind::Peq.off_value(slot).unwrap());
        }
    }
    Ok(())
}
