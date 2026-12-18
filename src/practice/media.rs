//! Decode backing files on a worker, never from a device callback.
use super::{Track, MAX_FRAMES};
use crate::Result;
use std::{fs::File, path::Path};
use symphonia::core::{
    audio::SampleBuffer, errors::Error, formats::FormatOptions, io::MediaSourceStream, probe::Hint,
};

pub(super) fn decode(path: &Path, reamp: bool) -> Result<Track> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|v| v.to_str()) {
        hint.with_extension(ext);
    }
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    let mut format = symphonia::default::get_probe()
        .format(&hint, stream, &options, &Default::default())?
        .format;
    let track = format.default_track().ok_or("No audio track")?;
    let id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut samples = Vec::new();
    let mut rate = 0;
    let mut buffer = None;
    loop {
        let packet = match format.next_packet() {
            Err(Error::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => break,
            other => other?,
        };
        if packet.track_id() != id {
            continue;
        }
        let decoded = decoder.decode(&packet)?;
        let spec = *decoded.spec();
        let channels = spec.channels.count();
        if !matches!(channels, 1 | 2)
            || !(8000..=192000).contains(&spec.rate)
            || (rate != 0 && spec.rate != rate)
        {
            return Err("Expected mono/stereo track with constant sample rate".into());
        }
        rate = spec.rate;
        if samples.len() + decoded.frames() > MAX_FRAMES {
            return Err("Backing track too long".into());
        }
        let frames = decoded.frames();
        if frames == 0 {
            continue;
        }
        let buf =
            buffer.get_or_insert_with(|| SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
        if buf.capacity() < frames * channels {
            *buf = SampleBuffer::new(frames as u64, spec);
        }
        buf.copy_interleaved_ref(decoded);
        for x in buf.samples().chunks_exact(channels) {
            if x.iter().any(|v| !v.is_finite()) {
                return Err("Non-finite audio".into());
            }
            samples.push([x[0], x[channels - 1]]);
        }
    }
    if samples.is_empty() {
        return Err("No decodable audio".into());
    }
    Ok(Track::from_samples(samples, rate, reamp))
}
