//! MIDI input is opt-in. The OS callback only copies short channel messages
//! into a bounded queue. File access and mapping run on the control thread.
use crate::{preset::Preset, Result};
use midir::{MidiInput, MidiInputConnection};
use rtrb::{Consumer, RingBuffer};

#[derive(Debug, Copy, Clone, Eq, PartialEq)]
pub enum Message {
    Program(u8),
    Control { number: u8, value: u8 },
}
impl Message {
    pub fn parse(bytes: &[u8]) -> Option<Self> {
        match *bytes {
            [0xc0..=0xcf, pc @ 0..=127] => Some(Self::Program(pc)),
            [0xb0..=0xbf, number @ 0..=119, value @ 0..=127] => {
                Some(Self::Control { number, value })
            }
            _ => None,
        }
    }
}
pub fn ports() -> Result<Vec<String>> {
    let input = MidiInput::new("RiffLumen")?;
    Ok(input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_default())
        .collect())
}
pub struct Input {
    _connection: MidiInputConnection<()>,
    events: Consumer<Message>,
}
impl Input {
    pub fn connect(index: usize) -> Result<Self> {
        let input = MidiInput::new("RiffLumen")?;
        let port = input
            .ports()
            .get(index)
            .ok_or("MIDI port unavailable")?
            .clone();
        let (mut tx, events) = RingBuffer::new(512);
        let connection = input
            .connect(
                &port,
                "RiffLumen in",
                move |_, bytes, _| {
                    if let Some(m) = Message::parse(bytes) {
                        let _ = tx.push(m);
                    }
                },
                (),
            )
            .map_err(|e| e.to_string())?;
        Ok(Self {
            _connection: connection,
            events,
        })
    }
    pub fn poll(&mut self) -> Option<Message> {
        self.events.pop().ok()
    }
}

/// The fourth slot maps bypass (0–63 off, 64–127 on). Multiple pedals can
/// deliberately share one controller. Bindings move with their pedal.
pub fn control(board: &mut Preset, number: u8, value: u8) -> bool {
    let mut changed = false;
    for fx in board.lanes.iter_mut().flatten() {
        for (i, p) in fx.kind.parameters().iter().enumerate() {
            if fx.cc(i) == Some(number) {
                let range = i32::from(p.max - p.min);
                let v = p.min + ((range * i32::from(value.min(127)) + 63) / 127) as i16;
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
