//! Pending device choices stay separate from the route owned by live callbacks.
use super::Session;
use crate::{audio::Endpoint, Diagnostic, Result};
use std::time::{Duration, Instant};

// Ampero II Stomp USB inputs 7/8 carry the dry L/R jacks (manual pp. 61–63).
pub fn is_stomp(name: &str, channels: usize) -> bool {
    channels >= 8 && name.to_ascii_lowercase().contains("ampero ii stomp")
}

pub fn default_channel(input: Option<&Endpoint>) -> usize {
    if input.is_some_and(|d| is_stomp(&d.name, d.channels)) {
        6
    } else {
        0
    }
}

// During rapid key presses, show each selection but open only the last device.
// Keep the working selection around until the new stream is ready.
pub struct Selection {
    pub index: usize,
    pub channel: usize,
    pending: Option<(usize, usize, Instant)>,
}

impl Selection {
    pub(super) fn new(index: usize, channel: usize) -> Self {
        Self {
            index,
            channel,
            pending: None,
        }
    }

    fn select(&mut self, index: usize, channel: usize, live: bool) {
        if self.index == index {
            self.channel = channel;
            return;
        }
        if live {
            let (old, original, _) =
                self.pending
                    .unwrap_or((self.index, self.channel, Instant::now()));
            if index == old {
                *self = Self::new(old, original);
                return;
            }
            self.pending = Some((old, original, Instant::now() + Duration::from_millis(180)));
        }
        self.index = index;
        self.channel = channel;
    }

    pub(super) fn finish_pending(&mut self) {
        self.pending = None;
    }

    pub fn pending(&self) -> bool {
        self.pending.is_some()
    }
    /// Only persist routes whose handoff completed successfully.
    pub fn committed(&self) -> (usize, usize) {
        self.pending
            .map_or((self.index, self.channel), |(i, ch, _)| (i, ch))
    }
    fn active_channel(&self) -> usize {
        self.pending.map_or(self.channel, |(_, channel, _)| channel)
    }

    pub(super) fn apply(&mut self, switch: impl FnOnce(usize, usize) -> Result<()>) -> Result<()> {
        if let Some((old, channel, deadline)) = self.pending {
            if Instant::now() >= deadline {
                self.pending = None;
                if let Err(e) = switch(self.index, self.channel) {
                    *self = Self::new(old, channel);
                    return Err(e);
                }
            }
        }
        Ok(())
    }
}

// Match identity before checking capability. Duplicate IDs remain ambiguous
// even when only one endpoint advertises the requested format.
fn locate<'a>(
    id: &str,
    channel: usize,
    input: bool,
    devices: impl Iterator<Item = (Option<&'a str>, usize, bool)>,
) -> Option<Selection> {
    let mut matches = devices
        .enumerate()
        .filter(|(_, (key, _, _))| *key == Some(id));
    let (index, (_, channels, compatible)) = matches.next()?;
    let count = if input {
        channels
    } else {
        channels.div_ceil(2)
    };
    (matches.next().is_none() && compatible && channel < count)
        .then(|| Selection::new(index, channel))
}

impl Session {
    /// Manual refresh may expose incompatible devices for format editing.
    /// Automatic recovery commits only a complete, compatible route.
    pub fn refresh_devices(&mut self, require_same: bool) -> Result<bool> {
        self.rescan(require_same, true)
    }

    /// An interrupted file preview needs only its original output. A missing
    /// input is left unselected, never replaced with the system microphone.
    pub fn recover_preview_output(&mut self) -> Result<bool> {
        self.rescan(true, false)
    }

    fn rescan(&mut self, require_same: bool, monitor: bool) -> Result<bool> {
        if self.has_audio_output() {
            return Err("Stop audio before rescanning".into());
        }
        let (inputs, outputs) = crate::audio::devices()?;
        let resolve = |old: &[Endpoint], sel: &Selection, new: &[Endpoint], input: bool| {
            let (index, ch) = sel.committed();
            let id = old.get(index)?.hardware_id()?;
            locate(
                id,
                ch,
                input,
                new.iter().map(|d| {
                    let compatible = !require_same
                        || (input && !monitor)
                        || (d.discovered_rate == self.format.rate
                            && d.supports(self.format) != Some(false));
                    (d.hardware_id(), d.channels, compatible)
                }),
            )
        };
        let i = resolve(&self.inputs, &self.input, &inputs, true);
        let o = resolve(&self.outputs, &self.output, &outputs, false);
        let same = (!monitor || i.is_some()) && o.is_some();
        if require_same && !same {
            return Ok(false);
        }
        self.input = i.unwrap_or_else(|| Selection::new(inputs.len(), 0));
        self.output = o.unwrap_or_else(|| Selection::new(outputs.len(), 0));
        self.inputs = inputs;
        self.outputs = outputs;
        Ok(same)
    }

