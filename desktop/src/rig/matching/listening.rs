use super::*;
use rifflumen::{audio::listening::Player, tone_match::ListeningSet, Diagnostic};
use std::hash::{BuildHasher, RandomState};

#[derive(Clone, Copy)]
pub enum ListenCommand {
    Panel,
    Toggle,
    Select(usize),
    Region(usize),
    Blind,
    Reveal,
}

pub struct Listening {
    pub audio: ListeningSet,
    pub open: bool,
    pub blind: bool,
    pub order: [usize; 3],
    pub selected: usize,
    pub region: usize,
    player: Option<Player>,
}

impl Listening {
    pub(super) fn new(audio: ListeningSet) -> Self {
        Self {
            audio,
            open: false,
            blind: false,
            order: [0, 1, 2],
            selected: 0,
            region: 0,
            player: None,
        }
    }
    pub fn playing(&self) -> bool {
        self.player.is_some()
    }
    pub fn position(&self) -> usize {
        self.player.as_ref().map_or(0, Player::position)
    }
    pub fn stop(&mut self) {
        self.player = None;
    }
    fn shuffle(&mut self) {
        self.stop();
        self.selected = 0;
        self.blind = true;
        let rng = RandomState::new();
        for i in (1..self.audio.count()).rev() {
            self.order.swap(i, rng.hash_one(i) as usize % (i + 1));
        }
    }
}

impl Rig {
    pub fn listening(&self) -> Option<&Listening> {
        self.match_report()?;
        self.matching.listening.as_ref()
    }

    pub(in crate::rig) fn poll_listening(&mut self) -> Result<bool> {
        if !self
            .matching
            .listening
            .as_ref()
            .is_some_and(Listening::playing)
        {
            return Ok(false);
        }
        if self.match_report().is_none() || self.session.has_audio_output() {
            self.matching.clear_review();
            return Ok(true);
        }
        let l = self.matching.listening.as_mut().unwrap();
        if let Some(player) = &l.player {
            if let Err(e) = player.update(self.session.master_db(), self.session.muted()) {
                l.stop();
                return Err(e);
            }
        }
        Ok(true)
    }

    pub(in crate::rig) fn review_action(&mut self, command: ListenCommand) -> Result<()> {
        use ListenCommand::*;
        if self.match_report().is_none() || self.loading() {
            return Ok(());
        }
        let Some(l) = &mut self.matching.listening else {
            return Ok(());
        };
        match command {
            Panel => {
                l.stop();
                l.open = !l.open;
                l.blind = false;
                l.order = [0, 1, 2];
                l.selected = 0;
                l.region = 0;
            }
            _ if !l.open => (),
            Blind => l.shuffle(),
            Reveal => l.blind = false,
            Region(index) => {
                if l.audio.region(index).is_some() {
                    l.region = index;
                    if let Some(p) = &l.player {
                        p.select_region(index);
                    }
                }
            }
            Select(index) => {
                if index < l.audio.count() {
                    l.selected = index;
                    if let Some(p) = &l.player {
                        p.select(l.order[index]);
                    }
                }
            }
            Toggle if l.playing() => l.stop(),
            Toggle => {
                let s = &self.session;
                if s.has_audio_output() || s.transport().decoding() {
                    return Err(self
                        .text("Stop monitoring and playback first", "请先停止监听和回放")
                        .into());
                }
                let out = s.output();
                let device = s
                    .outputs()
                    .get(out.index)
                    .filter(|_| !out.pending())
                    .ok_or(Diagnostic::InvalidOutput)?;
                let player = Player::open_at(
                    device,
                    out.channel,
                    s.format(),
                    &l.audio,
                    (l.order[l.selected], l.region),
                    s.master_db(),
                    s.muted(),
                )?;
                l.player = Some(player);
            }
        }
        Ok(())
    }
}
