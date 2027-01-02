//! One ASIO driver owns the clock for both directions. Only the controller
//! thread touches COM. The driver's callback only moves and processes samples.
mod blocks;
use self::blocks::Blocks;
use super::*;
use maolan_asio::{
    com, stream::event, BufferSizes, CallbackContext, Driver, DriverInfo, StreamConfig,
};
use std::{sync::mpsc, thread};

#[derive(Clone)]
pub struct Endpoint {
    pub name: String,
    pub channels: usize,
    pub discovered_rate: u32,
    id: String,
    info: DriverInfo,
    buffers: BufferSizes,
}

impl Endpoint {
    pub fn hardware_id(&self) -> Option<&str> {
        Some(&self.id)
    }

    pub fn id(&self) -> String {
        self.id.clone()
    }

    pub fn nominal_rate(&self, _input: bool) -> Option<u32> {
        Some(self.discovered_rate)
    }

    pub fn supports(&self, format: Format) -> Option<bool> {
        // Confirm other rates with the driver when opening the stream.
        (self.discovered_rate == format.rate).then_some(true)
    }

    fn check_pair(&self, output: &Self) -> Result<()> {
        if self.info.clsid != output.info.clsid {
            return Err(crate::Diagnostic::AsioPair.into());
        }
        Ok(())
    }
}

fn initialize() -> Result<com::ComGuard> {
    com::initialize().map_err(|hr| format!("ASIO COM initialization failed ({hr:?})").into())
}

pub fn devices() -> Result<(Vec<Endpoint>, Vec<Endpoint>)> {
    let drivers = maolan_asio::drivers()?;
    if drivers.is_empty() {
        return Ok((Vec::new(), Vec::new()));
    }
    // Discovery must not change rates, allocate driver buffers, or keep an
    // interface open while the user edits a board offline.
    thread::spawn(move || -> Result<_> {
        let guard = initialize()?;
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        for info in drivers {
            let Ok(driver) = Driver::open(&info, &guard) else {
                continue;
            };
            let (Ok((ins, outs)), Ok(rate), Ok(buffers)) = (
                driver.channels(),
                driver.sample_rate(),
                driver.buffer_sizes(),
            ) else {
                continue;
            };
            let g = info.clsid;
            let id = format!(
                "asio:{:08x}-{:04x}-{:04x}-{:04x}-{:012x}",
                g.data1,
                g.data2,
                g.data3,
                u16::from_be_bytes([g.data4[0], g.data4[1]]),
                u64::from_be_bytes(g.data4) & 0xffff_ffff_ffff
            );
            let name: String = info.name.chars().filter(|c| !c.is_control()).collect();
            for (channels, list) in [(ins, &mut inputs), (outs, &mut outputs)] {
                if channels > 0 {
                    list.push(Endpoint {
                        name: name.clone(),
                        channels: channels as usize,
                        discovered_rate: rate.round() as u32,
                        id: id.clone(),
                        info: info.clone(),
                        buffers,
                    });
                }
            }
        }
        Ok((inputs, outputs))
    })
    .join()
    .map_err(|_| "ASIO device discovery failed")?
}

pub(super) fn validate_reamp(
    input: &Endpoint,
    output: &Endpoint,
    route: (usize, usize),
    format: Format,
) -> Result<()> {
    input.check_pair(output)?;
    if route.0 >= input.channels || route.1 >= output.channels {
        return Err("Reamp channel unavailable".into());
    }
    if input.discovered_rate != format.rate
        || output.discovered_rate != format.rate
        || !(input.buffers.min..=input.buffers.max).contains(&(format.size as i32))
    {
        return Err("Reamp requires a 48 kHz ASIO interface with 128-frame buffers".into());
    }
    Ok(())
}

// Keep the apartment, driver and borrowed stream on one thread. Join on the
// final drop so a subsequent start can acquire the driver immediately.
pub(super) type Stream = Arc<Owner>;

pub(super) struct Owner {
    stop: mpsc::Sender<()>,
    thread: Option<thread::JoinHandle<()>>,
    frames: Arc<AtomicUsize>,
}

impl Drop for Owner {
    fn drop(&mut self) {
        let _ = self.stop.send(());
        if let Some(worker) = self.thread.take() {
            let _ = worker.join();
        }
    }
}

impl Owner {
    pub(super) fn frames(&self) -> usize {
        self.frames.load(Relaxed)
    }
}

