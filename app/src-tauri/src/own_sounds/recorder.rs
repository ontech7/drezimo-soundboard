//! Records a microphone, what the computer plays, or both mixed. The streams run while the recorder is open, for its
//! level meters; what they hear is kept only between Record and Stop. What the computer plays is recorded through
//! the output device: WASAPI's loopback on Windows, a Core Audio tap of the app's own on macOS 14.6 and later
//! (`tap.rs`).

use super::audio::{self, Frame, RATE};
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, Sample, SampleFormat, SizedSample};
use serde::{Deserialize, Serialize};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter};

pub const MAX_LENGTH: Duration = Duration::from_secs(300);
const METER_EVERY: Duration = Duration::from_millis(50);
/// The highest a source's level can be raised, as the window's slider goes
const MAX_GAIN: f32 = 2.0;

// Why a source cannot record, as the window words them; any other reason is the system's own
pub(super) const GONE: &str = "gone";
const NO_MICROPHONE: &str = "noMicrophone";
const NO_OUTPUT: &str = "noOutput";
#[cfg(target_os = "macos")]
const MACOS_TOO_OLD: &str = "macosTooOld";

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Kind {
    Microphone,
    Computer,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Devices {
    pub microphones: Vec<DeviceChoice>,
    pub outputs: Vec<DeviceChoice>,
    /// Whether this computer can record what it plays: on macOS from 14.6
    pub computer_audio: bool,
}

#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DeviceChoice {
    pub id: String,
    pub name: String,
    /// The system's default
    pub default: bool,
    /// The one the recorder takes until the user picks another
    pub suggested: bool,
}

/// Microphones that are other programs, not a voice: Voicemod's own carries its effects and the soundboard, a virtual
/// cable whatever is sent into it
const NOT_A_VOICE: [&str; 7] = [
    "virtual",
    "voicemod",
    "vb-audio",
    "voicemeeter",
    "steam streaming",
    "blackhole",
    "soundflower",
];

fn is_a_voice(name: &str) -> bool {
    let name = name.to_lowercase();
    !NOT_A_VOICE.iter().any(|word| name.contains(word))
}

/// The microphone to start with: the system's, unless it is another program's, then the first real one. What the
/// computer plays is always on the system's output.
fn suggest(choices: &mut [DeviceChoice], microphones: bool) {
    let default = choices.iter().position(|choice| choice.default);
    let pick = if microphones {
        default
            .filter(|&index| is_a_voice(&choices[index].name))
            .or_else(|| choices.iter().position(|choice| is_a_voice(&choice.name)))
            .or(default)
    } else {
        default
    };
    if let Some(index) = pick.or_else(|| (!choices.is_empty()).then_some(0)) {
        choices[index].suggested = true;
    }
}

/// A source to record, from the window
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Source {
    pub kind: Kind,
    /// The system's default when none
    pub device: Option<String>,
    pub gain: f32,
}

/// What the meters show, sent to the window as `recorder`
#[derive(Clone, Debug, Default, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Meters {
    /// Each source's loudest moment since the last meters, 0 to 1, or none while it has sent nothing yet
    pub microphone: Option<f32>,
    pub computer: Option<f32>,
    /// Since Record, while recording
    pub seconds: Option<f32>,
    /// The longest recording reached: the window stops it
    pub full: bool,
    /// Why a source stopped, as the system words it
    pub failed: Option<(Kind, String)>,
}

/// One source's stream and what it heard
struct Capture {
    kind: Kind,
    rate: u32,
    /// The device's
    channels: usize,
    /// The gain's bits, changed while it runs
    gain: AtomicU32,
    heard: Mutex<Heard>,
}

#[derive(Default)]
struct Heard {
    keeping: bool,
    /// When Record was pressed, while recording
    since: Option<Instant>,
    /// Mono or stereo, one second each, so a long recording never moves what it already holds
    chunks: Vec<Vec<f32>>,
    kept: usize,
    peak: f32,
    started: bool,
    failed: Option<String>,
}

impl Capture {
    fn gain(&self) -> f32 {
        f32::from_bits(self.gain.load(Ordering::Relaxed))
    }

    /// What it keeps of each frame: mono stays mono, more channels come down to stereo
    fn kept_channels(&self) -> usize {
        self.channels.min(2)
    }

