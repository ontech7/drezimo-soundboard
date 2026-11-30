//! The game room's sounds: short tones made here and played on the computer's default output, never on Voicemod's
//! microphone, so only the player hears them. The output opens with the first sound and closes after a quiet while.

use crate::controller::Beep;
use crate::settings::SettingsState;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SampleFormat, SizedSample};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread;
use std::time::Duration;
use tauri::{AppHandle, Manager};

/// Quiet this long, the output is given back to the system
const CLOSE_AFTER: Duration = Duration::from_secs(20);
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
}

fn run(receiver: Receiver<Beep>) {
    let mut output: Option<Output> = None;
    loop {
        match receiver.recv_timeout(CLOSE_AFTER) {
            Ok(beep) => {
                if output.is_none() {
                    output = open()
                        .inspect_err(|error| crate::errors::log(format!("cannot play the games' sounds: {error}")))
                        .ok();
                }
                if let Some(output) = &output {
                    let samples = render(beep, output.rate);
                    output.mixer.lock().unwrap().playing.push((samples, 0));
                }
            }
            Err(RecvTimeoutError::Timeout) => output = None,
            Err(RecvTimeoutError::Disconnected) => return,
        }
    }
}

fn open() -> Result<Output, String> {
    let device = cpal::default_host().default_output_device().ok_or("no output device")?;
    let config = device.default_output_config().map_err(|error| error.to_string())?;
    let mixer = Arc::new(Mutex::new(Mixer::default()));
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32>(&device, &config, &mixer),
        SampleFormat::I16 => build::<i16>(&device, &config, &mixer),
        SampleFormat::I32 => build::<i32>(&device, &config, &mixer),
        SampleFormat::U16 => build::<u16>(&device, &config, &mixer),
        SampleFormat::F64 => build::<f64>(&device, &config, &mixer),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(Output {
        _stream: stream,
        mixer,
        rate: config.sample_rate(),
    })
}

fn build<T>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    mixer: &Arc<Mutex<Mixer>>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample + FromSample<f32>,
{
    let channels = usize::from(config.channels());
    let mixing = mixer.clone();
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
            |_| {},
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
}
