//! Self-contained fixture. Each component has an independent transfer function.
//! A third excitation traverses all three and the real stereo POST processors.
use super::*;
use crate::excite;
use rifflumen::preset;
use rifflumen_lab::archive::Origin;

const RATE: u32 = 48000;

fn render(preset: &Preset, data: &mut [Frame]) -> Result<()> {
    let mut rack = Rack::prepare(
        preset,
        Format {
            rate: RATE,
            size: 128,
        },
    )?;
    for block in data.as_chunks_mut::<128>().0 {
        rack.process(block);
    }
    Ok(())
}

fn target(stage: Stage, data: &mut [Frame]) -> Result<()> {
    if stage == Stage::Cab {
        let mut cabinet = Preset::empty("Synthetic target");
        cabinet.lanes[0].push(Pedal::new(Kind::V30));
        return render(&cabinet, data);
    }
    let mut low = 0.;
    for frame in data {
        let x = frame[0];
        low += 0.38 * (x - low);
        let v = match stage {
            Stage::Drive => 0.12 * (13. * x).tanh(),
            Stage::Amp => 0.16 * (12. * (0.7 * low + 0.3 * x)).tanh(),
            Stage::Cab => unreachable!(),
        };
        *frame = [v; 2];
    }
    Ok(())
}

pub(crate) fn demo(out: &Path) -> Result<()> {
    archive::create_dir(out)?;
    let mut plan = json!({"original":"strike", "chain_check":"chain", "picking_check":"picks"});
    for (i, stage) in [Stage::Drive, Stage::Amp, Stage::Cab]
        .into_iter()
        .enumerate()
    {
        let name = stage.name();
        archive::create_dir(&out.join(name))?;
        for test in [false, true] {
            let mut dry = if stage == Stage::Cab {
                excite::signal(test)
            } else {
                excite::dynamic_signal(test)
            };
            for v in dry.iter_mut().flatten() {
                *v *= 10.;
            }
            let mut wet = dry.clone();
            target(stage, &mut wet)?;
            let dir = out.join(name).join(if test { "check" } else { "fit" });
            archive::save(&dir, Origin::Synthetic, RATE, &dry, &wet)?;
        }
        plan[name] = json!({
            "slot": i + 3,
            "fit": format!("{name}/fit"),
            "check": format!("{name}/check"),
            "delay_frames": 0,
        });
    }

    let mut serial = excite::stimulus(48193, 4, 1);
    for v in serial.iter_mut().flatten() {
        *v *= 4.;
    }
    let mut response = serial.clone();
    for stage in [Stage::Drive, Stage::Amp, Stage::Cab] {
        target(stage, &mut response)?;
    }
    archive::save(
        &out.join("serial"),
        Origin::Synthetic,
        RATE,
        &serial,
        &response,
    )?;
    plan["serial_check"] = "serial".into();

    let mut dry = excite::stimulus(46277, 6, 2);
    dry[11 * RATE as usize / 2..].fill([0.; 2]);
    full_chain(&out.join("chain"), dry)?;
    full_chain(&out.join("picks"), picking_probe())?;
    serde_json::to_writer_pretty(fs::File::create_new(out.join("plan.json"))?, &plan)?;
    Ok(())
}

pub(super) fn picking_probe() -> Vec<Frame> {
    // Independent stopped string probes. Alternate three input levels at
    // the same pitch and leave clear gaps for measuring the wet returns.
    let mut picks = excite::stimulus(98221, 6, 1);
    for (i, frame) in picks.iter_mut().enumerate() {
        let rate = RATE as usize;
        let period = rate / 2;
        let t = (i % period) as f32 / RATE as f32 - 0.05;
        let phase = std::f32::consts::TAU * 110. * t;
        let strength = [0.003, 0.007, 0.014][i / period % 3];
        let value = if (0.0..0.26).contains(&t) {
            let attack = (t * 1000.).min(1.) * ((0.26 - t) * 250.).min(1.);
            let tone = phase.sin() + 0.36 * (phase * 2.).sin() + 0.21 * (phase * 5.).sin();
            strength * attack * (tone * (-6. * t).exp() + frame[0] * 80. * (-65. * t).exp())
        } else {
            0.
        };
        *frame = [value; 2];
    }
    picks
}

fn full_chain(dir: &Path, dry: Vec<Frame>) -> Result<()> {
    let mut wet = dry.clone();
    let mut post = preset::factory(4);
    let mut pre = Preset::empty("Input");
    pre.input_db = post.input_db;
    pre.lanes[0] = post.lanes[0].drain(..2).collect();
    post.input_db = 0;
    post.lanes[0].drain(..3);
    render(&pre, &mut wet)?;
    for stage in [Stage::Drive, Stage::Amp, Stage::Cab] {
        target(stage, &mut wet)?;
    }
    render(&post, &mut wet)?;
    archive::save(dir, Origin::Synthetic, RATE, &dry, &wet)
}
