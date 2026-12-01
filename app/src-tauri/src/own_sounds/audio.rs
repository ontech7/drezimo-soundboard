//! The own sounds' audio: stereo frames at 48 kHz, kept as 16-bit WAV files, cut, faded at the edges and evened out.

use std::f64::consts::PI;

pub const RATE: u32 = 48_000;
/// Each side of a sample, for the resampling filter: the longer, the cleaner and the slower
const TAPS: f64 = 16.0;
/// Long enough not to hear the cut, short enough not to hear the fade
const FADE_SECONDS: f32 = 0.012;
/// Where "even volume" brings a sound, as the mean level of its loud parts
const EVEN_LEVEL: f32 = 0.16;
/// Below this a stretch is silence, left out of the mean level
const SILENCE: f32 = 0.003;
/// The highest a peak goes once evened out: 1 dB under full scale
const PEAK_LIMIT: f32 = 0.89;
/// Quiet recordings are not lifted past this, so as not to lift the room's noise with them
const MAX_LIFT: f32 = 16.0;

/// A stretch quieter than this, or than this much of the loudest, is silence to trim
const TRIM_FLOOR: f32 = 0.01;
const TRIM_SHARE: f32 = 0.05;
/// Kept around what is heard when trimming: a breath before, a tail after
const TRIM_BEFORE: f32 = 0.12;
const TRIM_AFTER: f32 = 0.25;

pub type Frame = [f32; 2];

/// Which part of a recording a sound is, and how it is touched up
#[derive(Clone, Copy, Debug, PartialEq, serde::Deserialize, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cut {
    /// In seconds from the recording's start
    pub start: f32,
    pub end: f32,
    /// A short fade at both ends, so the cut makes no click
    pub fade: bool,
    /// Brought to the level of the other sounds
    pub even: bool,
}

pub fn seconds(frames: &[Frame]) -> f32 {
    frames.len() as f32 / RATE as f32
}

/// The cut part, touched up as asked
pub fn render(frames: &[Frame], cut: &Cut) -> Vec<Frame> {
    let at = |seconds: f32| ((seconds.max(0.0) * RATE as f32).round() as usize).min(frames.len());
    let (start, end) = (at(cut.start), at(cut.end));
    let mut sound = frames[start.min(end)..end].to_vec();
    if cut.even {
        let gain = even_gain(&sound);
        for frame in &mut sound {
            *frame = frame.map(|sample| sample * gain);
        }
    }
    if cut.fade {
        fade(&mut sound);
    }
    sound
}

/// Raised-cosine ramps at both ends, each at most a third of the sound
fn fade(sound: &mut [Frame]) {
    let length = ((FADE_SECONDS * RATE as f32) as usize).min(sound.len() / 3);
    for i in 0..length {
        let gain = (0.5 - 0.5 * (PI * i as f64 / length as f64).cos()) as f32;
        let last = sound.len() - 1 - i;
        sound[i] = sound[i].map(|sample| sample * gain);
        sound[last] = sound[last].map(|sample| sample * gain);
    }
}

/// The gain that brings the mean level of the sound's loud stretches to `EVEN_LEVEL`, as far as its peaks allow
fn even_gain(sound: &[Frame]) -> f32 {
    let block = (RATE / 20) as usize;
    let levels: Vec<f32> = sound
        .chunks(block)
        .map(|chunk| {
            let power: f32 = chunk
                .iter()
                .map(|[left, right]| (left * left + right * right) / 2.0)
                .sum();
            (power / chunk.len() as f32).sqrt()
        })
        .filter(|level| *level > SILENCE)
        .collect();
    if levels.is_empty() {
        return 1.0;
    }
    // The quieter tail of a sound, as a word's breath, does not lower the mean of what is heard
    let loudest = levels.iter().copied().fold(0.0, f32::max);
    let heard: Vec<f32> = levels.into_iter().filter(|level| *level > loudest / 10.0).collect();
    let mean = (heard.iter().map(|level| level * level).sum::<f32>() / heard.len() as f32).sqrt();
    let peak = sound
        .iter()
        .flat_map(|frame| frame.iter())
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    (EVEN_LEVEL / mean).min(PEAK_LIMIT / peak).min(MAX_LIFT)
}

