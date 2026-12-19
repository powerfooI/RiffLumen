//! Apply pedal bindings independently of the MIDI driver.
use crate::preset::Preset;

/// The fourth slot maps bypass (0–63 off, 64–127 on). Multiple pedals can
/// deliberately share one controller. Bindings move with their pedal.
pub fn control(board: &mut Preset, number: u8, value: u8) -> bool {
    let mut changed = false;
    for fx in board.lanes.iter_mut().flatten() {
        for (i, p) in fx.kind.parameters().iter().enumerate() {
            if fx.cc(i) == Some(number) {
                let [heel, toe] = fx.expression[i].unwrap_or([p.min, p.max]);
                // Interpolate in native units. Endpoints can run in either direction.
                let span = i32::from(toe) - i32::from(heel);
                let delta = (span.abs() * i32::from(value.min(127)) + 63) / 127;
                let v = (i32::from(heel) + span.signum() * delta) as i16;
                changed |= v != fx.values[i];
                fx.set(i, v);
            }
        }
        if fx.midi[3] == Some(number) {
            changed |= fx.enabled != (value >= 64);
            fx.enabled = value >= 64;
        }
    }
    changed
}
