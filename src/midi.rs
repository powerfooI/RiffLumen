//! MIDI input is opt-in. The OS callback only copies short channel messages
//! into a bounded queue. File access and mapping run on the control thread.
pub use crate::editor::control;
#[cfg(feature = "devices")]
use crate::Result;
#[cfg(feature = "devices")]
use midir::{MidiInput, MidiInputConnection};
#[cfg(feature = "devices")]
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
#[cfg(feature = "devices")]
pub fn ports() -> Result<Vec<String>> {
    let input = MidiInput::new("RiffLumen")?;
    Ok(input
        .ports()
        .iter()
        .map(|p| input.port_name(p).unwrap_or_default())
        .collect())
}
#[cfg(feature = "devices")]
pub struct Input {
    _connection: MidiInputConnection<()>,
    events: Consumer<Message>,
}
#[cfg(feature = "devices")]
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

/// Scene switches are momentary. Only a low-to-high crossing fires a recall.
#[derive(Default)]
pub struct Footswitches(u128);
impl Footswitches {
    pub fn press(&mut self, number: u8, value: u8) -> bool {
        if number >= 120 {
            return false;
        }
        let bit = 1u128 << number;
        let down = self.0 & bit != 0;
        if value >= 64 {
            self.0 |= bit;
        } else {
            self.0 &= !bit;
        }
        !down && value >= 64
    }
}