/// Where the sound is heard, in seconds, the silence before and after left out; None when it is all silence
pub fn loud_span(frames: &[Frame]) -> Option<(f32, f32)> {
    let block = (RATE / 100) as usize;
    let peaks: Vec<f32> = frames
        .chunks(block)
        .map(|chunk| {
            chunk
                .iter()
                .flatten()
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()))
        })
        .collect();
    let loudest = peaks.iter().copied().fold(0.0, f32::max);
    if loudest < TRIM_FLOOR {
        return None;
    }
    let threshold = TRIM_FLOOR.max(loudest * TRIM_SHARE);
    let first = peaks.iter().position(|peak| *peak >= threshold)?;
    let last = peaks.iter().rposition(|peak| *peak >= threshold)?;
    let at = |index: usize| (index * block) as f32 / RATE as f32;
    let length = seconds(frames);
    Some((
        (at(first) - TRIM_BEFORE).max(0.0),
        (at(last + 1) + TRIM_AFTER).min(length),
    ))
}

/// The loudest moment in each of `count` stretches, 0 to 255
pub fn peaks(frames: &[Frame], count: usize) -> Vec<u8> {
    if frames.is_empty() || count == 0 {
        return Vec::new();
    }
    (0..count)
        .map(|i| {
            let from = i * frames.len() / count;
            let to = ((i + 1) * frames.len() / count).max(from + 1).min(frames.len());
            let peak = frames[from..to]
                .iter()
                .flat_map(|frame| frame.iter())
                .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
            (peak.min(1.0) * 255.0).round() as u8
        })
        .collect()
}

/// One channel from `from` samples a second to `to`, through a windowed-sinc filter
pub fn resample(input: &[f32], from: u32, to: u32) -> Vec<f32> {
    if from == to || input.is_empty() {
        return input.to_vec();
    }
    let ratio = f64::from(to) / f64::from(from);
    // Below both Nyquist frequencies, a little under to leave the filter room
    let cutoff = ratio.min(1.0) * 0.95;
    let half = (TAPS / cutoff).ceil() as i64;
    let length = (input.len() as f64 * ratio).round() as usize;
    let last = input.len() as i64 - 1;
    // Output sample i sits at i * from / to in the input: where it falls between two input samples, and so its filter,
    // comes back every `period` samples (160 from 44.1 kHz), worked out once each
    let common = gcd(from, to);
    let (step, period) = (u64::from(from / common), u64::from(to / common));
    let width = 2 * half as usize;
    let filters: Vec<f64> = (0..period.min(length as u64))
        .flat_map(|i| {
            let fraction = (i * step % period) as f64 / period as f64;
            (1 - half..=half).map(move |offset| {
                let distance = fraction - offset as f64;
                cutoff * sinc(cutoff * distance) * blackman(distance / half as f64)
            })
        })
        .collect();
    (0..length as u64)
        .map(|i| {
            let centre = (i * step / period) as i64;
            let filter = &filters[(i % period) as usize * width..][..width];
            let (first, end) = ((centre - half + 1).max(0), (centre + half).min(last));
            let sum: f64 = input[first as usize..=end as usize]
                .iter()
                .zip(&filter[(first - centre + half - 1) as usize..])
                .map(|(sample, tap)| f64::from(*sample) * tap)
                .sum();
            sum as f32
        })
        .collect()
}

fn gcd(a: u32, b: u32) -> u32 {
    if b == 0 { a } else { gcd(b, a % b) }
}

fn sinc(x: f64) -> f64 {
    if x.abs() < 1e-9 { 1.0 } else { (PI * x).sin() / (PI * x) }
}

/// The Blackman window over -1 to 1
fn blackman(t: f64) -> f64 {
    if t.abs() >= 1.0 {
        return 0.0;
    }
    0.42 + 0.5 * (PI * t).cos() + 0.08 * (2.0 * PI * t).cos()
}

/// A 16-bit stereo WAV file at `RATE`
pub fn wav(frames: &[Frame]) -> Vec<u8> {
    let data = (frames.len() * 4) as u32;
    let mut bytes = Vec::with_capacity(44 + data as usize);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16u32.to_le_bytes());
    // PCM, two channels
    bytes.extend_from_slice(&1u16.to_le_bytes());
    bytes.extend_from_slice(&2u16.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * 4).to_le_bytes());
    bytes.extend_from_slice(&4u16.to_le_bytes());
    bytes.extend_from_slice(&16u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for frame in frames {
        for sample in frame {
            let value = (sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)).round() as i16;
            bytes.extend_from_slice(&value.to_le_bytes());
        }
    }
    bytes
}