    /// WASAPI's loopback sends nothing while the computer plays nothing: that silence is put back, up to `now` less the
    /// frames arriving, so the sources stay together and the recording as long as its time
    fn put_back_silence(&self, heard: &mut Heard, now: Instant, arriving: usize) {
        let Some(since) = heard.since.filter(|_| heard.keeping) else {
            return;
        };
        let channels = self.kept_channels();
        let due = (now.saturating_duration_since(since).as_secs_f64() * f64::from(self.rate)) as usize * channels;
        let missing = due.saturating_sub(heard.kept + arriving * channels);
        if missing > self.rate as usize * channels / 10 {
            self.keep_silence(heard, missing);
        }
    }

    fn keep(&self, heard: &mut Heard, sample: f32) {
        if let Some(last) = self.room(heard) {
            last.push(sample);
            heard.kept += 1;
        }
    }

    fn keep_silence(&self, heard: &mut Heard, mut samples: usize) {
        let most = MAX_LENGTH.as_secs() as usize * self.rate as usize * self.kept_channels();
        samples = samples.min(most.saturating_sub(heard.kept));
        while samples > 0 {
            let chunk = self.chunk();
            let Some(last) = self.room(heard) else { return };
            let added = samples.min(chunk - last.len());
            last.resize(last.len() + added, 0.0);
            heard.kept += added;
            samples -= added;
        }
    }

    /// One second of samples
    fn chunk(&self) -> usize {
        self.rate as usize * self.kept_channels()
    }

    /// The chunk the next sample goes in, none once the recording is as long as it can be
    fn room<'a>(&self, heard: &'a mut Heard) -> Option<&'a mut Vec<f32>> {
        let chunk = self.chunk();
        if heard.kept >= MAX_LENGTH.as_secs() as usize * chunk {
            return None;
        }
        if heard.chunks.last().is_none_or(|last| last.len() == chunk) {
            heard.chunks.push(Vec::with_capacity(chunk));
        }
        heard.chunks.last_mut()
    }

    /// Stereo at the sounds' rate, from what it kept
    fn recording(&self, samples: Vec<f32>) -> Vec<Frame> {
        at_sounds_rate(&samples, self.rate, self.kept_channels())
    }
}

/// What a stream calls with each buffer of samples it hears, and when it stops on its own
pub(super) trait Hears: Send + Sync + 'static {
    fn heard<T>(&self, data: &[T])
    where
        T: Sample,
        f32: FromSample<T>;

    fn failed(&self, reason: String);
}

impl Hears for Capture {
    fn heard<T>(&self, data: &[T])
    where
        T: Sample,
        f32: FromSample<T>,
    {
        let gain = self.gain();
        let kept_channels = self.kept_channels();
        let mut heard = self.heard.lock().unwrap();
        heard.started = true;
        self.put_back_silence(&mut heard, Instant::now(), data.len() / self.channels);
        let mut frame = Vec::with_capacity(self.channels);
        for samples in data.chunks_exact(self.channels) {
            frame.clear();
            frame.extend(samples.iter().map(|sample| f32::from_sample(*sample) * gain));
            let kept = if kept_channels == 1 {
                [frame[0], frame[0]]
            } else {
                stereo(&frame)
            };
            heard.peak = heard.peak.max(kept[0].abs()).max(kept[1].abs());
            if heard.keeping {
                for sample in &kept[..kept_channels] {
                    self.keep(&mut heard, *sample);
                }
            }
        }
    }

    fn failed(&self, reason: String) {
        self.heard.lock().unwrap().failed = Some(reason);
    }
}

/// Samples of one or two channels at `rate`, as stereo at the sounds' rate
pub(super) fn at_sounds_rate(samples: &[f32], rate: u32, channels: usize) -> Vec<Frame> {
    let channel = |index: usize| -> Vec<f32> {
        let samples: Vec<f32> = samples.iter().skip(index).step_by(channels).copied().collect();
        audio::resample(&samples, rate, RATE)
    };
    let left = channel(0);
    let right = if channels > 1 { channel(1) } else { left.clone() };
    left.into_iter().zip(right).map(|(left, right)| [left, right]).collect()
}

