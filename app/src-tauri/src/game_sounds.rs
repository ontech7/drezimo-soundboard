//! The game room's sounds: short tones made here and played on the computer's default output, never on Voicemod's
//! microphone, so only the player hears them. The output opens with the first sound, follows a change of the
//! system's default output, and closes after a quiet while.

use crate::controller::Beep;
use crate::settings::SettingsState;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Manager};

/// Quiet this long, the output is given back to the system
const CLOSE_AFTER: Duration = Duration::from_secs(20);
/// An output that would not open is tried again after this
const RETRY_AFTER: Duration = Duration::from_secs(5);
/// Sounds at once, at most: past them the oldest stops
const AT_ONCE: usize = 8;
const VOLUME: f32 = 0.14;
const ATTACK: f32 = 0.004;
const RELEASE: f32 = 0.025;

static PLAYER: OnceLock<Mutex<Sender<Beep>>> = OnceLock::new();

pub fn play(app: &AppHandle, beep: Beep) {
    if !app.state::<SettingsState>().get().game_sounds {
        return;
    }
    let player = PLAYER.get_or_init(|| {
        let (sender, receiver) = mpsc::channel();
        thread::spawn(move || run(receiver));
        Mutex::new(sender)
    });
    let _ = player.lock().unwrap().send(beep);
}

/// Each note's pitch in hertz, none for a pause, and its length in milliseconds
fn notes(beep: Beep) -> Vec<(f32, u32)> {
    match beep {
        Beep::Move => vec![(880.0, 25)],
        Beep::Start => vec![(523.3, 70), (659.3, 70), (784.0, 110)],
        Beep::Hit => vec![(1046.5, 50)],
        Beep::Bomb => vec![(196.0, 160)],
        Beep::Tone(colour) => vec![([329.6, 440.0, 554.4, 659.3][usize::from(colour % 4)], 220)],
        Beep::Wrong => vec![(150.0, 260)],
        Beep::Flip => vec![(660.0, 35)],
        Beep::Match => vec![(784.0, 60), (1046.5, 90)],
        Beep::Go => vec![(987.8, 90)],
        Beep::Eat => vec![(1318.5, 45)],
        Beep::Over => vec![(392.0, 120), (329.6, 120), (261.6, 220)],
        Beep::Record => vec![(523.3, 90), (659.3, 90), (784.0, 90), (1046.5, 260)],
    }
}

/// A note at a time, half square and half sine, with a short fade at each end so it never clicks
fn render(beep: Beep, rate: u32) -> Vec<f32> {
    let rate = rate as f32;
    let mut samples = Vec::new();
    for (pitch, millis) in notes(beep) {
        let count = (rate * millis as f32 / 1000.0) as usize;
        for index in 0..count {
            let time = index as f32 / rate;
            let left = (count - index) as f32 / rate;
            let envelope = (time / ATTACK).min(1.0) * (left / RELEASE).min(1.0);
            let phase = (time * pitch).fract();
            let square = if phase < 0.5 { 1.0 } else { -1.0 };
            let sine = (phase * std::f32::consts::TAU).sin();
            samples.push((0.5 * square + 0.5 * sine) * envelope * VOLUME);
        }
    }
    samples
}

/// The sounds playing, mixed in the output's callback
#[derive(Default)]
struct Mixer {
    playing: Vec<(Vec<f32>, usize)>,
}

impl Mixer {
    fn add(&mut self, samples: Vec<f32>) {
        if self.playing.len() >= AT_ONCE {
            self.playing.remove(0);
        }
        self.playing.push((samples, 0));
    }

    fn next(&mut self) -> f32 {
        let mut sum = 0.0;
        for (samples, at) in &mut self.playing {
            sum += samples.get(*at).copied().unwrap_or(0.0);
            *at += 1;
        }
        self.playing.retain(|(samples, at)| *at < samples.len());
        sum.clamp(-1.0, 1.0)
    }
}

struct Output {
    _stream: cpal::Stream,
    mixer: Arc<Mutex<Mixer>>,
    rate: u32,
    /// The system's default output it opened
    device: Option<String>,
    /// The stream stopped by itself: the device went away
    failed: Arc<AtomicBool>,
}

impl Output {
    fn still_good(&self) -> bool {
        !self.failed.load(Ordering::Relaxed) && self.device == default_device()
    }
}