    pub fn inputs(&self) -> &[Endpoint] {
        &self.inputs
    }
    pub fn outputs(&self) -> &[Endpoint] {
        &self.outputs
    }
    pub fn input(&self) -> &Selection {
        &self.input
    }
    pub fn output(&self) -> &Selection {
        &self.output
    }

    /// Indices are zero-based. None selects the device default on a device
    /// change and preserves a manually selected channel on the same device.
    pub fn select_input(&mut self, index: usize, channel: Option<usize>) -> Result<()> {
        let device = self.inputs.get(index).ok_or(Diagnostic::InvalidInput)?;
        let channel = channel.unwrap_or_else(|| {
            if index == self.input.index {
                self.input.channel
            } else {
                default_channel(Some(device))
            }
        });
        if channel >= device.channels {
            return Err(Diagnostic::InvalidInput.into());
        }
        self.input.select(index, channel, self.monitor.is_some());
        self.publish_channels();
        Ok(())
    }

    /// Output indices count stereo pairs, including an odd final mono channel.
    pub fn select_output(&mut self, index: usize, pair: Option<usize>) -> Result<()> {
        let device = self.outputs.get(index).ok_or(Diagnostic::InvalidOutput)?;
        let pair = pair.unwrap_or(if index == self.output.index {
            self.output.channel
        } else {
            0
        });
        if pair >= device.channels.div_ceil(2) {
            return Err(Diagnostic::InvalidOutput.into());
        }
        self.output.select(index, pair, self.has_audio_output());
        self.publish_channels();
        Ok(())
    }

    fn publish_channels(&self) {
        if let Some(m) = &self.monitor {
            m.set_channels(
                self.input.active_channel(),
                self.output.active_channel() * 2,
            );
        } else if let Some(preview) = &self.preview {
            preview.set_channel(self.output.active_channel() * 2);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn recovery_requires_unique_id_valid_channels_and_compatible_format() {
        let a = (Some("a"), 8, true);
        let b = (Some("b"), 3, true);
        let found = locate("a", 6, true, [b, a].into_iter()).unwrap();
        assert_eq!(found.committed(), (1, 6));
        assert!(locate("a", 6, true, [b].into_iter()).is_none());
        assert!(locate("a", 6, true, [a, a].into_iter()).is_none());
        assert!(locate("a", 6, true, [(a.0, 2, true)].into_iter()).is_none());
        assert!(locate("a", 6, true, [(a.0, 8, false)].into_iter()).is_none());
        assert!(locate("b", 1, false, [b].into_iter()).is_some());
        assert!(locate("b", 2, false, [b].into_iter()).is_none());
    }
    #[test]
    fn rapid_device_changes_skip_intermediate_devices_and_keep_live_channel() {
        let mut input = Selection::new(0, 7);
        input.select(1, 0, true);
        input.select(2, 6, true);
        input.select(2, 3, true);
        assert_eq!(input.active_channel(), 7);
        input.pending.as_mut().unwrap().2 = Instant::now();
        let mut switched = None;
        input
            .apply(|i, ch| {
                switched = Some((i, ch));
                Ok(())
            })
            .unwrap();
        assert_eq!(switched, Some((2, 3)));
        assert_eq!(input.active_channel(), 3);
        input.select(1, 0, true);
        input.select(2, 6, true);
        assert!(input.pending.is_none());
        assert_eq!(input.channel, 3);
    }

    #[test]
    fn pending_route_is_not_restored_as_a_successful_selection() {
        let mut route = Selection::new(2, 3);
        route.select(5, 0, true);
        assert_eq!(route.committed(), (2, 3));
        route.pending.as_mut().unwrap().2 = Instant::now();
        route.apply(|_, _| Ok(())).unwrap();
        assert_eq!(route.committed(), (5, 0));
    }

    #[test]
    fn failed_device_switch_restores_selection_and_channel() {
        let mut output = Selection::new(1, 2);
        output.select(0, 0, true);
        output.pending.as_mut().unwrap().2 = Instant::now();
        assert!(output.apply(|_, _| Err("offline".into())).is_err());
        assert!(output.pending.is_none());
        assert_eq!((output.index, output.channel), (1, 2));
    }
}
