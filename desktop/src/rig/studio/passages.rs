//! Three independent passages per backing file. An empty slot stores the
//! current loop. A filled slot cues it without starting the audio device.
use super::*;
use rifflumen::session::PracticeControl;

#[derive(Clone, Copy, Serialize, Deserialize, PartialEq, Debug)]
pub struct Passage {
    pub region: (f32, f32),
    pub speed: u8,
    pub pitch: i8,
}

impl Rig {
    pub(super) fn backing(&self) -> Option<&Path> {
        let t = self.session.transport();
        t.path()
            .filter(|path| !t.reamp() && !path.starts_with(self.home.join("takes")))
    }
    pub fn passages(&self) -> [Option<Passage>; 3] {
        self.backing()
            .and_then(|p| self.hub.prefs.passages.get(p))
            .copied()
            .unwrap_or_default()
    }
    pub fn current_passage(&self) -> Option<Passage> {
        self.backing()?;
        let t = self.session.transport();
        let (a, b) = t.region();
        (b > a && b <= t.duration() && !t.decoding()).then_some(Passage {
            region: (a, b),
            speed: t.mix().speed,
            pitch: t.semitones(),
        })
    }
    pub(super) fn passage(&mut self, index: usize, remove: bool) -> Result<()> {
        let t = self.session.transport();
        if self.page != Page::Practice || self.recording() || t.decoding() || index >= 3 {
            return Err(self
                .text(
                    "Pause recording or loading first.",
                    "请先结束录音或等待载入完成。",
                )
                .into());
        }
        let path = self
            .backing()
            .ok_or("Load a backing track first")?
            .to_owned();
        let mut slots = self.passages();
        if remove {
            slots[index] = None;
        } else if let Some(p) = slots[index] {
            let (a, b) = p.region;
            if b <= a
                || b > t.duration()
                || !(25..=200).contains(&p.speed)
                || !(-12..=12).contains(&p.pitch)
            {
                return Err(self
                    .text(
                        "This passage no longer fits the track.",
                        "此片段与当前伴奏不匹配。",
                    )
                    .into());
            }
            self.session.set_region(a, b)?;
            self.session.cue(a)?;
            self.session
                .set_practice(PracticeControl::Speed, p.speed.into());
            self.session
                .set_practice(PracticeControl::Pitch, p.pitch.into());
            self.hub.ladder = None;
            return Ok(());
        } else {
            slots[index] = Some(
                self.current_passage()
                    .ok_or(self.text("Set A and B first.", "请先标记 A 和 B。"))?,
            );
        }
        self.save_studio(move |prefs| {
            if slots.iter().all(Option::is_none) {
                prefs.passages.remove(&path);
            } else {
                prefs.passages.insert(path, slots);
            }
        })
    }

    pub fn can_accelerate(&self) -> bool {
        self.page == Page::Practice
            && !self.recording()
            && self.session.transport().mix().repeat
            && self
                .current_passage()
                .is_some_and(|p| p.speed < 100 && p.region.1 - p.region.0 >= 0.5)
    }
    pub(super) fn toggle_ladder(&mut self) -> Result<()> {
        if self.hub.ladder.take().is_none() && self.can_accelerate() {
            let a = self.session.transport().region().0;
            self.session.cue(a)?;
            self.hub.ladder = Some(self.session.loop_passes());
        }
        Ok(())
    }
    pub fn poll_ladder(&mut self) -> bool {
        let Some(start) = self.hub.ladder else {
            return false;
        };
        if !self.can_accelerate() {
            self.hub.ladder = None;
            return true;
        }
        let now = self.session.loop_passes();
        if now < start {
            self.hub.ladder = Some(now);
            return true;
        }
        if now - start < 3 {
            return false;
        }
        let speed = (self.session.transport().mix().speed + 5).min(100);
        self.session
            .set_practice(PracticeControl::Speed, speed.into());
        self.hub.ladder = (speed < 100).then_some(now);
        true
    }
}
