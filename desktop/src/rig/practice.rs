//! Practice commands share the transport, independent of the selected pedal.
use super::*;
use rifflumen::session::{Playback, PracticeControl};
use std::path::Path;

#[derive(Clone, Copy)]
pub enum Jam {
    Click,
    Tap,
    Set(PracticeControl, i16),
    Play(Playback),
    Seek(f32),
    Repeat,
    Record,
    Reamp,
}

impl Jam {
    pub fn key(key: &str) -> Option<Self> {
        use Playback::*;
        Some(match key {
            "k" => Self::Click,
            "h" => Self::Tap,
            "o" => Self::Repeat,
            "y" => Self::Reamp,
            "enter" => Self::Play(Toggle),
            "a" => Self::Play(MarkStart),
            "b" => Self::Play(MarkEnd),
            "c" => Self::Play(ClearRegion),
            "left" | "[" => Self::Play(SeekBy(-5.)),
            "right" | "]" => Self::Play(SeekBy(5.)),
            _ => return None,
        })
    }
}

impl Rig {
    pub fn recording(&self) -> bool {
        self.session.monitor_status().is_some_and(|p| p.recording)
    }

    pub fn playing(&self) -> bool {
        self.session.is_playing()
    }

    pub fn practice_home(&self) -> PathBuf {
        self.home.clone()
    }

    pub fn load_audio(&mut self, path: &Path, reamp: bool) -> Result<()> {
        if self.needs_recovery() || self.loading() || self.audition.is_some() {
            return Ok(());
        }
        if self.recording() && (reamp || path.starts_with(self.home.join("takes"))) {
            return Err(rifflumen::Diagnostic::RecordingActive.into());
        }
        if path.starts_with(self.home.join("takes"))
            && rifflumen::practice::record::recovery::pending(path)
        {
            return Err(self
                .text(
                    "Recover this recording before playback.",
                    "请先恢复这条中断的录音。",
                )
                .into());
        }
        self.remember_practice(true)?;
        self.stop_sample()?;
        self.session.load_track(path.to_owned(), reamp)?;
        if self.page != Page::Compare || !reamp {
            self.set_page(Page::Practice);
        }
        self.message.clear();
        Ok(())
    }

    pub fn set_tempo(&mut self, text: &str) -> Result<()> {
        let tempo = PracticeControl::Tempo;
        let value = text
            .trim()
            .parse::<i16>()
            .ok()
            .filter(|n| tempo.range().contains(n))
            .ok_or(self.text(
                "Enter a whole number from 30 to 300.",
                "请输入 30 到 300 之间的整数。",
            ))?;
        self.act(Action::PracticeCommand(Jam::Set(tempo, value)))
    }

    pub(super) fn jam(&mut self, cmd: Jam) -> Result<()> {
        use Jam::*;
        if matches!(
            cmd,
            Play(
                Playback::MarkStart
                    | Playback::MarkEnd
                    | Playback::ClearRegion
                    | Playback::SeekBy(_)
            ) | Set(PracticeControl::Speed, _)
                | Seek(_)
                | Repeat
                | Record
                | Reamp
        ) {
            self.hub.ladder = None;
        }
        let session = &mut self.session;
        match cmd {
            Click => session.toggle_metronome(),
            Tap => session.tap_tempo(Instant::now()),
            Set(control, v) => session.set_practice(control, v),
            Play(Playback::MarkEnd)
                if session.transport().audio().is_some()
                    && session.playback_position() <= session.transport().region().0 =>
            {
                return Err(self
                    .text("Place B after A.", "请将 B 点放在 A 点之后。")
                    .into())
            }
            Play(p) => session.playback(p)?,
            Seek(seconds) => session.cue(seconds)?,
            Repeat => session.toggle_repeat(),
            Record => {
                if let Some(seconds) = session
                    .toggle_layered_recording(&self.home.join("takes"), self.hub.prefs.layers)?
                {
                    self.message = format!(
                        "{}  |  {seconds:.1} s",
                        if self.hub.prefs.layers {
                            self.text("Saved four tracks", "已保存四轨")
                        } else {
                            self.text("Saved dry and wet takes", "已保存干声与湿声")
                        }
                    );
                } else {
                    self.register_take()?;
                }
            }
            Reamp => session.reamp_last_take()?,
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn practice_arrows_and_brackets_jump_five_seconds() {
        for (key, expected) in [("left", -5.), ("[", -5.), ("right", 5.), ("]", 5.)] {
            assert!(
                matches!(Jam::key(key),Some(Jam::Play(Playback::SeekBy(delta))) if delta == expected)
            );
        }
    }
}
