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
    region: AtomicUsize,
}

struct Mixer {
    audio: ListeningSet,
    state: Arc<State>,
    weights: [f32; 3],
    from: [f32; 3],
    target: [f32; 3],
    ramp: usize,
    cursor: usize,
    region: usize,
    fade_out: usize,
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
            region: 0,
            fade_out: 0,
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
        let requested = self.state.region.load(Relaxed);
        let next = self.audio.region(requested);
        let mut range = self
            .audio
            .region(self.region)
            .unwrap_or(0..self.audio.frames());
        if requested != self.region && next.is_some() && self.fade_out == 0 {
            if self.cursor == 0 {
                self.region = requested;
                range = next.clone().unwrap_or(range);
            } else {
                self.fade_out = fade;
            }
        }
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
                    let sample = self.audio.sample(i, range.start + self.cursor);
                    frame[0] += sample[0] * self.weights[i];
                    frame[1] += sample[1] * self.weights[i];
                }
            }
            let len = range.len();
            let mut edge = self.cursor.min(len - 1 - self.cursor).min(fade) as f32 / fade as f32;
            if self.fade_out > 0 {
                self.fade_out -= 1;
                edge *= self.fade_out as f32 / fade as f32;
                if self.fade_out == 0 {
                    self.cursor = 0;
                    if let Some(ref next) = next {
                        self.region = requested;
                        range = next.clone();
                    }
                    continue; // destination is already silent
                }
            }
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
        Self::open_at(device, first, format, audio, (source, 0), master_db, muted)
    }
    /// Publish the initial source and loop before the very first callback.
    pub fn open_at(
        device: &Endpoint,
        first: usize,
        format: Format,
        audio: &ListeningSet,
        (source, region): (usize, usize),
        master_db: i32,
        muted: bool,
    ) -> Result<Self> {
        format.validate()?;
        if first >= device.channels
            || format.rate != audio.rate()
            || source >= audio.count()
            || audio.region(region).is_none()
        {
            return Err(Diagnostic::InvalidOutput.into());
        }
        let controls = Arc::new(Controls::default());
        controls.update(gain(master_db, muted), false);
        let state = Arc::new(State::default());
        state.source.store(source, Relaxed);
        state.region.store(region, Relaxed);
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
    /// Change the shared loop independently from the blind source selection.
    pub fn select_region(&self, region: usize) {
        self.state.region.store(region, Relaxed);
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

    #[test]
    fn pick_review_fades_before_seeking_and_switches_sources_in_sync() -> Result<()> {
        let rate = 48000;
        let mut dry = vec![[0.; 2]; 5 * rate];
        for i in 0..16 {
            let start = rate / 10 + i * rate * 3 / 10;
            for (j, x) in dry[start..start + rate / 5].iter_mut().enumerate() {
                *x = [(if i % 2 == 0 { 0.018 } else { 0.09 })
                    * (j as f32 * (0.02 + 0.004 * i as f32)).sin(); 2];
            }
        }
        let (_, audio) = crate::tone_match::review_reference(
            &crate::preset::Preset::empty("Picks"),
            Format {
                rate: rate as u32,
                size: 128,
            },
            crate::dsp::locks::Locks::default(),
            &dry,
            &dry,
        )?;
        let soft = audio.region(1).unwrap();
        let hard = audio.region(2).unwrap();
        let state = Arc::new(State::default());
        state.region.store(1, Relaxed);
        let mut mixer = Mixer::new(audio.clone(), state.clone());
        let ctl = Controls::default();
        ctl.update(1., false);
        let mut play = |n| {
            let mut buf = vec![0.; 2 * n];
            mixer.play(&mut buf, 2, Route { from: 0, to: 0 }, &ctl);
            buf
        };
        let a = play(1600);
        assert_eq!(a[3000], audio.sample(0, soft.start + 1500)[0]);
        state.region.store(2, Relaxed);
        play(128);
        let b = play(112);
        assert_eq!(&b[222..], &[0., 0.]);
        assert_eq!(state.position.load(Relaxed), 0);
        state.source.store(1, Relaxed);
        let c = play(1600);
        assert_eq!(c[3000], audio.sample(1, hard.start + 1500)[0]);
        play(hard.len() - 1600 + 8);
        assert_eq!(state.position.load(Relaxed), 8);
        Ok(())
    }
}
