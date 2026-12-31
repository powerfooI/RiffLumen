//! Only the connection owns a CoreMIDI port. Routing and learning use the same
//! controller as the terminal, with file-backed recalls prepared by the rig.
use super::*;
use coremidi::{Client, EventList, InputPortWithContext, Protocol, Sources};
use rifflumen::{
    editor::{Binding, ExpressionEnd},
    midi::Message,
    session::{MidiController, MidiMode, MidiRecall, PreparedTone, Program},
};
use rtrb::{Consumer, RingBuffer};
use std::sync::{
    atomic::{AtomicBool, Ordering},
    Arc,
};

const CAPACITY: usize = 512;

pub struct Port {
    pub id: u32,
    pub name: String,
}

struct Connection {
    id: u32,
    rx: Consumer<Message>,
    sources_changed: Arc<AtomicBool>,
    // Dispose the port before its owning client.
    _port: InputPortWithContext<u32>,
    _client: Client,
}

// CoreMIDI delivers Universal MIDI Packets, including packets with more than
// one word. Skip entire unsupported messages, even if a payload resembles a CC.
fn receive(mut words: &[u32], mut push: impl FnMut(Message)) {
    while let Some(&word) = words.first() {
        let kind = (word >> 28) as usize;
        let len = [1, 1, 1, 2, 2, 4, 1, 1, 2, 2, 2, 3, 3, 4, 4, 4][kind];
        if kind == 2 {
            let [_, status, key, value] = word.to_be_bytes();
            let bytes = [status, key, value];
            let n = if status >> 4 == 0xc { 2 } else { 3 };
            if let Some(event) = Message::parse(&bytes[..n]) {
                push(event);
            }
        }
        words = words.get(len..).unwrap_or_default();
    }
}

impl Connection {
    fn open(id: u32) -> Result<Self> {
        let error = |code| format!("CoreMIDI ({code})");
        let sources_changed = Arc::new(AtomicBool::new(false));
        let changed = sources_changed.clone();
        let client =
            Client::new_with_notifications("RiffLumen", move |note: &coremidi::Notification| {
                use coremidi::Notification::*;
                if matches!(note, ObjectRemoved(_) | ObjectAdded(_) | SetupChanged) {
                    changed.store(true, Ordering::Relaxed);
                }
            })
            .map_err(error)?;
        let source = Sources
            .into_iter()
            .find(|s| s.unique_id() == Some(id))
            .ok_or("MIDI source unavailable")?;
        let (mut tx, rx) = RingBuffer::new(CAPACITY);
        let mut port = client
            .input_port_with_protocol(
                "RiffLumen",
                Protocol::Midi10,
                move |events: &EventList, _: &mut u32| {
                    for packet in events.iter() {
                        receive(packet.data(), |event| {
                            let _ = tx.push(event);
                        });
                    }
                },
            )
            .map_err(error)?;
        port.connect_source(&source, id).map_err(error)?;
        Ok(Self {
            id,
            rx,
            sources_changed,
            _port: port,
            _client: client,
        })
    }
}

#[derive(Default)]
pub struct Midi {
    input: Option<Connection>,
    pub ports: Vec<Port>,
    pub controller: MidiController,
    pub last: Option<Message>,
    target: Option<Binding>,
}

#[derive(Clone, Copy)]
pub enum MidiCommand {
    Panel,
    Scan,
    Connect(Option<u32>),
    Target(Binding),
    Learn,
    Assign(Binding, Option<u8>),
    Capture(ExpressionEnd),
}

impl Midi {
    pub fn connected(&self) -> Option<u32> {
        self.input.as_ref().map(|c| c.id)
    }

    #[cfg(test)]
    pub(super) fn queued(&self) -> usize {
        self.input.as_ref().map_or(0, |input| input.rx.slots())
    }

    fn connect(&mut self, id: Option<u32>) -> Result<()> {
        if id != self.connected() {
            self.input = id.map(Connection::open).transpose()?;
            self.controller = Default::default();
            self.last = None;
        }
        Ok(())
    }

