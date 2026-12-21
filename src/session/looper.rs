//! Looper policy and file operations live on the session control thread.
use super::Session;
use crate::{
    practice::looper::{Action, Mode, Status},
    Diagnostic, Result,
};
use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Clone, Copy)]
pub enum LoopControl {
    Wet,
    Quantize,
    Reverse,
    HalfSpeed,
    Drums,
}

impl Session {
    pub fn loop_status(&self) -> Status {
        self.monitor
            .as_ref()
            .map(|m| m.practice.looper.status())
            .unwrap_or_default()
    }

    pub fn set_drums(&mut self, pattern: u8) {
        self.transport.drums = pattern.min(3);
        self.sync_practice();
    }

    pub fn toggle_loop_control(&mut self, control: LoopControl) -> Result<()> {
        use LoopControl::*;
        let state = self.loop_status();
        let t = &mut self.transport;
        let o = &mut t.loop_options;
        match control {
            Wet if state.mode != Mode::Empty => return Err(Diagnostic::LoopNotEmpty.into()),
            Wet => o.wet = !o.wet,
            Quantize => o.quantize = !o.quantize,
            Reverse => o.reverse = !o.reverse,
            HalfSpeed => o.half = !o.half,
            Drums => t.drums = (t.drums + 1) % 4,
        }
        self.sync_practice();
        Ok(())
    }

    pub fn loop_action(&mut self, action: Action) -> Result<()> {
        let looper = &mut self
            .monitor
            .as_mut()
            .ok_or(Diagnostic::MonitorRequired)?
            .practice
            .looper;
        let options = self.transport.loop_options;
        if action == Action::Record
            && looper.status().mode == Mode::Playing
            && (options.half || options.reverse)
        {
            return Err(Diagnostic::LoopDirection.into());
        }
        looper.request(action)
    }

    pub fn export_loop(&mut self, folder: &Path) -> Result<PathBuf> {
        let state = self.loop_status();
        if state.mode != Mode::Stopped {
            return Err(Diagnostic::LoopNotStopped.into());
        }
        let m = self.monitor.as_mut().ok_or(Diagnostic::MonitorRequired)?;
        std::fs::create_dir_all(folder)?;
        let now = SystemTime::now().duration_since(UNIX_EPOCH)?.as_millis();
        let tap = if state.wet { "wet" } else { "dry" };
        let path = folder.join(format!("{now}-loop-{tap}.wav"));
        m.practice.looper.export(&path)?;
        Ok(path)
    }
}