/// Reads a file `wav` wrote
pub fn read_wav(bytes: &[u8]) -> Result<Vec<Frame>, String> {
    if bytes.len() < 12 || &bytes[..4] != b"RIFF" || &bytes[8..12] != b"WAVE" {
        return Err("not a WAV file".into());
    }
    let mut at = 12;
    let mut format_ok = false;
    while at + 8 <= bytes.len() {
        let id = &bytes[at..at + 4];
        let size = u32::from_le_bytes(bytes[at + 4..at + 8].try_into().unwrap()) as usize;
        let body = &bytes[at + 8..(at + 8 + size).min(bytes.len())];
        if id == b"fmt " && body.len() >= 16 {
            let number = |from: usize| u16::from_le_bytes([body[from], body[from + 1]]);
            let rate = u32::from_le_bytes(body[4..8].try_into().unwrap());
            format_ok = number(0) == 1 && number(2) == 2 && rate == RATE && number(14) == 16;
        }
        if id == b"data" {
            if !format_ok {
                return Err("not a 16-bit stereo WAV file at 48 kHz".into());
            }
            let sample = |chunk: &[u8]| f32::from(i16::from_le_bytes([chunk[0], chunk[1]])) / f32::from(i16::MAX);
            return Ok(body
                .as_chunks::<4>()
                .0
                .iter()
                .map(|frame| [sample(&frame[..2]), sample(&frame[2..])])
                .collect());
        }
        // Chunks are padded to an even length
        at += 8 + size + size % 2;
    }
    Err("no audio in the WAV file".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tone(frequency: f64, rate: u32, seconds: f64, level: f32) -> Vec<f32> {
        (0..(f64::from(rate) * seconds) as usize)
            .map(|i| level * (2.0 * PI * frequency * i as f64 / f64::from(rate)).sin() as f32)
            .collect()
    }

    fn stereo(samples: &[f32]) -> Vec<Frame> {
        samples.iter().map(|sample| [*sample, *sample]).collect()
    }

    /// Zero crossings a second, about twice the frequency
    fn crossings(samples: &[f32], rate: u32) -> f64 {
        let count = samples
            .windows(2)
            .filter(|pair| (pair[0] < 0.0) != (pair[1] < 0.0))
            .count();
        count as f64 * f64::from(rate) / samples.len() as f64
    }

    #[test]
    fn writes_and_reads_its_own_files() {
        let frames = vec![[0.0, 1.0], [-1.0, 0.5], [0.25, -0.25]];
        let read = read_wav(&wav(&frames)).unwrap();
        assert_eq!(read.len(), 3);
        for (read, written) in read.iter().flatten().zip(frames.iter().flatten()) {
            assert!((read - written).abs() < 1e-4, "{read} for {written}");
        }
        assert!(read_wav(b"RIFF....WAVEjunk").is_err());
        assert!(read_wav(b"nothing").is_err());
    }

    #[test]
    fn resampling_keeps_the_pitch_and_the_length() {
        let input = tone(1000.0, 44_100, 1.0, 0.5);
        let output = resample(&input, 44_100, RATE);
        assert_eq!(output.len(), 48_000);
        let heard = crossings(&output[1000..47_000], RATE);
        assert!((heard - 2000.0).abs() < 10.0, "{heard} crossings a second");
        let peak = output[1000..47_000]
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!((peak - 0.5).abs() < 0.02, "peak {peak}");
        assert_eq!(resample(&input, 44_100, 44_100), input);
    }

    /// The filter worked out again for each sample, as before it was kept
    fn resample_each(input: &[f32], from: u32, to: u32) -> Vec<f32> {
        let ratio = f64::from(to) / f64::from(from);
        let cutoff = ratio.min(1.0) * 0.95;
        let half = (TAPS / cutoff).ceil() as i64;
        let length = (input.len() as f64 * ratio).round() as usize;
        let last = input.len() as i64 - 1;
        (0..length)
            .map(|i| {
                let position = i as f64 / ratio;
                let centre = position.floor() as i64;
                let mut sum = 0.0;
                for k in (centre - half + 1).max(0)..=(centre + half).min(last) {
                    let distance = position - k as f64;
                    sum += f64::from(input[k as usize])
                        * cutoff
                        * sinc(cutoff * distance)
                        * blackman(distance / half as f64);
                }
                sum as f32
            })
            .collect()
    }

    /// Every frequency at once, the same each time
    fn noise(count: usize) -> Vec<f32> {
        let mut seed = 1u32;
        (0..count)
            .map(|_| {
                seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
                (seed >> 8) as f32 / (1u32 << 23) as f32 - 1.0
            })
            .collect()
    }

    #[test]
    fn resampling_with_the_filter_kept_gives_the_same_samples() {
        // An odd rate repeats no filter within the sound; ten samples are fewer than the filter's
        for (from, count) in [
            (44_100, 4_410),
            (96_000, 9_600),
            (8_000, 800),
            (47_999, 2_000),
            (44_100, 10),
        ] {
            let input = noise(count);
            let (kept, each) = (resample(&input, from, RATE), resample_each(&input, from, RATE));
            assert_eq!(kept.len(), each.len(), "{from}");
            let worst = kept
                .iter()
                .zip(&each)
                .fold(0.0f32, |worst, (kept, each)| worst.max((kept - each).abs()));
            assert!(worst < 1e-6, "{from}: {worst}");
        }
    }

    #[test]
    fn resampling_down_leaves_out_what_no_longer_fits() {
        // 30 kHz cannot be heard at 48 kHz: it must not come back as a lower tone
        let input = tone(30_000.0, 96_000, 0.5, 0.5);
        let output = resample(&input, 96_000, RATE);
        let peak = output[500..23_500]
            .iter()
            .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
        assert!(peak < 0.01, "peak {peak}");
    }

    #[test]
    fn finds_where_the_sound_is_heard() {
        let mut frames = vec![[0.0005, -0.0005]; RATE as usize];
        frames.extend(stereo(&tone(440.0, RATE, 0.5, 0.5)));
        frames.extend(vec![[0.0; 2]; RATE as usize * 2]);
        let (start, end) = loud_span(&frames).unwrap();
        assert!((start - (1.0 - TRIM_BEFORE)).abs() < 0.02, "{start}");
        assert!((end - (1.5 + TRIM_AFTER)).abs() < 0.02, "{end}");
        assert_eq!(loud_span(&vec![[0.002, 0.0]; 1000]), None, "the room's noise alone");
        let (start, end) = loud_span(&stereo(&tone(440.0, RATE, 0.3, 0.5))).unwrap();
        assert_eq!(start, 0.0);
        assert!((end - 0.3).abs() < 1e-3, "never past the end: {end}");
    }

    #[test]
    fn renders_the_cut_part() {
        let frames = stereo(&tone(440.0, RATE, 2.0, 0.5));
        let cut = Cut {
            start: 0.5,
            end: 1.5,
            fade: false,
            even: false,
        };
        let sound = render(&frames, &cut);
        assert_eq!(sound.len(), 48_000);
        assert_eq!(sound[0], frames[24_000]);
        let backwards = Cut {
            start: 1.5,
            end: 0.5,
            ..cut
        };
        assert!(render(&frames, &backwards).is_empty());
        let past_the_end = Cut { end: 9.0, ..cut };
        assert_eq!(render(&frames, &past_the_end).len(), 72_000);
    }

    #[test]
    fn fades_both_ends() {
        let frames = stereo(&vec![0.5; 48_000]);
        let sound = render(
            &frames,
            &Cut {
                start: 0.0,
                end: 1.0,
                fade: true,
                even: false,
            },
        );
        assert_eq!(sound[0], [0.0, 0.0]);
        assert_eq!(sound[sound.len() - 1], [0.0, 0.0]);
        assert_eq!(sound[24_000], [0.5, 0.5], "the middle untouched");
        assert!(sound[200][0] > 0.0 && sound[200][0] < 0.5);
    }

    #[test]
    fn evens_out_quiet_and_loud_sounds() {
        let level =
            |sound: &[Frame]| (sound.iter().map(|[left, _]| left * left).sum::<f32>() / sound.len() as f32).sqrt();
        let cut = Cut {
            start: 0.0,
            end: 1.0,
            fade: false,
            even: true,
        };
        let quiet = render(&stereo(&tone(440.0, RATE, 1.0, 0.05)), &cut);
        let loud = render(&stereo(&tone(440.0, RATE, 1.0, 0.8)), &cut);
        assert!((level(&quiet) - EVEN_LEVEL).abs() < 0.01, "{}", level(&quiet));
        assert!((level(&loud) - EVEN_LEVEL).abs() < 0.01, "{}", level(&loud));
        // A loud click in a quiet sound holds the gain back
        let mut clicked = stereo(&tone(440.0, RATE, 1.0, 0.05));
        clicked[100] = [0.9, 0.9];
        let peak = render(&clicked, &cut)
            .iter()
            .fold(0.0f32, |peak, [left, _]| peak.max(left.abs()));
        assert!(peak <= PEAK_LIMIT + 1e-4, "{peak}");
        // Silence stays silence
        let silence = render(&stereo(&vec![0.0; 48_000]), &cut);
        assert!(silence.iter().all(|frame| *frame == [0.0, 0.0]));
    }

    #[test]
    fn peaks_show_where_the_sound_is() {
        let mut frames = vec![[0.0, 0.0]; 1000];
        frames[750] = [0.0, -1.0];
        assert_eq!(peaks(&frames, 4), vec![0, 0, 0, 255]);
        assert_eq!(peaks(&frames[..3], 10).len(), 10, "more stretches than frames");
        assert!(peaks(&[], 4).is_empty());
    }
}
