//! Synchronous device substitute for tests and profiling. Only device discovery,
//! stream scheduling and the OS clock are outside the exercised audio path.
use super::*;

/// One caller feeds a mono block and receives the protected stereo output.
/// Drop this driver when stopping the corresponding session.
pub struct Driver {
    input: Callback<Input>,
    output: Callback<Output>,
    controls: Arc<Controls>,
    block: Vec<Frame>,
}

pub(crate) fn open(
    format: Format,
    board: &Preset,
    controls: Controls,
) -> Result<(Monitor, Driver)> {
    let (setup, controller, practice) = prepare(format, board, controls)?;
    let driver = Driver {
        input: Callback::new(&setup.input, 0),
        output: Callback::new(&setup.output, 0),
        controls: setup.controls.clone(),
        block: vec![[0.; 2]; format.size],
    };
    let stream = |status| LiveStream {
        _stream: None,
        status,
    };
    let monitor = Monitor {
        input: stream(driver.input.status.clone()),
        output: stream(driver.output.status.clone()),
        setup,
        controller,
        practice,
    };
    Ok((monitor, driver))
}

impl Driver {
    /// The input length must equal the session block size.
    pub fn block(&mut self, mono: &[f32]) -> &[Frame] {
        assert_eq!(mono.len(), self.block.len());
        self.input.feed(mono, 1, &self.controls);
        self.output
            .play(self.block.as_flattened_mut(), 2, &self.controls);
        #[cfg(test)]
        assert_eq!(self.controls.xruns.load(Relaxed), 0);
        &self.block
    }
}
