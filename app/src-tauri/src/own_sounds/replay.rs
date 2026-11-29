//! Instant replay: while on, the last seconds of what the computer plays, the microphone or both stay in memory, as
//! 16-bit samples at each device's own rate, and are saved as a sound when asked (docs/project.md, section 8). Nothing
//! reaches the disk until then.

use super::audio::Frame;
use super::recorder::{self, Hears, Kind};
use cpal::traits::HostTrait;
use cpal::{FromSample, Sample};
use serde::{Deserialize, Serialize};
use std::collections::VecDeque;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// The lengths the window offers, in seconds
pub const LENGTHS: [u16; 5] = [15, 30, 60, 120, 300];
const DEFAULT_LENGTH: u16 = 30;
/// Rare enough not to take another program's: Ctrl+Shift+R, say, reloads a browser's page
pub const DEFAULT_KEYS: &str = "Ctrl+Alt+F9";
/// How often the system's default devices are looked at, to follow a change, and a lost device tried again
const WATCH_EVERY: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ReplaySources {
    #[default]
    Computer,
    Microphone,
    Both,
}

impl ReplaySources {
    pub(super) fn kinds(self) -> Vec<Kind> {
        match self {
            ReplaySources::Computer => vec![Kind::Computer],
            ReplaySources::Microphone => vec![Kind::Microphone],
            ReplaySources::Both => vec![Kind::Microphone, Kind::Computer],
        }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ReplaySettings {
    pub enabled: bool,
    pub seconds: u16,
    pub sources: ReplaySources,
    /// The devices picked, None for the system's
    pub microphone: Option<String>,
    pub output: Option<String>,
    /// Straight to Voicemod once saved, rather than kept in the app to cut first
    pub send: bool,
    pub shortcut: Shortcut,
}

impl Default for ReplaySettings {
    fn default() -> Self {
        Self {
            enabled: false,
            seconds: DEFAULT_LENGTH,
            sources: ReplaySources::default(),
            microphone: None,
            output: None,
            send: false,
            shortcut: Shortcut::default(),
        }
    }
}

impl ReplaySettings {
    pub fn checked(mut self) -> Self {
        if !LENGTHS.contains(&self.seconds) {
            self.seconds = DEFAULT_LENGTH;
        }
        if crate::shortcut::parse(&self.shortcut.keys).is_none() {
            self.shortcut.keys = DEFAULT_KEYS.to_string();
        }
        self
    }

    fn wanted(&self) -> Option<Wanted> {
        self.enabled.then(|| Wanted {
            seconds: self.seconds,
            sources: self.sources,
            microphone: self.microphone.clone(),
            output: self.output.clone(),
        })
    }
}

/// The keys that save a replay from any program
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Shortcut {
    pub enabled: bool,
    /// As `shortcut::parse` reads them: modifiers then a key, by the key's code, "Ctrl+Shift+KeyR"
    pub keys: String,
}

impl Default for Shortcut {
    fn default() -> Self {
        Self {
            enabled: true,
            keys: DEFAULT_KEYS.to_string(),
        }
    }
}

/// What the replay runs with: a change of any of it opens the sources again
#[derive(Clone, Debug, PartialEq)]
struct Wanted {
    seconds: u16,
    sources: ReplaySources,
    microphone: Option<String>,
    output: Option<String>,
}

/// One source's last seconds
struct Ring {
    kind: Kind,
    rate: u32,
    /// The device's
    channels: usize,
    /// The samples it keeps, mono or stereo
    capacity: usize,
    data: Mutex<RingData>,
}

struct RingData {
    samples: VecDeque<i16>,
    /// Since the stream started, and how many samples came or were put back since
    since: Instant,
    total: u64,
    failed: Option<String>,
}

impl Ring {
    fn new(kind: Kind, rate: u32, channels: usize, seconds: u16) -> Self {
        let kept = channels.min(2);
        let capacity = usize::from(seconds) * rate as usize * kept;
        Self {
            kind,
            rate,
            channels,
            capacity,
            data: Mutex::new(RingData {
                samples: VecDeque::with_capacity(capacity),
                since: Instant::now(),
                total: 0,
                failed: None,
            }),
        }
    }

    fn kept_channels(&self) -> usize {
        self.channels.min(2)
    }

    fn push(&self, data: &mut RingData, sample: f32) {
        if data.samples.len() == self.capacity {
            data.samples.pop_front();
        }
        data.samples
            .push_back((sample.clamp(-1.0, 1.0) * f32::from(i16::MAX)) as i16);
        data.total += 1;
    }

    /// WASAPI's loopback sends nothing while the computer plays nothing: that silence is put back, so the sources stay
    /// together and the replay as long as its time
    fn put_back_silence(&self, data: &mut RingData, now: Instant, arriving: usize) {
        let channels = self.kept_channels() as u64;
        let due = (now.saturating_duration_since(data.since).as_secs_f64() * f64::from(self.rate)) as u64 * channels;
        let missing = due.saturating_sub(data.total + arriving as u64 * channels);
        if missing > u64::from(self.rate) * channels / 10 {
            // At once: minutes of silence may be due
            let silent = missing.min(self.capacity as u64) as usize;
            let overflow = (data.samples.len() + silent).saturating_sub(self.capacity);
            data.samples.drain(..overflow);
            data.samples.extend(std::iter::repeat_n(0, silent));
            data.total += missing;
        }
    }

    /// What it kept, as stereo at the sounds' rate, up to `now`
    fn take(&self, now: Instant) -> Vec<Frame> {
        let samples: Vec<f32> = {
            let mut data = self.data.lock().unwrap();
            self.put_back_silence(&mut data, now, 0);
            data.samples
                .iter()
                .map(|sample| f32::from(*sample) / f32::from(i16::MAX))
                .collect()
        };
        recorder::at_sounds_rate(&samples, self.rate, self.kept_channels())
    }

    /// The loudest moment in each of `count` stretches of what it kept, 0 to 1
    fn peaks(&self, count: usize) -> Vec<f32> {
        let data = self.data.lock().unwrap();
        let length = data.samples.len().max(1);
        let stretch = (self.capacity / count.max(1)).max(1);
        // The ring fills from the right, as a recording that ends now
        let empty = self.capacity.saturating_sub(length);
        (0..count)
            .map(|index| {
                let from = (index * stretch).saturating_sub(empty);
                let to = ((index + 1) * stretch).saturating_sub(empty).min(data.samples.len());
                (from..to)
                    .map(|at| data.samples[at].unsigned_abs())
                    .max()
                    .map_or(0.0, |peak| f32::from(peak) / f32::from(i16::MAX))
            })
            .collect()
    }
}

impl Hears for Ring {
    fn heard<T>(&self, data: &[T])
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let mut kept = self.data.lock().unwrap();
        self.put_back_silence(&mut kept, Instant::now(), data.len() / self.channels);
        let mut frame = Vec::with_capacity(self.channels);
        for samples in data.chunks_exact(self.channels) {
            frame.clear();
            frame.extend(samples.iter().map(|sample| f32::from_sample(*sample)));
            if self.kept_channels() == 1 {
                self.push(&mut kept, frame[0]);
            } else {
                let [left, right] = recorder::stereo(&frame);
                self.push(&mut kept, left);
                self.push(&mut kept, right);
            }
        }
    }

    fn failed(&self, reason: String) {
        self.data.lock().unwrap().failed = Some(reason);
    }
}

struct Running {
    wanted: Wanted,
    // Dropped to stop them
    _streams: Vec<cpal::Stream>,
    rings: Vec<Arc<Ring>>,
    /// The devices opened for the system's own, to follow a change of the default
    opened: Vec<(Kind, Option<String>)>,
    /// The sources that could not start, and why, as the recorder words it
    refused: Vec<(Kind, String)>,
}

/// What the window shows of the replay
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ReplayState {
    pub on: bool,
    /// The sources that could not start or stopped, and why
    pub failed: Vec<(Kind, String)>,
}

#[derive(Default)]
pub struct Replay {
    running: Mutex<Option<Running>>,
    /// Counts the changes, so the watcher of an older one ends
    generation: AtomicU64,
}

impl Replay {
    /// Starts, changes or stops the replay as the settings say
    pub fn apply(&self, app: &AppHandle, settings: &ReplaySettings) {
        let wanted = settings.wanted();
        let current = self
            .running
            .lock()
            .unwrap()
            .as_ref()
            .map(|running| running.wanted.clone());
        if current == wanted {
            return;
        }
        let generation = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.running.lock().unwrap().take();
        if let Some(wanted) = wanted {
            *self.running.lock().unwrap() = Some(start(&wanted));
            let app = app.clone();
            thread::spawn(move || watch(&app, generation));
        }
        show(app);
    }