/// A frame of two channels or more as stereo: quadraphonic, or the centre (with the low-frequency channel left out
/// from 5.1 on) and then the surround pairs, into the front pair
pub(super) fn stereo(frame: &[f32]) -> [f32; 2] {
    let [mut left, mut right] = [frame[0], frame[1]];
    let mut pairs_from = 2;
    if frame.len() != 4 && frame.len() > 2 {
        left += 0.707 * frame[2];
        right += 0.707 * frame[2];
        pairs_from = if frame.len() >= 6 { 4 } else { 3 };
    }
    for pair in frame[pairs_from..].as_chunks::<2>().0 {
        left += 0.5 * pair[0];
        right += 0.5 * pair[1];
    }
    [left, right]
}

struct Session {
    // Dropped to stop them
    streams: Vec<Stream>,
    captures: Vec<Arc<Capture>>,
    started: Option<Instant>,
    /// Lowered to end the meters' thread
    open: Arc<AtomicBool>,
}

/// However a session goes, replaced by another opened meanwhile too, its meters end with it
impl Drop for Session {
    fn drop(&mut self) {
        self.open.store(false, Ordering::Relaxed);
    }
}

#[derive(Default)]
pub struct Recorder {
    session: Mutex<Option<Session>>,
    /// Counts the openings: one that ends after a later one was asked is thrown away
    openings: AtomicU64,
}

impl Recorder {
    /// Starts the sources for the meters, in place of any open; tells each one that cannot start, as a word the window
    /// knows or as the system words it. It can wait for the user to allow the recording, at the first time on macOS.
    pub fn open(&self, app: Option<&AppHandle>, sources: &[Source]) -> Vec<(Kind, String)> {
        let opening = self.openings.fetch_add(1, Ordering::SeqCst) + 1;
        self.session.lock().unwrap().take();
        let host = cpal::default_host();
        let mut streams = Vec::new();
        let mut captures = Vec::new();
        let mut failed = Vec::new();
        for source in sources {
            match start(&host, source) {
                Ok((stream, capture)) => {
                    streams.push(stream);
                    captures.push(capture);
                }
                Err(reason) => {
                    crate::errors::log(format!("cannot record from {:?}: {reason}", source.kind));
                    failed.push((source.kind, reason));
                }
            }
        }
        let open = Arc::new(AtomicBool::new(true));
        let session = Session {
            streams,
            captures: captures.clone(),
            started: None,
            open: open.clone(),
        };
        {
            let mut current = self.session.lock().unwrap();
            if self.openings.load(Ordering::SeqCst) != opening {
                return Vec::new();
            }
            *current = Some(session);
        }
        // Only the window shows meters
        if let Some(app) = app.cloned() {
            thread::spawn(move || meter(&app, &captures, &open));
        }
        failed
    }

    pub fn set_gain(&self, kind: Kind, gain: f32) {
        if let Some(session) = self.session.lock().unwrap().as_ref() {
            for capture in session.captures.iter().filter(|capture| capture.kind == kind) {
                capture
                    .gain
                    .store(gain.clamp(0.0, MAX_GAIN).to_bits(), Ordering::Relaxed);
            }
        }
    }

    pub fn record(&self) -> bool {
        let mut session = self.session.lock().unwrap();
        let Some(session) = session.as_mut().filter(|session| !session.captures.is_empty()) else {
            return false;
        };
        let now = Instant::now();
        for capture in &session.captures {
            let mut heard = capture.heard.lock().unwrap();
            heard.chunks.clear();
            heard.kept = 0;
            heard.keeping = true;
            heard.since = Some(now);
        }
        session.started = Some(now);
        true
    }

    /// Stops and closes the sources: what they heard since Record, mixed, if anything
    pub fn stop(&self) -> Option<Vec<Frame>> {
        let mut session = self.session.lock().unwrap().take()?;
        session.open.store(false, Ordering::Relaxed);
        session.started?;
        let stopped = Instant::now();
        drop(std::mem::take(&mut session.streams));
        let recordings: Vec<Vec<Frame>> = session
            .captures
            .iter()
            .map(|capture| {
                let mut heard = capture.heard.lock().unwrap();
                // A loopback that went quiet before the end
                capture.put_back_silence(&mut heard, stopped, 0);
                let samples = std::mem::take(&mut heard.chunks).concat();
                drop(heard);
                capture.recording(samples)
            })
            .collect();
        Some(mix(recordings))
    }

    /// Also one opening on its way: it would start after
    pub fn close(&self) {
        self.openings.fetch_add(1, Ordering::SeqCst);
        self.session.lock().unwrap().take();
    }
}

