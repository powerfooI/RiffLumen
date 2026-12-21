//! One stereo phrase with a reversible overdub. The controller allocates
//! both passes on first use. A stopped tape is parked for off-thread export.
use crate::{wav, Frame, Result};
use crossbeam_utils::atomic::AtomicCell;
use std::{fs::File, io::BufWriter, path::Path, sync::Arc};

#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum Mode {
    #[default]
    Empty,
    Armed,
    Recording,
    Closing,
    Playing,
    Overdub,
    Stopped,
}

#[derive(Clone, Copy, Default, PartialEq, Eq)]
#[repr(C, align(8))]
pub struct Status {
    pub frames: u32,
    pub progress: u16,
    pub mode: Mode,
    pub wet: bool,
}

#[derive(Clone, Copy, Default)]
#[repr(C, align(4))]
pub struct Options {
    pub reverse: bool,
    pub half: bool,
    pub quantize: bool,
    pub wet: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Action {
    Record,
    Stop,
    Undo,
    Clear,
}

#[derive(Default)]
struct Shared {
    options: AtomicCell<Options>,
    status: AtomicCell<Status>,
    action: AtomicCell<Option<Action>>,
    parked: AtomicCell<Option<Box<Tape>>>,
}
const _: () = assert!(
    AtomicCell::<Status>::is_lock_free()
        && AtomicCell::<Options>::is_lock_free()
        && AtomicCell::<Option<Action>>::is_lock_free()
        && AtomicCell::<Option<Box<Tape>>>::is_lock_free()
);

struct Tape {
    current: Vec<Frame>,
    alternate: Vec<Frame>,
    len: usize,
    undo: bool,
}
pub const MAX_SECONDS: u32 = 30;

pub struct Looper {
    shared: Arc<Shared>,
    rate: u32,
    initialized: bool,
}
pub(super) struct Transport {
    shared: Arc<Shared>,
    tape: Option<Box<Tape>>,
    mode: Mode,
    wet: bool,
    options: Options,
    pos: usize,
    half_step: bool,
    written: usize,
}

pub(super) fn pair(rate: u32) -> (Looper, Transport) {
    let shared = Arc::<Shared>::default();
    (
        Looper {
            shared: shared.clone(),
            rate,
            initialized: false,
        },
        Transport {
            shared,
            tape: None,
            mode: Mode::Empty,
            wet: false,
            options: Options::default(),
            pos: 0,
            half_step: false,
            written: 0,
        },
    )
}

impl Looper {
    pub fn configure(&self, options: Options) {
        self.shared.options.store(options)
    }
    pub fn status(&self) -> Status {
        self.shared.status.load()
    }
    pub fn request(&mut self, action: Action) -> Result<()> {
        if action == Action::Record && !self.initialized {
            let len = self.rate as usize * MAX_SECONDS as usize;
            self.shared.parked.store(Some(Box::new(Tape {
                current: vec![[0.; 2]; len],
                alternate: vec![[0.; 2]; len],
                len: 0,
                undo: false,
            })));
            self.initialized = true;
        }
        self.shared
            .action
            .compare_exchange(None, Some(action))
            .map_err(|_| "Looper command pending")?;
        Ok(())
    }
    /// The control thread owns the stopped tape for the duration of this call.
    pub fn export(&mut self, path: &Path) -> Result<()> {
        if self.status().mode != Mode::Stopped || self.shared.action.load().is_some() {
            return Err("Stop the loop before exporting".into());
        }
        let tape = self.shared.parked.take().ok_or("Loop unavailable")?;
        let save = || -> Result<()> {
            let writer = BufWriter::new(File::create_new(path)?);
            let mut file = hound::WavWriter::new(writer, wav::float_spec(self.rate, 2))?;
            for &v in tape.current[..tape.len].as_flattened() {
                file.write_sample(v)?
            }
            file.finalize()?;
            Ok(())
        };
        let result = save();
        self.shared.parked.store(Some(tape));
        result
    }
}

impl Transport {
    pub fn begin(&mut self) -> bool {
        self.options = self.shared.options.load();
        use Mode::*;
        if let Some(action) = self.shared.action.take() {
            if self.tape.is_none() {
                self.tape = self.shared.parked.take()
            }
            if let Some(t) = &mut self.tape {
                match action {
                    Action::Clear => {
                        self.mode = Empty;
                        t.len = 0;
                        t.undo = false;
                    }
                    Action::Stop => {
                        self.mode = if t.len == 0 { Empty } else { Stopped };
                    }
                    Action::Undo if self.mode == Overdub => self.mode = Playing,
                    Action::Undo if t.undo && matches!(self.mode, Playing | Stopped) => {
                        std::mem::swap(&mut t.current, &mut t.alternate);
                    }
                    Action::Record => match self.mode {
                        Empty => {
                            self.wet = self.options.wet;
                            self.mode = if self.options.quantize {
                                Armed
                            } else {
                                Recording
                            };
                        }
                        Armed => self.mode = Empty,
                        Recording => {
                            self.mode = if self.options.quantize {
                                Closing
                            } else {
                                Playing
                            }
                        }
                        Closing => self.mode = Recording,
                        Playing if !self.options.reverse && !self.options.half => {
                            t.undo = false;
                            self.written = 0;
                            self.mode = Overdub;
                        }
                        Stopped => self.mode = Playing,
                        _ => {}
                    },
                    _ => {}
                }
            }
        }
        if matches!(self.mode, Empty | Stopped) {
            self.pos = 0;
            self.half_step = false;
            if let Some(t) = self.tape.take() {
                self.shared.parked.store(Some(t))
            }
        }
        self.options.quantize || matches!(self.mode, Armed | Closing)
    }

