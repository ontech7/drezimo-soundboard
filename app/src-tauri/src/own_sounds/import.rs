//! A sound from a file: music, a recording or a video's sound, decoded to the sounds' rate in stereo. Only its first
//! minutes are kept, as long as a recording can be.

use super::audio::Frame;
use super::recorder::{MAX_LENGTH, at_sounds_rate, stereo};
use symphonia::core::codecs::audio::AudioDecoderOptions;
use symphonia::core::errors::Error;
use symphonia::core::formats::probe::Hint;
use symphonia::core::formats::{FormatOptions, TrackType};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;

// Why a file cannot be imported, as the window words them
pub const UNSUPPORTED: &str = "unsupported";
pub const NO_AUDIO: &str = "noAudio";
pub const DAMAGED: &str = "damaged";
/// Nothing heard in it, for a file added straight as a sound
pub const SILENT: &str = "silent";

pub struct Decoded {
    pub frames: Vec<Frame>,
    /// Longer than a sound can be: only its start was kept
    pub cut_short: bool,
}

pub fn decode(source: Box<dyn MediaSource>, extension: Option<&str>) -> Result<Decoded, &'static str> {
    let stream = MediaSourceStream::new(source, Default::default());
    let mut hint = Hint::new();
    if let Some(extension) = extension {
        hint.with_extension(extension);
    }
    let mut format = symphonia::default::get_probe()
        .probe(&hint, stream, FormatOptions::default(), MetadataOptions::default())
        .map_err(|_| UNSUPPORTED)?;
    let track = format.default_track(TrackType::Audio).ok_or(NO_AUDIO)?;
    let track_id = track.id;
    let parameters = track
        .codec_params
        .as_ref()
        .and_then(|parameters| parameters.audio())
        .ok_or(NO_AUDIO)?;
    let mut decoder = symphonia::default::get_codecs()
        .make_audio_decoder(parameters, &AudioDecoderOptions::default())
        .map_err(|_| UNSUPPORTED)?;

    let mut kept: Vec<f32> = Vec::new();
    let mut shape: Option<(u32, usize)> = None;
    let mut buffer: Vec<f32> = Vec::new();
    let mut cut_short = false;
    loop {
        let packet = match format.next_packet() {
            Ok(Some(packet)) => packet,
            // The end, or a chained stream after it: what came first is the sound
            Ok(None) | Err(Error::ResetRequired) => break,
            // A file cut off before its end keeps what it has
            Err(_) if shape.is_some() => break,
            Err(_) => return Err(DAMAGED),
        };
        if packet.track_id != track_id {
            continue;
        }
        let decoded = match decoder.decode(&packet) {
            Ok(decoded) => decoded,
            Err(Error::DecodeError(_) | Error::IoError(_)) => continue,
            Err(_) => break,
        };
        let spec = decoded.spec();
        let (rate, channels) = *shape.get_or_insert((spec.rate(), spec.channels().count().max(1)));
        decoded.copy_to_vec_interleaved(&mut buffer);
        let kept_channels = channels.min(2);
        for frame in buffer.chunks_exact(channels) {
            match channels {
                1 => kept.push(frame[0]),
                _ => kept.extend(stereo(frame)),
            }
        }
        if kept.len() >= MAX_LENGTH.as_secs() as usize * rate as usize * kept_channels {
            cut_short = true;
            break;
        }
    }
    let (rate, channels) = shape.ok_or(NO_AUDIO)?;
    let frames = at_sounds_rate(&kept, rate, channels.min(2));
    if frames.is_empty() {
        return Err(NO_AUDIO);
    }
    Ok(Decoded { frames, cut_short })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::own_sounds::audio::{self, RATE};
    use std::io::Cursor;

    #[test]
    fn reads_a_wav_file_at_the_sounds_rate() {
        let tone: Vec<Frame> = (0..RATE / 2)
            .map(|index| {
                let sample = (index as f32 * 0.05).sin() * 0.5;
                [sample, -sample]
            })
            .collect();
        let decoded = decode(Box::new(Cursor::new(audio::wav(&tone))), Some("wav")).unwrap();
        assert!(!decoded.cut_short);
        assert!((decoded.frames.len() as i64 - tone.len() as i64).abs() < 64);
        let [left, right] = decoded.frames[1000];
        assert!((left + right).abs() < 0.01, "the channels stay apart");
    }

    #[test]
    fn says_what_it_cannot_read() {
        let text = Cursor::new(b"not a sound at all, only some words".to_vec());
        assert_eq!(decode(Box::new(text), None).err(), Some(UNSUPPORTED));
    }
}