/// The sources added up, brought down as a whole if they clip together
pub(super) fn mix(recordings: Vec<Vec<Frame>>) -> Vec<Frame> {
    let length = recordings.iter().map(Vec::len).max().unwrap_or(0);
    let mut mixed = vec![[0.0f32; 2]; length];
    for recording in recordings {
        for (into, frame) in mixed.iter_mut().zip(recording) {
            into[0] += frame[0];
            into[1] += frame[1];
        }
    }
    let peak = mixed
        .iter()
        .flat_map(|frame| frame.iter())
        .fold(0.0f32, |peak, sample| peak.max(sample.abs()));
    if peak > 0.99 {
        let gain = 0.99 / peak;
        for frame in &mut mixed {
            *frame = frame.map(|sample| sample * gain);
        }
    }
    mixed
}

/// Sends the meters until the recorder closes
fn meter(app: &AppHandle, captures: &[Arc<Capture>], open: &AtomicBool) {
    let mut recording_since: Option<Instant> = None;
    while open.load(Ordering::Relaxed) {
        let mut meters = Meters::default();
        let mut keeping = false;
        for capture in captures {
            let mut heard = capture.heard.lock().unwrap();
            let level = heard.started.then_some(heard.peak.min(1.0));
            heard.peak = 0.0;
            keeping |= heard.keeping;
            if let Some(reason) = heard.failed.take() {
                crate::errors::log(format!("a recorder source stopped: {reason}"));
                meters.failed = Some((capture.kind, reason));
            }
            match capture.kind {
                Kind::Microphone => meters.microphone = level,
                Kind::Computer => meters.computer = level,
            }
        }
        if keeping {
            let since = *recording_since.get_or_insert_with(Instant::now);
            meters.seconds = Some(since.elapsed().as_secs_f32());
            meters.full = since.elapsed() >= MAX_LENGTH;
        } else {
            recording_since = None;
        }
        let _ = app.emit("recorder", &meters);
        thread::sleep(METER_EVERY);
    }
}

fn start(host: &cpal::Host, source: &Source) -> Result<(Stream, Arc<Capture>), String> {
    let input = open(host, source.kind, source.device.as_deref())?;
    let capture = Arc::new(Capture {
        kind: source.kind,
        rate: input.config.sample_rate(),
        channels: usize::from(input.config.channels()).max(1),
        gain: AtomicU32::new(source.gain.clamp(0.0, MAX_GAIN).to_bits()),
        heard: Mutex::new(Heard::default()),
    });
    let stream = stream(input, &capture)?;
    Ok((stream, capture))
}

/// A source's device, ready to record
pub(super) struct Input {
    pub device: cpal::Device,
    pub config: cpal::SupportedStreamConfig,
    #[cfg(target_os = "macos")]
    tap: Option<super::tap::Tap>,
}

/// A source recording: dropped, it stops, then its tap goes
pub(super) struct Stream {
    _stream: cpal::Stream,
    #[cfg(target_os = "macos")]
    _tap: Option<super::tap::Tap>,
}

/// The device of a source, the system's when none is named, and the way it sends its sound. A microphone left to the
/// system is the one the recorder suggests, so not another program's.
pub(super) fn open(host: &cpal::Host, kind: Kind, device: Option<&str>) -> Result<Input, String> {
    let device = match (device, kind) {
        (Some(id), _) => id.parse().ok().and_then(|id| host.device_by_id(&id)).ok_or(GONE)?,
        (None, Kind::Microphone) => suggested_microphone(host).ok_or(NO_MICROPHONE)?,
        (None, Kind::Computer) => host.default_output_device().ok_or(NO_OUTPUT)?,
    };
    match kind {
        Kind::Microphone => {
            let config = device.default_input_config().map_err(|error| error.to_string())?;
            Ok(Input {
                device,
                config,
                #[cfg(target_os = "macos")]
                tap: None,
            })
        }
        Kind::Computer => computer(host, device),
    }
}

/// What an output plays: cpal records it through WASAPI's loopback
#[cfg(not(target_os = "macos"))]
fn computer(_host: &cpal::Host, output: cpal::Device) -> Result<Input, String> {
    let config = output.default_output_config().map_err(|error| error.to_string())?;
    Ok(Input { device: output, config })
}