enum Report {
    Playback(Arc<Controls>),
    Capture(Arc<AtomicBool>),
}

impl Report {
    fn interrupted(&self, events: u32) -> bool {
        let reset = events
            & (event::RESET_REQUESTED | event::BUFFER_SIZE_CHANGED | event::SAMPLE_RATE_CHANGED)
            != 0;
        let dropout = events & (event::OVERLOAD | event::RESYNC_REQUESTED) != 0;
        match self {
            Self::Playback(ctl) => {
                if dropout {
                    ctl.device_xruns.fetch_add(1, Relaxed);
                    ctl.xruns.fetch_add(1, Relaxed);
                }
                if reset {
                    ctl.failed.store(true, Release);
                }
                reset
            }
            Self::Capture(failed) => {
                if reset || dropout {
                    failed.store(true, Release);
                }
                reset || dropout
            }
        }
    }
}

fn open(
    endpoint: &Endpoint,
    config: StreamConfig,
    report: Report,
    mut process: impl FnMut(CallbackContext<'_>) + Send + 'static,
) -> Result<Stream> {
    let info = endpoint.info.clone();
    let (tx, ready) = mpsc::sync_channel(1);
    let (stop, rx) = mpsc::channel();
    let frames = Arc::new(AtomicUsize::new(config.buffer_size));
    let period = frames.clone();
    let worker = thread::Builder::new().name("ASIO".into()).spawn(move || {
        let run = || -> Result<()> {
            let guard = initialize()?;
            let mut driver = Driver::open(&info, &guard)?;
            let (ins, outs) = driver.channels()?;
            if (config.num_inputs != 0 && ins as usize != config.num_inputs)
                || (config.num_outputs != 0 && outs as usize != config.num_outputs)
            {
                return Err("ASIO channel layout changed. Refresh devices".into());
            }
            let reamp = match &report {
                Report::Playback(ctl) if matches!(ctl.probe, Some(TestOutput::Reamp(_))) => {
                    Some(ctl.clone())
                }
                _ => None,
            };
            if (reamp.is_some() || matches!(report, Report::Capture(_)))
                && driver.sample_rate()? != config.sample_rate
            {
                return Err(crate::Diagnostic::ReferenceFormat.into());
            }
            let strict = reamp.is_some();
            let mut stream = driver.stream(&config, move |mut ctx| {
                period.store(ctx.frames(), Relaxed);
                if let Some(ctl) = reamp
                    .as_ref()
                    .filter(|_| ctx.frames() != config.buffer_size)
                {
                    ctl.failed.store(true, Release);
                    for ch in 0..ctx.num_outputs() {
                        ctx.output(ch).fill(0.);
                    }
                    return;
                }
                process(ctx);
            })?;
            if strict && stream.buffer_size != config.buffer_size {
                return Err("Reamp requires 128-frame ASIO buffers".into());
            }
            stream.start()?;
            tx.send(Ok(())).map_err(|_| "ASIO startup cancelled")?;
            while let Err(mpsc::RecvTimeoutError::Timeout) =
                rx.recv_timeout(Duration::from_millis(10))
            {
                if report.interrupted(stream.take_events()) {
                    break;
                }
            }
            Ok(())
        };
        if let Err(e) = run() {
            let _ = tx.send(Err(e));
        }
    })?;
    let owner = Arc::new(Owner {
        stop,
        thread: Some(worker),
        frames,
    });
    ready
        .recv()
        .map_err(|_| "ASIO driver stopped during startup")??;
    Ok(owner)
}

pub(super) fn duplex(
    setup: &Setup,
    input: &Endpoint,
    output: &Endpoint,
    route: (usize, usize),
) -> Result<(LiveStream, LiveStream)> {
    input.check_pair(output)?;
    let (ins, outs) = (input.channels, output.channels);
    let mut source = Callback::new(&setup.input, route.0);
    let mut sink = Callback::new(&setup.output, route.1);
    let (in_status, out_status) = (source.status.clone(), sink.status.clone());
    let ctl = setup.controls.clone();
    let config = StreamConfig {
        sample_rate: setup.format.rate.into(),
        buffer_size: setup.format.size,
        num_inputs: ins,
        num_outputs: outs,
    };
    let mut blocks = Blocks::new(setup.format.size, ins, outs);
    let stream = open(input, config, Report::Playback(ctl.clone()), move |ctx| {
        blocks.transfer(ctx, |data, out| {
            source.feed(data, ins, &ctl);
            sink.play(out, outs, &ctl);
        });
    })?;
    Ok((
        LiveStream {
            _stream: Some(stream.clone()),
            status: in_status,
        },
        LiveStream {
            _stream: Some(stream),
            status: out_status,
        },
    ))
}

impl<T: Sink> Callback<T> {
    pub(super) fn open_output(
        mut self,
        device: &Endpoint,
        format: Format,
        controls: &Arc<Controls>,
    ) -> Result<LiveStream> {
        let outs = device.channels;
        let status = self.status.clone();
        let ctl = controls.clone();
        let config = StreamConfig {
            sample_rate: format.rate.into(),
            buffer_size: format.size,
            num_inputs: 0,
            num_outputs: outs,
        };
        let mut blocks = Blocks::new(format.size, 0, outs);
        let stream = open(device, config, Report::Playback(ctl.clone()), move |ctx| {
            blocks.transfer(ctx, |_, out| self.play(out, outs, &ctl));
        })?;
        Ok(LiveStream {
            _stream: Some(stream),
            status,
        })
    }
}

pub(super) fn capture(
    endpoint: &Endpoint,
    rate: u32,
    failed: Arc<AtomicBool>,
    mut receive: impl FnMut(&[f32]) + Send + 'static,
) -> Result<Stream> {
    if endpoint.discovered_rate != rate {
        return Err(crate::Diagnostic::ReferenceFormat.into());
    }
    let size = endpoint.buffers.preferred.clamp(1, 4096) as usize;
    let config = StreamConfig {
        sample_rate: rate.into(),
        buffer_size: size,
        num_inputs: endpoint.channels,
        num_outputs: 0,
    };
    let mut blocks = Blocks::new(size, endpoint.channels, 0);
    open(endpoint, config, Report::Capture(failed), move |ctx| {
        blocks.transfer(ctx, |input, _| receive(input));
    })
}

// A live ASIO stream cannot hand one direction over to another clock.
impl Monitor {
    pub fn switch_input(&mut self, _: &Endpoint, _: usize) -> Result<()> {
        Err(crate::Diagnostic::AsioSwitch.into())
    }

    pub fn switch_output(&mut self, _: &Endpoint, _: usize) -> Result<()> {
        Err(crate::Diagnostic::AsioSwitch.into())
    }
}

impl Preview {
    pub fn switch_output(&mut self, _: &Endpoint, _: usize) -> Result<()> {
        Err(crate::Diagnostic::AsioSwitch.into())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dropouts_count_but_resets_stop_the_stream() {
        let ctl = Arc::new(Controls::default());
        let report = Report::Playback(ctl.clone());
        assert!(!report.interrupted(event::LATENCIES_CHANGED));
        assert!(!report.interrupted(event::OVERLOAD));
        assert_eq!(ctl.performance().device_xruns, 1);
        assert_eq!(ctl.performance().xruns, 1);
        assert!(!ctl.failed.load(Acquire));
        assert!(report.interrupted(event::BUFFER_SIZE_CHANGED));
        assert!(ctl.failed.load(Acquire));
        let failed = Arc::new(AtomicBool::new(false));
        assert!(Report::Capture(failed.clone()).interrupted(event::RESYNC_REQUESTED));
        assert!(failed.load(Acquire));
    }

    #[test]
    fn duplex_requires_one_driver_even_if_display_names_match() {
        let info = DriverInfo {
            name: "Interface".into(),
            description: None,
            clsid: maolan_asio::abi::AbiGuid {
                data1: 1,
                data2: 2,
                data3: 3,
                data4: [0; 8],
            },
        };
        let input = Endpoint {
            name: info.name.clone(),
            channels: 8,
            discovered_rate: 48_000,
            id: "asio:1".into(),
            info,
            buffers: BufferSizes {
                min: 64,
                max: 256,
                preferred: 128,
                granularity: -1,
            },
        };
        let mut output = input.clone();
        let format = Format {
            rate: 48_000,
            size: 128,
        };
        assert!(validate_reamp(&input, &output, (6, 0), format).is_ok());
        assert!(validate_reamp(&input, &output, (8, 0), format).is_err());
        output.discovered_rate = 44_100;
        assert!(validate_reamp(&input, &output, (6, 0), format).is_err());
        output.info.clsid.data1 = 4;
        assert!(input.check_pair(&output).is_err());
    }
}
