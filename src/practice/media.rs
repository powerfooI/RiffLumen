//! Inspect and decode backing files on a worker, never from a device callback.
use super::{Track, MAX_FRAMES};
use crate::Result;
use std::{fs::File, path::Path, time::Duration};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::CODEC_TYPE_AAC,
    errors::Error,
    formats::{FormatOptions, FormatReader},
    io::MediaSourceStream,
    probe::Hint,
};

fn open(path: &Path) -> Result<Box<dyn FormatReader>> {
    let stream = MediaSourceStream::new(Box::new(File::open(path)?), Default::default());
    let mut hint = Hint::new();
    if let Some(ext) = path.extension().and_then(|v| v.to_str()) {
        hint.with_extension(ext);
    }
    let options = FormatOptions {
        enable_gapless: true,
        ..Default::default()
    };
    Ok(symphonia::default::get_probe()
        .format(&hint, stream, &options, &Default::default())?
        .format)
}

/// Source properties for the library. Compressed formats can report an
/// estimated duration or omit it entirely until playback decodes the file.
#[derive(Debug)]
pub struct TrackInfo {
    pub duration: Option<Duration>,
    pub sample_rate: Option<u32>,
    pub channels: Option<usize>,
    pub bits_per_sample: Option<u32>,
}

impl TrackInfo {
    /// Read the same stream used by Track::load without decoding audio samples.
    pub fn read(path: &Path) -> Result<Self> {
        if path
            .extension()
            .is_some_and(|ext| ext.eq_ignore_ascii_case("wav"))
        {
            let wav = hound::WavReader::open(path)?;
            let spec = wav.spec();
            if spec.sample_rate == 0 {
                return Err("Invalid WAV sample rate".into());
            }
            return Ok(Self {
                duration: Some(Duration::from_secs_f64(
                    f64::from(wav.duration()) / f64::from(spec.sample_rate),
                )),
                sample_rate: Some(spec.sample_rate),
                channels: Some(usize::from(spec.channels)),
                bits_per_sample: Some(u32::from(spec.bits_per_sample)),
            });
        }

        let format = open(path)?;
        let params = &format.default_track().ok_or("No audio track")?.codec_params;
        // MP4 timestamps may use a different clock from the audio sample rate.
        let duration = params
            .n_frames
            .zip(params.time_base)
            .map(|(frames, base)| base.calc_time(frames).into());
        let mut sample_rate = params.sample_rate;
        let mut channels = params.channels.map(|c| c.count());
        // M4A can store the layout only in the AAC decoder configuration.
        if params.codec == CODEC_TYPE_AAC && channels.is_none() {
            if let Ok(decoder) = symphonia::default::get_codecs().make(params, &Default::default())
            {
                let spec = *decoder.last_decoded().spec();
                sample_rate = Some(spec.rate);
                channels = Some(spec.channels.count());
            }
        }
        Ok(Self {
            duration,
            sample_rate,
            channels,
            bits_per_sample: params.bits_per_sample,
        })
    }
}

pub(super) fn decode(path: &Path, reamp: bool) -> Result<Track> {
    let mut format = open(path)?;
    let track = format.default_track().ok_or("No audio track")?;
    let id = track.id;
    let mut decoder =
        symphonia::default::get_codecs().make(&track.codec_params, &Default::default())?;
    let mut samples = super::stream::Decoder::default();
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
            samples.push([x[0], x[channels - 1]])?;
        }
    }
    samples.finish(rate, reamp)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stereo_wav_length_counts_frames_not_samples() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("stereo.WAV");
        let mut wav = hound::WavWriter::create(
            &path,
            hound::WavSpec {
                channels: 2,
                sample_rate: 48000,
                bits_per_sample: 24,
                sample_format: hound::SampleFormat::Int,
            },
        )?;
        for _ in 0..48000 {
            wav.write_sample(0_i32)?;
        }
        wav.finalize()?;
        let info = TrackInfo::read(&path)?;
        assert_eq!(info.duration, Some(Duration::from_millis(500)));
        assert_eq!(info.sample_rate, Some(48000));
        assert_eq!(info.channels, Some(2));
        assert_eq!(info.bits_per_sample, Some(24));
        Ok(())
    }

    #[test]
    fn compressed_track_length_uses_the_stream_clock() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("silence.mp3");
        // MPEG-1 Layer III, 128 kbps at 48 kHz. Each frame spans 1152 samples.
        let mut frame = [0; 384];
        frame[..4].copy_from_slice(&[0xff, 0xfb, 0x94, 0]);
        std::fs::write(&path, frame.repeat(125))?;
        let info = TrackInfo::read(&path)?;
        assert_eq!(info.duration, Some(Duration::from_secs(3)));
        assert_eq!(info.sample_rate, Some(48000));
        assert_eq!(info.channels, Some(2));
        assert_eq!(info.bits_per_sample, None);
        Ok(())
    }
}