fn run(receiver: Receiver<Beep>) {
    let mut output: Option<Output> = None;
    // An output that would not open: when to try again, and its error, logged once
    let mut retry = Instant::now();
    let mut logged = false;
    loop {
        match receiver.recv_timeout(CLOSE_AFTER) {
            Ok(beep) => {
                if output.as_ref().is_some_and(|output| !output.still_good()) {
                    output = None;
                }
                if output.is_none() && Instant::now() >= retry {
                    match open() {
                        Ok(opened) => {
                            output = Some(opened);
                            logged = false;
                        }
                        Err(error) => {
                            retry = Instant::now() + RETRY_AFTER;
                            if !logged {
                                crate::errors::log(format!("cannot play the games' sounds: {error}"));
                                logged = true;
                            }
                        }
                    }
                }
                if let Some(output) = &output {
                    output.mixer.lock().unwrap().add(render(beep, output.rate));
                }
            }
            Err(RecvTimeoutError::Timeout) => output = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn default_device() -> Option<String> {
    let device = cpal::default_host().default_output_device()?;
    device.id().ok().map(|id| id.to_string())
}

fn open() -> Result<Output, String> {
    let device = cpal::default_host().default_output_device().ok_or("no output device")?;
    let config = device.default_output_config().map_err(|error| error.to_string())?;
    let mixer = Arc::new(Mutex::new(Mixer::default()));
    let failed = Arc::new(AtomicBool::new(false));
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, &mixer, &failed),
        SampleFormat::I16 => build::<i16>(&device, &config, &mixer, &failed),
        SampleFormat::I32 => build::<i32>(&device, &config, &mixer, &failed),
        SampleFormat::U16 => build::<u16>(&device, &config, &mixer, &failed),
        SampleFormat::F64 => build::<f64>(&device, &config, &mixer, &failed),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(Output {
        _stream: stream,
        mixer,
        rate: config.sample_rate(),
        device: device.id().ok().map(|id| id.to_string()),
        failed,
    })
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    mixer: &Arc<Mutex<Mixer>>,
    failed: &Arc<AtomicBool>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels());
    let mixing = mixer.clone();
    let failing = failed.clone();
    device
        .build_output_stream(
            config.config(),
            move |data: &mut [T], _: &_| {
                let mut mixer = mixing.lock().unwrap();
                for frame in data.chunks_mut(channels) {
                    let sample = T::from_sample(mixer.next());
                    frame.fill(sample);
                }
            },
            move |_| failing.store(true, Ordering::Relaxed),
            None,
        )
        .map_err(|error| error.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_sound_is_short_quiet_and_starts_and_ends_at_zero() {
        let beeps = [
            Beep::Move,
            Beep::Start,
            Beep::Hit,
            Beep::Bomb,
            Beep::Tone(3),
            Beep::Wrong,
            Beep::Flip,
            Beep::Match,
            Beep::Go,
            Beep::Eat,
            Beep::Over,
            Beep::Record,
        ];
        for beep in beeps {
            let samples = render(beep, 48_000);
            assert!(samples.len() <= 48_000 * 6 / 10, "{beep:?}");
            assert!(samples.iter().all(|sample| sample.abs() <= VOLUME), "{beep:?}");
            assert!(
                samples[0].abs() < 0.01 && samples[samples.len() - 1].abs() < 0.01,
                "{beep:?}"
            );
        }
    }

    #[test]
    fn sounds_at_once_add_up_and_end() {
        let mut mixer = Mixer::default();
        mixer.playing.push((vec![0.1, 0.1], 0));
        mixer.playing.push((vec![0.2], 0));
        assert!((mixer.next() - 0.3).abs() < 1e-6);
        assert!((mixer.next() - 0.1).abs() < 1e-6);
        assert_eq!(mixer.next(), 0.0);
        assert!(mixer.playing.is_empty());
    }

    #[test]
    fn too_many_sounds_stop_the_oldest() {
        let mut mixer = Mixer::default();
        for index in 0..=AT_ONCE {
            mixer.add(vec![index as f32]);
        }
        assert_eq!(mixer.playing.len(), AT_ONCE);
        assert_eq!(mixer.playing[0].0, vec![1.0]);
    }
}