    pub fn state(&self) -> ReplayState {
        let running = self.running.lock().unwrap();
        let Some(running) = running.as_ref() else {
            return ReplayState::default();
        };
        let mut failed = running.refused.clone();
        for ring in &running.rings {
            if let Some(reason) = &ring.data.lock().unwrap().failed {
                failed.push((ring.kind, reason.clone()));
            }
        }
        ReplayState { on: true, failed }
    }

    /// The last seconds, the sources mixed, aligned at their end; None while off
    pub fn take(&self) -> Option<Vec<Frame>> {
        let rings = self.running.lock().unwrap().as_ref()?.rings.clone();
        let now = Instant::now();
        let mut recordings: Vec<Vec<Frame>> = rings.iter().map(|ring| ring.take(now)).collect();
        let length = recordings.iter().map(Vec::len).max().unwrap_or(0);
        for recording in &mut recordings {
            let missing = length - recording.len();
            recording.splice(0..0, std::iter::repeat_n([0.0; 2], missing));
        }
        Some(recorder::mix(recordings))
    }

    /// The last seconds' overview, the sources together, 0 to 1
    pub fn peaks(&self, count: usize) -> Vec<f32> {
        let running = self.running.lock().unwrap();
        let Some(running) = running.as_ref() else {
            return Vec::new();
        };
        let mut peaks = vec![0.0f32; count];
        for ring in &running.rings {
            for (into, peak) in peaks.iter_mut().zip(ring.peaks(count)) {
                *into = into.max(peak);
            }
        }
        peaks
    }