    fn scan(&mut self) -> Result<()> {
        self.ports = Sources
            .into_iter()
            .filter_map(|s| {
                let id = s.unique_id()?;
                Some(Port {
                    id,
                    name: s.display_name().unwrap_or_else(|| format!("MIDI {id}")),
                })
            })
            .collect();
        if self
            .connected()
            .is_some_and(|id| !self.ports.iter().any(|p| p.id == id))
        {
            self.connect(None)?;
        }
        Ok(())
    }
}

impl Rig {
    pub fn midi_target(&self) -> Option<Binding> {
        let board = self.session.board();
        match self.midi.target {
            Some(Binding::Scene(i)) if board.scenes.get(i).is_some_and(Option::is_some) => {
                return self.midi.target
            }
            Some(Binding::Switch(s)) if Some(s) == self.selected && s.pedal(board).is_some() => {
                return self.midi.target
            }
            Some(Binding::Parameter { slot, parameter })
                if Some(slot) == self.selected
                    && slot
                        .pedal(board)?
                        .kind
                        .parameters()
                        .get(parameter)
                        .is_some() =>
            {
                return self.midi.target
            }
            _ => {}
        }
        let slot = self.selected?;
        let fx = slot.pedal(board)?;
        Some(if fx.kind.parameters().is_empty() {
            Binding::Switch(slot)
        } else {
            Binding::Parameter { slot, parameter: 0 }
        })
    }

    pub fn assign_cc(&mut self, target: Binding, text: &str) -> Result<()> {
        let cc = text
            .trim()
            .parse::<u8>()
            .ok()
            .filter(|n| *n < 120)
            .ok_or(self.text(
                "Enter a CC from 0 to 119.",
                "请输入 0 到 119 之间的 CC 编号。",
            ))?;
        self.act(Action::Midi(MidiCommand::Assign(target, Some(cc))))
    }

    pub(super) fn midi_command(&mut self, cmd: MidiCommand) -> Result<()> {
        use MidiCommand::*;
        let previous = self.midi.controller.learn.take();
        match cmd {
            Panel if self.page == Page::Midi => self.set_page(Page::Parameters),
            Panel => {
                self.midi.scan()?;
                self.midi.target = (self.page == Page::Scenes
                    && self.session.board().scenes[self.stage.scene].is_some())
                .then_some(Binding::Scene(self.stage.scene));
                self.set_page(Page::Midi);
            }
            Scan => self.midi.scan()?,
            Connect(id) => self.midi.connect(id)?,
            Target(target) => {
                match target {
                    Binding::Switch(slot) | Binding::Parameter { slot, .. } => {
                        self.selected = Some(slot)
                    }
                    Binding::Scene(_) => {}
                }
                self.midi.target = Some(target);
            }
            Learn if previous.is_some() => {}
            Learn => {
                if self.midi.connected().is_none() {
                    return Err(self
                        .text("Choose a MIDI input first.", "请先选择 MIDI 输入。")
                        .into());
                }
                self.midi.controller.learn = self.midi_target();
            }
            Assign(target, number) => {
                let edit = match number {
                    Some(number) => Edit::Bind { target, number },
                    None => Edit::Unbind(target),
                };
                self.session.edit(edit)?;
            }
            Capture(end) => {
                if let Some(Binding::Parameter { slot, parameter }) = self.midi_target() {
                    self.session.edit(Edit::Expression {
                        slot,
                        parameter,
                        end,
                    })?;
                }
            }
        }
        Ok(())
    }

    // A failed or cancelled recall leaves the previous sound active. Track
    // held switches without applying CCs intended for the missing sound.
    // The next program change starts an independent batch.
    pub(super) fn discard_recall_controls(&mut self) -> Result<()> {
        let Some(input) = self.midi.input.as_mut() else {
            return Ok(());
        };
        let rx = &mut input.rx;
        let queued = rx.slots();
        let mut controls = std::iter::from_fn(|| match rx.peek() {
            Ok(Message::Control { .. }) => rx.pop().ok(),
            _ => None,
        })
        .take(queued);
        self.midi.controller.dispatch_until_recall(
            &mut self.session,
            MidiMode::Suspended,
            &mut controls,
            |_| {},
        )?;
        Ok(())
    }

