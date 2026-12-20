//! The editor must work without devices, MIDI drivers or a terminal.
use super::*;
use crate::preset::{factory, Routing};

#[test]
fn all_parameter_steps_respect_native_ranges_and_reject_padding() -> Result<()> {
    let slot = Slot { lane: 0, index: 0 };
    for &kind in Kind::ALL {
        let mut p = Preset::empty("Parameters");
        p.lanes[0].push(Pedal::new(kind));
        for (index, spec) in kind.parameters().iter().enumerate() {
            for value in [i16::MIN, spec.default, i16::MAX, spec.default] {
                Edit::Parameter {
                    change: Change::Set(value),
                    slot,
                    parameter: index,
                }
                .apply_to(&mut p, 48000)?;
                assert_eq!(p.lanes[0][0].values[index], value.clamp(spec.min, spec.max));
            }
            for (steps, expected) in [
                (1, (spec.default + spec.step).min(spec.max)),
                (i16::MIN, spec.min),
                (i16::MAX, spec.max),
            ] {
                Edit::AdjustParameter {
                    slot,
                    parameter: index,
                    steps,
                }
                .apply_to(&mut p, 48000)?;
                assert_eq!(p.lanes[0][0].values[index], expected, "{kind:?} {index}");
                Edit::Parameter {
                    change: Change::Reset,
                    slot,
                    parameter: index,
                }
                .apply_to(&mut p, 48000)?;
                assert_eq!(p.lanes[0][0].values[index], spec.default);
            }
        }
        let before = p.clone();
        assert!(Edit::AdjustParameter {
            slot,
            parameter: kind.parameters().len(),
            steps: 1
        }
        .apply_to(&mut p, 48000)
        .is_err());
        assert_eq!(before, p);
    }
    Ok(())
}

#[test]
fn all_route_controls_agree_with_preset_validation_and_can_reset() -> Result<()> {
    use Change::{Reset, Set, Steps};
    let mut p = factory(5);
    for field in RouteControl::ALL {
        for change in [Steps(i16::MAX), Steps(i16::MIN), Set(i16::MAX), Reset] {
            Edit::Route(field, change).apply_to(&mut p, 48000)?;
            p.validate()?;
        }
    }
    assert_eq!(p.routing, Routing::default());
    assert_eq!(p.blend, 50);
    for (step, hz) in [
        (-1, 0),
        (1, 800),
        (-10, 300),
        (-2, 200),
        (1, 210),
        (-10, 40),
        (-1, 0),
    ] {
        Edit::Route(RouteControl::Crossover, Steps(step)).apply_to(&mut p, 48000)?;
        assert_eq!(p.routing.hz, hz);
    }
    p.routing.prefix = 9;
    Edit::Route(RouteControl::Shared, Steps(-1)).apply_to(&mut p, 48000)?;
    assert_eq!(p.routing.prefix, 1);
    Edit::Global(Global::Blend, Set(90)).apply_to(&mut p, 48000)?;
    Edit::Route(RouteControl::Blend, Steps(50)).apply_to(&mut p, 48000)?;
    assert_eq!(p.blend, 100);
    Ok(())
}

#[test]
fn scene_assignments_exclude_pedal_ccs_and_stale_targets_are_rejected() -> Result<()> {
    let mut p = factory(4);
    let slot = Slot { lane: 2, index: 0 };
    Edit::Scene(SceneEdit::Seed).apply_to(&mut p, 48000)?;
    Edit::Bind {
        target: Binding::Parameter { slot, parameter: 8 },
        number: 80,
    }
    .apply_to(&mut p, 48000)?;
    let learned = Edit::Scene(SceneEdit::CycleBinding {
        scene: 0,
        forward: true,
    })
    .apply_to(&mut p, 48000)?;
    assert_eq!(learned, Feedback::Bound(81));
    let before = p.clone();
    for edit in [
        Edit::Bind {
            target: Binding::Switch(slot),
            number: 81,
        },
        Edit::Bind {
            target: Binding::Scene(1),
            number: 80,
        },
        Edit::Bind {
            target: Binding::Parameter {
                slot,
                parameter: 99,
            },
            number: 9,
        },
        Edit::Bind {
            target: Binding::Scene(3),
            number: 5,
        },
        Edit::Toggle(Slot { lane: 4, index: 1 }),
        Edit::Remove(Slot {
            lane: 0,
            index: 100,
        }),
        Edit::Insert {
            at: slot,
            kind: Kind::Nam,
        },
        Edit::Expression {
            slot,
            parameter: 7,
            end: ExpressionEnd::Heel,
        },
    ] {
        assert!(edit.apply_to(&mut p, 48000).is_err());
        assert_eq!(p, before);
    }
    Edit::Expression {
        slot,
        parameter: 8,
        end: ExpressionEnd::Toe,
    }
    .apply_to(&mut p, 48000)?;
    Edit::ClearBindings(slot).apply_to(&mut p, 48000)?;
    assert_eq!(slot.pedal(&p).unwrap().cc(8), None);
    assert_eq!(slot.pedal(&p).unwrap().expression[8], None);
    p.validate()
}