    /// Opens the sources again if the system's default device changed under them, or one of them stopped
    fn refresh(&self, app: &AppHandle) {
        let wanted = {
            let running = self.running.lock().unwrap();
            let Some(running) = running.as_ref() else { return };
            let lost = running
                .rings
                .iter()
                .any(|ring| ring.data.lock().unwrap().failed.is_some());
            let moved = running
                .opened
                .iter()
                .any(|(kind, opened)| *opened != default_device(*kind));
            if !lost && !moved && running.refused.is_empty() {
                return;
            }
            running.wanted.clone()
        };
        let restarted = start(&wanted);
        let mut running = self.running.lock().unwrap();
        // Turned off or changed meanwhile
        if running.as_ref().is_some_and(|running| running.wanted == wanted) {
            *running = Some(restarted);
            drop(running);
            show(app);
        }
    }
}

fn start(wanted: &Wanted) -> Running {
    let host = cpal::default_host();
    let mut streams = Vec::new();
    let mut rings = Vec::new();
    let mut opened = Vec::new();
    let mut refused = Vec::new();
    for kind in wanted.sources.kinds() {
        let picked = match kind {
            Kind::Microphone => wanted.microphone.as_deref(),
            Kind::Computer => wanted.output.as_deref(),
        };
        let started = recorder::open(&host, kind, picked).and_then(|(device, config)| {
            let ring = Arc::new(Ring::new(
                kind,
                config.sample_rate(),
                usize::from(config.channels()).max(1),
                wanted.seconds,
            ));
            recorder::stream(&device, &config, &ring).map(|stream| (stream, ring))
        });
        match started {
            Ok((stream, ring)) => {
                streams.push(stream);
                rings.push(ring);
                if picked.is_none() {
                    opened.push((kind, default_device(kind)));
                }
            }
            Err(reason) => {
                crate::errors::log(format!("the replay cannot keep {kind:?}: {reason}"));
                refused.push((kind, reason));
            }
        }
    }
    Running {
        wanted: wanted.clone(),
        _streams: streams,
        rings,
        opened,
        refused,
    }
}

/// The id of the device the system would give a source left to it
fn default_device(kind: Kind) -> Option<String> {
    match kind {
        Kind::Microphone => recorder::devices()
            .microphones
            .into_iter()
            .find(|choice| choice.suggested)
            .map(|choice| choice.id),
        Kind::Computer => cpal::default_host()
            .default_output_device()
            .and_then(|device| cpal::traits::DeviceTrait::id(&device).ok())
            .map(|id| id.to_string()),
    }
}

fn watch(app: &AppHandle, generation: u64) {
    loop {
        thread::sleep(WATCH_EVERY);
        let replay = app.state::<Replay>();
        if replay.generation.load(Ordering::SeqCst) != generation {
            return;
        }
        replay.refresh(app);
    }
}

fn show(app: &AppHandle) {
    let _ = app.emit("replay", app.state::<Replay>().state());
}

#[tauri::command]
pub fn replay_state(replay: tauri::State<Replay>) -> ReplayState {
    replay.state()
}

#[tauri::command]
pub fn replay_peaks(replay: tauri::State<Replay>, count: usize) -> Vec<f32> {
    replay.peaks(count.min(400))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_only_its_last_seconds() {
        let ring = Ring::new(Kind::Microphone, 4, 1, 2);
        ring.heard(&[0.1f32, 0.2, 0.3, 0.4, 0.5, 0.6, 0.7, 0.8, 0.9, 1.0]);
        let data = ring.data.lock().unwrap();
        assert_eq!(data.samples.len(), 8, "two seconds of four samples");
        assert_eq!(
            data.samples[0],
            (0.3 * f32::from(i16::MAX)) as i16,
            "the oldest gone first"
        );
    }

    #[test]
    fn keeps_stereo_from_surround_and_mono_as_it_is() {
        let ring = Ring::new(Kind::Computer, 10, 6, 1);
        ring.heard(&[0.1f32, 0.2, 0.0, 0.0, 0.0, 0.0]);
        assert_eq!(ring.data.lock().unwrap().samples.len(), 2);
        assert_eq!(ring.kept_channels(), 2);
    }

    #[test]
    fn puts_back_the_silence_a_quiet_loopback_skipped() {
        let ring = Ring::new(Kind::Computer, 1000, 2, 5);
        ring.data.lock().unwrap().since = Instant::now() - Duration::from_secs(1);
        ring.heard(&[0.5f32; 20]);
        let data = ring.data.lock().unwrap();
        assert!((1990..=2030).contains(&data.samples.len()), "{}", data.samples.len());
        assert_eq!(data.samples[0], 0);
    }

    #[test]
    fn its_overview_ends_now() {
        let ring = Ring::new(Kind::Microphone, 4, 1, 2);
        ring.heard(&[0.5f32, 0.5]);
        let peaks = ring.peaks(4);
        assert_eq!(peaks[0], 0.0, "not filled yet on the left");
        assert!(peaks[3] > 0.49, "{peaks:?}");
    }

    #[test]
    fn settings_keep_to_what_the_window_offers() {
        let settings = ReplaySettings {
            seconds: 45,
            shortcut: Shortcut {
                enabled: true,
                keys: "nonsense".into(),
            },
            ..ReplaySettings::default()
        }
        .checked();
        assert_eq!(settings.seconds, DEFAULT_LENGTH);
        assert_eq!(settings.shortcut.keys, DEFAULT_KEYS);
    }
}