/// What an output plays, through a tap of the app's own
#[cfg(target_os = "macos")]
fn computer(host: &cpal::Host, output: cpal::Device) -> Result<Input, String> {
    if !computer_audio() {
        return Err(MACOS_TOO_OLD.into());
    }
    let (device, tap) = super::tap::Tap::of(host, &output)?;
    let config = device.default_input_config().map_err(|error| error.to_string())?;
    Ok(Input {
        device,
        config,
        tap: Some(tap),
    })
}

fn suggested_microphone(host: &cpal::Host) -> Option<cpal::Device> {
    suggested_microphone_id(host)?
        .parse()
        .ok()
        .and_then(|id| host.device_by_id(&id))
}

/// The microphone `suggest` picks. The system's, when it is a voice, is that one: only then are all the devices listed,
/// which takes a while on Windows.
pub(super) fn suggested_microphone_id(host: &cpal::Host) -> Option<String> {
    if let Some(device) = host.default_input_device().filter(|device| !is_tap(device))
        && let Ok(id) = device.id()
        && device
            .description()
            .is_ok_and(|description| is_a_voice(description.name()))
    {
        return Some(id.to_string());
    }
    devices()
        .microphones
        .into_iter()
        .find(|choice| choice.suggested)
        .map(|choice| choice.id)
}

/// Starts a stream that gives `hearer` what `input` hears
pub(super) fn stream<H: Hears>(input: Input, hearer: &Arc<H>) -> Result<Stream, String> {
    let (device, config) = (&input.device, &input.config);
    let stream = match config.sample_format() {
        SampleFormat::F32 => build::<f32, H>(device, config, hearer),
        SampleFormat::I16 => build::<i16, H>(device, config, hearer),
        SampleFormat::I32 => build::<i32, H>(device, config, hearer),
        SampleFormat::U16 => build::<u16, H>(device, config, hearer),
        SampleFormat::I8 => build::<i8, H>(device, config, hearer),
        SampleFormat::U8 => build::<u8, H>(device, config, hearer),
        SampleFormat::F64 => build::<f64, H>(device, config, hearer),
        other => return Err(format!("unsupported sample format {other}")),
    }?;
    stream.play().map_err(|error| error.to_string())?;
    Ok(Stream {
        _stream: stream,
        #[cfg(target_os = "macos")]
        _tap: input.tap,
    })
}

fn build<T, H: Hears>(
    device: &cpal::Device,
    config: &cpal::SupportedStreamConfig,
    hearer: &Arc<H>,
) -> Result<cpal::Stream, String>
where
    T: SizedSample,
    f32: FromSample<T>,
{
    let hearing = hearer.clone();
    let failing = hearer.clone();
    device
        .build_input_stream(
            config.config(),
            move |data: &[T], _: &_| hearing.heard(data),
            move |error: cpal::Error| {
                // A route that changed under the default device, a buffer late: the stream goes on
                if !matches!(
                    error.kind(),
                    cpal::ErrorKind::DeviceChanged | cpal::ErrorKind::Xrun | cpal::ErrorKind::RealtimeDenied
                ) {
                    failing.failed(error.to_string());
                }
            },
            None,
        )
        .map_err(|error| error.to_string())
}

pub fn devices() -> Devices {
    let host = cpal::default_host();
    let id = |device: &cpal::Device| device.id().ok().map(|id| id.to_string());
    let default_input = host.default_input_device().as_ref().and_then(id);
    let default_output = host.default_output_device().as_ref().and_then(id);
    let choices = |devices: Vec<cpal::Device>, default: &Option<String>| -> Vec<DeviceChoice> {
        devices
            .into_iter()
            .filter_map(|device| {
                let id = id(&device)?;
                let name = device.description().ok()?.name().to_string();
                Some(DeviceChoice {
                    default: default.as_ref() == Some(&id),
                    suggested: false,
                    id,
                    name,
                })
            })
            .collect()
    };
    // The app's own taps, while one records, are no microphone
    let inputs = host
        .input_devices()
        .map(|inputs| inputs.filter(|device| !is_tap(device)).collect())
        .unwrap_or_default();
    let outputs = host.output_devices().map(Iterator::collect).unwrap_or_default();
    let mut microphones = choices(inputs, &default_input);
    let mut outputs = choices(outputs, &default_output);
    suggest(&mut microphones, true);
    suggest(&mut outputs, false);
    Devices {
        microphones,
        outputs,
        computer_audio: computer_audio(),
    }
}

