//! A single output clock for all the matching takes. No input, track, recorder
//! or guitar rig is started. The caller drops the stream on leaving the review.
use super::*;
use crate::{tone_match::ListeningSet, Diagnostic};

pub struct Player {
    output: LiveStream,
    controls: Arc<Controls>,
    state: Arc<State>,
}

#[derive(Default)]
struct State {
    source: AtomicUsize,
    position: AtomicUsize,
}

struct Mixer {
    audio: ListeningSet,
    state: Arc<State>,
    weights: [f32; 3],
    from: [f32; 3],
    target: [f32; 3],
    ramp: usize,
    cursor: usize,
}

impl Mixer {
    fn new(audio: ListeningSet, state: Arc<State>) -> Self {
        Self {
            audio,
            state,
            weights: [0.; 3],
            from: [0.; 3],
            target: [0.; 3],
            ramp: 0,
            cursor: 0,
        }
    }
}

impl Sink for Mixer {
    fn play(&mut self, data: &mut [f32], channels: usize, route: Route, ctl: &Controls) {
        data.fill(0.);
        let fade = self.audio.rate() as usize / 200;
        let source = self.state.source.load(Relaxed);
        let mut target = [0.; 3];
        if source < self.audio.count() {
            target[source] = f32::from_bits(ctl.gain.load(Relaxed));
        }
        if self.target != target {
            self.from = self.weights;
            self.target = target;
            self.ramp = fade;
        }
        let len = self.audio.frames();
        for dest in data.chunks_exact_mut(channels) {
            if self.ramp > 0 {
                self.ramp -= 1;
                let left = self.ramp as f32 / fade as f32;
                self.weights =
                    std::array::from_fn(|i| self.from[i] * left + self.target[i] * (1. - left));
            }
            let mut frame = [0.; 2];
            for i in 0..self.audio.count() {
                if self.weights[i] != 0. {
                    let sample = self.audio.sample(i, self.cursor);
                    frame[0] += sample[0] * self.weights[i];
                    frame[1] += sample[1] * self.weights[i];
                }
            }
            let edge = self.cursor.min(len - 1 - self.cursor).min(fade) as f32 / fade as f32;
            route.write(dest, frame.map(|x| x * edge), 1.);
            self.cursor = (self.cursor + 1) % len;
        }
        self.state.position.store(self.cursor, Relaxed);
    }
}

fn gain(master_db: i32, muted: bool) -> f32 {
    // Keep the common headroom and avoid introducing limiter differences.
    if muted {
        0.
    } else {
        crate::dsp::db(master_db.min(0) as f32)
    }
}

impl Player {
    pub fn open(
        device: &Endpoint,
        first: usize,
        format: Format,
        audio: &ListeningSet,
        source: usize,
        master_db: i32,
        muted: bool,
    ) -> Result<Self> {
        format.validate()?;
        if first >= device.channels || format.rate != audio.rate() || source >= audio.count() {
            return Err(Diagnostic::InvalidOutput.into());
        }
        let controls = Arc::new(Controls::default());
        controls.update(gain(master_db, muted), false);
        let state = Arc::new(State::default());
        state.source.store(source, Relaxed);
        let slot = Arc::new(AtomicCell::new(Some(Box::new(Mixer::new(
            audio.clone(),
            state.clone(),
        )))));
        let output = Callback::new(&slot, first).open_output(device, format, &controls)?;
        Ok(Self {
            output,
            controls,
            state,
        })
    }
    pub fn select(&self, source: usize) {
        self.state.source.store(source, Relaxed);
    }
    pub fn update(&self, master_db: i32, muted: bool) -> Result<()> {
        self.controls.update(gain(master_db, muted), false);
        if self.output.status.failed.load(Relaxed) || self.controls.failed.load(Relaxed) {
            return Err(Diagnostic::StreamFailed.into());
        }
        Ok(())
    }
    pub fn position(&self) -> usize {
        self.state.position.load(Relaxed)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn switching_preserves_time_routes_channels_and_obeys_mute() -> Result<()> {
        let rate = 48000;
        let input: Vec<_> = crate::practice::loudness::reference(rate)
            .into_iter()
            .map(|x| [x, 0.])
            .collect();
        let other: Vec<_> = input.iter().map(|v| [0., v[0]]).collect();
        let audio = ListeningSet::new([&input, &other, &input], rate, false, false)?;
        let state = Arc::new(State::default());
        let mut mixer = Mixer::new(audio.clone(), state.clone());
        let ctl = Controls::default();
        ctl.update(gain(30, false), false);
        let mut play = |buf: &mut [f32]| mixer.play(buf, 4, Route { from: 2, to: 2 }, &ctl);
        let mut buf = [0.; 4 * 512];
        play(&mut buf);
        assert_eq!(&buf[1600..1604], &[0., 0., audio.sample(0, 400)[0], 0.]);
        state.source.store(1, Relaxed);
        play(&mut buf);
        assert_eq!(&buf[1600..1604], &[0., 0., 0., audio.sample(1, 912)[1]]);
        assert_eq!(state.position.load(Relaxed), 1024);
        ctl.update(gain(0, true), false);
        play(&mut buf);
        assert!(buf[4 * 240..].iter().all(|v| *v == 0.));
        play(&mut vec![0.; 4 * (audio.frames() - 1536 + 1)]);
        assert_eq!(state.position.load(Relaxed), 1);
        Ok(())
    }
}