    pub fn mix(&mut self, block: &mut [Frame], bars: &[bool], wet: bool) {
        use Mode::*;
        if self.wet != wet {
            return;
        }
        let Some(t) = &mut self.tape else { return };
        for (x, &bar) in block.iter_mut().zip(bars) {
            if bar || !self.options.quantize {
                match self.mode {
                    Armed => self.mode = Recording,
                    Closing => self.mode = Playing,
                    _ => {}
                }
            }
            match self.mode {
                Recording | Closing => {
                    t.current[t.len] = *x;
                    t.len += 1;
                    if t.len == t.current.len() {
                        self.mode = Playing
                    }
                }
                Playing | Overdub => {
                    let dub = self.mode == Overdub;
                    let next = if !dub && self.options.reverse {
                        if self.pos == 0 {
                            t.len - 1
                        } else {
                            self.pos - 1
                        }
                    } else {
                        (self.pos + 1) % t.len
                    };
                    let half = !dub && self.options.half;
                    let a = t.current[self.pos];
                    for ch in 0..2 {
                        x[ch] += if half && self.half_step {
                            (a[ch] + t.current[next][ch]) * 0.5
                        } else {
                            a[ch]
                        };
                    }
                    if dub {
                        t.alternate[self.pos] = *x;
                        self.written += 1;
                        // Swap only at a complete lap so undo never reads a partial take.
                        if self.written == t.len {
                            std::mem::swap(&mut t.current, &mut t.alternate);
                            t.undo = true;
                            self.mode = Playing;
                        }
                    }
                    if !half || self.half_step {
                        self.pos = next;
                    }
                    self.half_step = half && !self.half_step;
                }
                _ => {}
            }
        }
    }

    pub fn publish(&self) {
        let frames = match self.mode {
            Mode::Empty => 0,
            Mode::Stopped => self.shared.status.load().frames,
            _ => self.tape.as_ref().map_or(0, |t| t.len as u32),
        };
        self.shared.status.store(Status {
            frames,
            mode: self.mode,
            wet: self.wet,
            progress: (self.pos * 1000 / frames.max(1) as usize) as u16,
        });
    }
}