#[cfg(target_os = "macos")]
fn is_tap(device: &cpal::Device) -> bool {
    device
        .id()
        .is_ok_and(|id| id.to_string().contains(super::tap::ID_PREFIX))
}

#[cfg(not(target_os = "macos"))]
fn is_tap(_device: &cpal::Device) -> bool {
    false
}

/// Core Audio taps came with macOS 14.2, and record reliably from 14.6; the app links them weakly (build.rs)
#[cfg(target_os = "macos")]
pub(super) fn computer_audio() -> bool {
    let mut version = [0u8; 32];
    let mut length = version.len();
    let read = unsafe {
        libc::sysctlbyname(
            c"kern.osproductversion".as_ptr(),
            version.as_mut_ptr().cast(),
            &mut length,
            std::ptr::null_mut(),
            0,
        )
    };
    if read != 0 {
        return false;
    }
    let text = String::from_utf8_lossy(&version[..length.saturating_sub(1)]).to_string();
    let mut parts = text.split('.').map(|part| part.parse::<u32>().unwrap_or(0));
    let (major, minor) = (parts.next().unwrap_or(0), parts.next().unwrap_or(0));
    (major, minor) >= (14, 6)
}

#[cfg(not(target_os = "macos"))]
pub(super) fn computer_audio() -> bool {
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    fn choices(names: &[(&str, bool)]) -> Vec<DeviceChoice> {
        names
            .iter()
            .map(|(name, default)| DeviceChoice {
                id: name.to_string(),
                name: name.to_string(),
                default: *default,
                suggested: false,
            })
            .collect()
    }

    fn suggested(choices: &[DeviceChoice]) -> &str {
        &choices.iter().find(|choice| choice.suggested).unwrap().name
    }

    #[test]
    fn starts_with_a_real_microphone() {
        let mut windows = choices(&[
            ("Microfono (Voicemod Virtual Audio Device (WDM))", true),
            ("CABLE Output (VB-Audio Virtual Cable)", false),
            ("Microfono (Realtek(R) Audio)", false),
        ]);
        suggest(&mut windows, true);
        assert_eq!(suggested(&windows), "Microfono (Realtek(R) Audio)");

        let mut usual = choices(&[
            ("Headset (Logitech G435)", false),
            ("Microfono (Realtek(R) Audio)", true),
        ]);
        suggest(&mut usual, true);
        assert_eq!(
            suggested(&usual),
            "Microfono (Realtek(R) Audio)",
            "the system's, when it is real"
        );

        let mut only_virtual = choices(&[("Voicemod Virtual Audio Device", false)]);
        suggest(&mut only_virtual, true);
        assert_eq!(
            suggested(&only_virtual),
            "Voicemod Virtual Audio Device",
            "better than nothing"
        );

        let mut outputs = choices(&[
            ("Speakers (Realtek(R) Audio)", false),
            ("Line (Voicemod Virtual Audio Device)", true),
        ]);
        suggest(&mut outputs, false);
        assert_eq!(
            suggested(&outputs),
            "Line (Voicemod Virtual Audio Device)",
            "where the computer plays"
        );
    }

    #[test]
    fn the_systems_microphone_is_suggested_whenever_it_is_a_voice() {
        // As `suggested_microphone_id` takes it without listing the others
        for names in [
            [
                ("Voicemod Virtual Audio Device", false),
                ("Headset (Logitech G435)", true),
                ("Microfono (Realtek(R) Audio)", false),
            ],
            [
                ("Microfono (Realtek(R) Audio)", false),
                ("CABLE Output (VB-Audio Virtual Cable)", false),
                ("Headset (Logitech G435)", true),
            ],
            [
                ("Headset (Logitech G435)", true),
                ("Microfono (Realtek(R) Audio)", false),
                ("BlackHole 2ch", false),
            ],
        ] {
            let mut microphones = choices(&names);
            suggest(&mut microphones, true);
            assert_eq!(suggested(&microphones), "Headset (Logitech G435)", "{names:?}");
        }
    }

    fn capture(rate: u32, channels: usize) -> Capture {
        Capture {
            kind: Kind::Microphone,
            rate,
            channels,
            gain: AtomicU32::new(1.0f32.to_bits()),
            heard: Mutex::new(Heard::default()),
        }
    }

    #[test]
    fn keeps_only_what_comes_while_recording() {
        let capture = capture(4, 1);
        capture.heard(&[0.5f32, -0.25]);
        assert_eq!(capture.heard.lock().unwrap().kept, 0);
        assert_eq!(capture.heard.lock().unwrap().peak, 0.5);
        capture.heard.lock().unwrap().keeping = true;
        capture.heard(&[0.1f32, 0.2, 0.3, 0.4, 0.5]);
        let heard = capture.heard.lock().unwrap();
        assert_eq!(heard.kept, 5);
        assert_eq!(
            heard.chunks,
            vec![vec![0.1, 0.2, 0.3, 0.4], vec![0.5]],
            "a chunk a second"
        );
    }

    #[test]
    fn puts_back_the_silence_a_loopback_skipped() {
        let capture = capture(1000, 2);
        {
            let mut heard = capture.heard.lock().unwrap();
            heard.keeping = true;
            heard.since = Some(Instant::now() - Duration::from_secs(1));
        }
        capture.heard(&[0.5f32; 20]);
        let heard = capture.heard.lock().unwrap();
        // A second's worth, the last of it what came
        assert!((1990..=2030).contains(&heard.kept), "{}", heard.kept);
        assert_eq!(heard.chunks.concat()[heard.kept - 1], 0.5);
        assert_eq!(heard.chunks.concat()[0], 0.0);
    }

    #[test]
    fn a_steady_source_gets_no_silence_added() {
        let capture = capture(1000, 1);
        {
            let mut heard = capture.heard.lock().unwrap();
            heard.keeping = true;
            heard.since = Some(Instant::now() - Duration::from_millis(50));
        }
        capture.heard(&[0.5f32; 40]);
        assert_eq!(
            capture.heard.lock().unwrap().kept,
            40,
            "within the tenth of a second it allows"
        );
    }

    #[test]
    fn reads_any_sample_format_with_its_gain() {
        let capture = capture(4, 1);
        capture.gain.store(0.5f32.to_bits(), Ordering::Relaxed);
        capture.heard.lock().unwrap().keeping = true;
        capture.heard(&[i16::MAX, i16::MIN / 2]);
        let samples = capture.heard.lock().unwrap().chunks.concat();
        assert!(
            (samples[0] - 0.5).abs() < 1e-3 && (samples[1] + 0.25).abs() < 1e-3,
            "{samples:?}"
        );
    }

    #[test]
    fn makes_stereo_at_the_sounds_rate() {
        let mono = capture(RATE, 1);
        assert_eq!(mono.recording(vec![0.1, 0.2]), vec![[0.1, 0.1], [0.2, 0.2]]);
        let slower = capture(RATE / 2, 2);
        assert_eq!(slower.recording(vec![0.0; 2000]).len(), 2000);
    }

    #[test]
    fn keeps_surround_as_stereo() {
        let surround = capture(4, 8);
        surround.heard.lock().unwrap().keeping = true;
        // Front, centre, low frequencies, back, sides
        surround.heard(&[0.1f32, 0.2, 0.0, 0.9, 0.2, 0.0, 0.0, 0.4]);
        let kept = surround.heard.lock().unwrap().chunks.concat();
        assert_eq!(kept.len(), 2, "two channels kept of eight");
        assert!((kept[0] - 0.2).abs() < 1e-6 && (kept[1] - 0.4).abs() < 1e-6, "{kept:?}");
        assert_eq!(stereo(&[0.1, 0.2, 0.4, 0.6]), [0.3, 0.5], "quadraphonic");
        let centre = stereo(&[0.0, 0.0, 1.0]);
        assert!((centre[0] - 0.707).abs() < 1e-6 && centre[0] == centre[1]);
    }

    #[test]
    fn mixes_without_clipping() {
        let quiet = mix(vec![vec![[0.2, 0.2]; 3], vec![[0.1, -0.1]; 2]]);
        assert_eq!(quiet.len(), 3);
        assert!((quiet[0][0] - 0.3).abs() < 1e-6 && (quiet[0][1] - 0.1).abs() < 1e-6);
        assert_eq!(quiet[2], [0.2, 0.2]);
        let loud = mix(vec![vec![[0.8, 0.0]], vec![[0.8, 0.4]]]);
        assert!((loud[0][0] - 0.99).abs() < 1e-6, "{loud:?}");
        assert!(mix(Vec::new()).is_empty());
    }
}