    pub fn poll_midi(&mut self, suspended: bool) -> Result<bool> {
        let Some(input) = self.midi.input.as_ref() else {
            return Ok(false);
        };
        if input.sources_changed.swap(false, Ordering::Relaxed) {
            self.midi.scan()?;
            if self.midi.connected().is_none() {
                return Err(self
                    .text("MIDI input disconnected.", "MIDI 输入已断开。")
                    .into());
            }
            return Ok(self.page == Page::Midi);
        }
        if self.loading() || input.rx.is_empty() {
            return Ok(false);
        }
        let mut input = self.midi.input.take().unwrap();
        let result = self.midi_events(
            std::iter::from_fn(|| input.rx.pop().ok()).take(CAPACITY),
            suspended,
        );
        self.midi.input = Some(input);
        result
    }

    pub(super) fn midi_events(
        &mut self,
        events: impl Iterator<Item = Message>,
        suspended: bool,
    ) -> Result<bool> {
        let suspended = suspended
            || self.needs_recovery()
            || self.audition.is_some()
            || matches!(
                self.page,
                Page::Routing | Page::Asset(..) | Page::Add(_) | Page::Replace(_)
            );
        let mut changed = false;
        let mut last = None;
        let mut events = events;
        let result = (|| -> Result<()> {
            while !self.loading() {
                let mode = match self.page {
                    _ if suspended => MidiMode::Suspended,
                    Page::Looper => MidiMode::Looper,
                    Page::Setlist | Page::Live => MidiMode::Setlist {
                        songs: self.shelf.setlist(),
                        selected: self.stage.song,
                    },
                    _ => MidiMode::Performance,
                };
                let recall = self.midi.controller.dispatch_until_recall(
                    &mut self.session,
                    mode,
                    &mut events.by_ref().inspect(|m| last = Some(*m)),
                    |_| changed = true,
                )?;
                let Some(recall) = recall else { break };
                match recall {
                    MidiRecall::Song(_) if self.page == Page::Live && self.stage.unlisted => {
                        use rifflumen::session::Song;
                        self.cue(Cue::StepSong(
                            if matches!(last, Some(Message::Control { number: 93, .. })) {
                                Song::Previous
                            } else {
                                Song::Next
                            },
                        ))?
                    }
                    MidiRecall::Song(i) => self.cue(Cue::LoadSong(i))?,
                    MidiRecall::Scene(i) => self.cue(Cue::Recall(i))?,
                    MidiRecall::Program(n) => self.midi_program(n)?,
                }
                if let Some(job) = &mut self.job {
                    job.midi_recall = true;
                }
                changed = true;
            }
            Ok(())
        })();
        if let Some(m) = last {
            self.midi.last = Some(m);
        }
        if changed {
            self.preview.close();
            self.calibration = Calibration::Idle;
            self.schedule_levels(true);
            self.checkpoint(true)?;
        }
        result?;
        Ok(changed || self.page == Page::Midi && last.is_some())
    }

    fn midi_program(&mut self, n: u8) -> Result<()> {
        self.midi.target = None;
        if usize::from(n) < FACTORY.len() {
            let entry = Some(Entry::Factory(usize::from(n)));
            self.session
                .recall_from(factory(usize::from(n)), entry.clone())?;
            self.recall_entry(entry);
            return Ok(());
        }
        let home = self.home.clone();
        self.prepare(
            move |format| {
                let program = Program::load(&home, n)?.ok_or("MIDI program unavailable")?;
                Ok((PreparedTone::new(program.board, format)?, program.entry))
            },
            |r, (tone, entry)| {
                r.session.recall_prepared(tone, entry.clone())?;
                r.recall_entry(entry);
                Ok(())
            },
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn skip_whole_packets_and_accept_only_cc_and_program_changes() {
        let mut got = vec![];
        receive(
            &[
                0x30901234, 0x20b0017f, 0x40901234, 0x20c00100, 0x2090407f, 0x2fb07800, 0x25b10b40,
                0x20cf0900, 0x50123456, 0x20b0017f,
            ],
            |m| got.push(m),
        );
        assert_eq!(
            got,
            [
                Message::Control {
                    number: 11,
                    value: 64
                },
                Message::Program(9)
            ]
        );
    }
}
