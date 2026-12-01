//! The user's own sounds, recorded in the window's Sounds page (docs/project.md, section 8). Each keeps its whole
//! recording and the part of it that makes the sound, so it can be cut again. In Voicemod a sound goes to one of the
//! user's own soundboards through the bridge (src/voicemod_bridge.rs), from where pads and macros play it.

pub mod audio;
mod import;
mod pack;
pub mod pad;
pub mod quick;
pub mod recorder;
pub mod replay;
#[cfg(target_os = "macos")]
mod tap;

use crate::custom_pages::{Content, CustomPage, CustomPagesState, LibraryState};
use crate::knob::PressAction;
use crate::macros::{Macro, MacrosState, Step};
use crate::settings::{Settings, SettingsState};
use crate::voicemod::Voicemod;
use crate::voicemod_bridge::{NewSound, Refusal};
use audio::{Cut, Frame};
use base64::prelude::{BASE64_STANDARD, Engine};
use recorder::{Devices, Kind, Recorder, Source};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};
use tauri::{AppHandle, Emitter, Manager, State};

const FOLDER: &str = "own-sounds";
const LIST: &str = "sounds.json";
/// The latest recording, until saved as a sound
const RECORDING: &str = "recording.wav";
/// In characters
const MAX_NAME: usize = 40;
/// The overview each sound keeps for the list
const PEAKS: usize = 64;
/// The soundboard made for a user who has none
const SOUNDBOARD_NAME: &str = "Drezimo";
/// Voicemod sends its soundboards a moment after the bridge is found
const SOUNDBOARDS_WAIT: Duration = Duration::from_secs(10);
/// Voicemod just opened: its bridge is found a little after the Control API
const BRIDGE_WAIT: Duration = Duration::from_secs(15);
/// Long enough for Voicemod's list of soundboards to have one just made
const MADE_SHOWS: Duration = Duration::from_secs(30);

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OwnSound {
    pub id: String,
    pub name: String,
    /// When it was recorded, in milliseconds since 1970
    pub created: u64,
    /// The whole recording's, in seconds
    pub recorded: f32,
    pub cut: Cut,
    /// The sound's overview, 0 to 255
    pub peaks: Vec<u8>,
    /// Where it is in Voicemod, once sent
    pub voicemod: Option<InVoicemod>,
    /// Changed since it was sent: Voicemod has the sound as it was
    #[serde(default)]
    pub outdated: bool,
    /// To send once Voicemod is open
    #[serde(default)]
    pub pending: bool,
    #[serde(default)]
    pub origin: Origin,
    /// Made without the editor, as a replay, and not opened in it since
    #[serde(default)]
    pub fresh: bool,
    /// Recorded on a pad: where it goes once Voicemod has it
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<pad::Place>,
    /// Its pads' LED, unless the pad has its own
    #[serde(default)]
    pub colour: Option<[u8; 3]>,
    /// Its picture's checksum, the picture kept beside the sound
    #[serde(default)]
    pub picture: Option<String>,
}

/// How a sound was made
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Origin {
    #[default]
    Recorded,
    Replay,
    /// On an empty pad, held down
    Pad,
}

/// What saving a replay did
#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(tag = "outcome", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum ReplayOutcome {
    Saved {
        id: String,
        seconds: f32,
        sent: bool,
    },
    /// The replay is not on
    Off,
    /// Nothing but silence in its last seconds
    Silent,
    Failed,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct InVoicemod {
    pub id: String,
    pub soundboard: String,
}

/// Why a sound could not go to Voicemod
#[derive(Clone, Copy, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Failure {
    /// Voicemod is open but does not take sounds from the app: an update may have changed it
    NoBridge,
    /// The user has no soundboard of their own, and Voicemod did not make one
    NoSoundboard,
    Refused,
    NoAnswer,
    /// The sound's file is gone or damaged
    NoFile,
}

#[derive(Clone, Copy, Debug, PartialEq)]
enum Busy {
    Sending,
    Failed(Failure),
}

/// A sound as the window shows it
#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shown {
    #[serde(flatten)]
    sound: OwnSound,
    sending: bool,
    failure: Option<Failure>,
}

/// What the window saves from the editor
#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Edit {
    /// None for the latest recording
    pub sound: Option<String>,
    pub name: String,
    pub cut: Cut,
    pub to_voicemod: bool,
    /// An existing sound saved as another, which keeps the first as it was
    #[serde(default)]
    pub as_new: bool,
}

pub struct OwnSoundsState {
    sounds: Mutex<Vec<OwnSound>>,
    busy: Mutex<HashMap<String, Busy>>,
    recorder: Recorder,
    pad: pad::PadRecorder,
    /// A pack opened, until imported or closed
    pack: Mutex<Option<(u64, pack::Pack)>>,
    open: Mutex<Option<Opened>>,
    /// The soundboard made for the sounds, and when: one at a time, and Voicemod's list takes a moment to have it
    made: tokio::sync::Mutex<Option<(String, Instant)>>,
}

/// The recording the editor has open, read once for all its overviews and plays: by its sound, none for the latest
/// recording
type Opened = (Option<String>, Arc<Vec<Frame>>);

impl OwnSoundsState {
    fn get(&self, id: &str) -> Option<OwnSound> {
        self.sounds.lock().unwrap().iter().find(|sound| sound.id == id).cloned()
    }

    fn shown(&self) -> Vec<Shown> {
        let busy = self.busy.lock().unwrap();
        self.sounds
            .lock()
            .unwrap()
            .iter()
            .map(|sound| Shown {
                sound: sound.clone(),
                sending: busy.get(&sound.id) == Some(&Busy::Sending),
                failure: match busy.get(&sound.id) {
                    Some(Busy::Failed(failure)) => Some(*failure),
                    _ => None,
                },
            })
            .collect()
    }
}

pub fn load(app: &AppHandle) -> OwnSoundsState {
    let saved = folder(app).and_then(|folder| fs::read_to_string(folder.join(LIST)).ok());
    let sounds = match saved.map(|text| serde_json::from_str::<Vec<OwnSound>>(&text)) {
        Some(Ok(sounds)) => sounds,
        Some(Err(error)) => {
            crate::errors::log(format!("unreadable list of own sounds, starting without: {error}"));
            if let Some(folder) = folder(app) {
                let _ = fs::rename(folder.join(LIST), folder.join(LIST).with_extension("json.unreadable"));
            }
            Vec::new()
        }
        None => Vec::new(),
    };
    OwnSoundsState {
        sounds: Mutex::new(sounds),
        busy: Mutex::new(HashMap::new()),
        recorder: Recorder::default(),
        pad: pad::PadRecorder::default(),
        pack: Mutex::new(None),
        open: Mutex::new(None),
        made: tokio::sync::Mutex::new(None),
    }
}

fn folder(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_local_data_dir().ok()?.join(FOLDER))
}

fn file(app: &AppHandle, sound: Option<&str>) -> Result<PathBuf, String> {
    let folder = folder(app).ok_or("no data folder")?;
    Ok(match sound {
        Some(id) => folder.join(format!("{id}.wav")),
        None => folder.join(RECORDING),
    })
}

fn save_list(app: &AppHandle, sounds: &[OwnSound]) -> Result<(), String> {
    // One at a time: two saves at once would share the file written aside
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = folder(app).ok_or("no data folder")?;
    fs::create_dir_all(&folder).map_err(|error| crate::errors::in_english(&error))?;
    let text = serde_json::to_string_pretty(sounds).map_err(|error| error.to_string())?;
    let written = folder.join(LIST).with_extension("json.new");
    fs::write(&written, text).map_err(|error| crate::errors::in_english(&error))?;
    fs::rename(&written, folder.join(LIST)).map_err(|error| crate::errors::in_english(&error))
}

/// Changes the list, saves it and shows it
fn change(app: &AppHandle, changing: impl FnOnce(&mut Vec<OwnSound>)) -> Result<(), String> {
    let state = app.state::<OwnSoundsState>();
    let sounds = {
        let mut sounds = state.sounds.lock().unwrap();
        changing(&mut sounds);
        sounds.clone()
    };
    show(app);
    save_list(app, &sounds).inspect_err(|error| crate::errors::log(format!("cannot save the own sounds: {error}")))
}

fn show(app: &AppHandle) {
    let _ = app.emit("own-sounds", app.state::<OwnSoundsState>().shown());
}

fn set_busy(app: &AppHandle, id: &str, busy: Option<Busy>) {
    {
        let state = app.state::<OwnSoundsState>();
        let mut all = state.busy.lock().unwrap();
        match busy {
            Some(busy) => all.insert(id.to_string(), busy),
            None => all.remove(id),
        };
    }
    show(app);
}

fn read(app: &AppHandle, sound: Option<&str>) -> Result<Vec<Frame>, String> {
    let bytes = fs::read(file(app, sound)?).map_err(|error| crate::errors::in_english(&error))?;
    audio::read_wav(&bytes)
}

/// As `read`, kept for the next time while the editor has it open
fn read_open(app: &AppHandle, sound: Option<&str>) -> Result<Arc<Vec<Frame>>, String> {
    if let Some(frames) = opened(app, sound) {
        return Ok(frames);
    }
    let frames = Arc::new(read(app, sound)?);
    *app.state::<OwnSoundsState>().open.lock().unwrap() = Some((sound.map(str::to_string), frames.clone()));
    Ok(frames)
}

/// As `read`, from the editor's if it has it open, without keeping it otherwise
fn read_once(app: &AppHandle, sound: Option<&str>) -> Result<Arc<Vec<Frame>>, String> {
    match opened(app, sound) {
        Some(frames) => Ok(frames),
        None => read(app, sound).map(Arc::new),
    }
}

fn opened(app: &AppHandle, sound: Option<&str>) -> Option<Arc<Vec<Frame>>> {
    let state = app.state::<OwnSoundsState>();
    let open = state.open.lock().unwrap();
    open.as_ref()
        .filter(|(opened, _)| opened.as_deref() == sound)
        .map(|(_, frames)| frames.clone())
}

/// The recording kept open changed or went
fn forget_open(app: &AppHandle) {
    *app.state::<OwnSoundsState>().open.lock().unwrap() = None;
}

/// Nobody sees the window: the sources stop, and what the editor had open goes. A recording going on is kept as the
/// latest recording, and the page told with `recording-kept`: its length, or none if it had nothing or could not be
/// written
pub fn window_closed(app: &AppHandle) {
    forget_open(app);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let Some(frames) = stop_and_close(&app) else {
            return;
        };
        let seconds = if frames.is_empty() {
            None
        } else {
            keep_recording(&app, &frames)
                .inspect_err(|error| crate::errors::log(format!("cannot keep a recording: {error}")))
                .ok()
        };
        let _ = app.emit("recording-kept", seconds);
    });
}

/// Closes the recorder: what it recorded since Record, if it was recording
fn stop_and_close(app: &AppHandle) -> Option<Vec<Frame>> {
    let recorder = &app.state::<OwnSoundsState>().recorder;
    let recorded = recorder.stop();
    recorder.close();
    recorded
}

/// Writes a recording as the latest one, for the editor: its length in seconds
fn keep_recording(app: &AppHandle, frames: &[Frame]) -> Result<f32, String> {
    let path = file(app, None)?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    }
    fs::write(&path, audio::wav(frames)).map_err(|error| crate::errors::in_english(&error))?;
    forget_open(app);
    Ok(audio::seconds(frames))
}

fn new_id() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    format!("own-{:x}", now.as_nanos())
}

fn now_millis() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|now| now.as_millis() as u64)
        .unwrap_or_default()
}

/// Runs heavy work away from the async runtime's threads
async fn blocking<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(work)
        .await
        .map_err(|error| error.to_string())
}

#[tauri::command]
pub async fn recording_devices() -> Result<Devices, String> {
    blocking(recorder::devices).await
}

/// Starts the sources for the meters: those that cannot start, with the system's reason
#[tauri::command]
pub async fn open_recorder(app: AppHandle, sources: Vec<Source>) -> Result<Vec<(Kind, String)>, String> {
    blocking(move || app.state::<OwnSoundsState>().recorder.open(Some(&app), &sources)).await
}

#[tauri::command]
pub fn set_recorder_gain(state: State<OwnSoundsState>, kind: Kind, gain: f32) {
    state.recorder.set_gain(kind, gain);
}

#[tauri::command]
pub fn start_recording(state: State<OwnSoundsState>) -> bool {
    state.recorder.record()
}

/// The recording's length in seconds, kept until saved or recorded again
#[tauri::command]
pub async fn stop_recording(app: AppHandle) -> Result<f32, String> {
    blocking(move || {
        let frames = app
            .state::<OwnSoundsState>()
            .recorder
            .stop()
            .filter(|frames| !frames.is_empty())
            .ok_or("nothing recorded")?;
        keep_recording(&app, &frames)
    })
    .await?
}

/// A file opened in the window, kept as the latest recording for the editor
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Imported {
    pub seconds: f32,
    /// The file's, without its extension
    pub name: String,
    /// Only its first minutes were kept
    pub cut_short: bool,
}

#[tauri::command]
pub async fn import_sound_file(app: AppHandle, path: String) -> Result<Imported, String> {
    blocking(move || {
        let path = PathBuf::from(path);
        keep_imported(&app, decode_file(&path)?, &path)
    })
    .await?
}

/// A file dropped on the window, its bytes as the body and its name in the `name` header
#[tauri::command]
pub async fn import_sound_data(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<Imported, String> {
    let (bytes, path) = dropped(&request)?;
    blocking(move || keep_imported(&app, decode_dropped(bytes, &path)?, &path)).await?
}

/// One of several files picked at once, straight into the list as a new sound, trimmed to where it is heard and not
/// sent; `untitled` names it if its file has no name. Whether only its first minutes were kept.
#[tauri::command]
pub async fn add_sound_file(app: AppHandle, path: String, untitled: String) -> Result<bool, String> {
    blocking(move || {
        let path = PathBuf::from(path);
        add_imported(&app, decode_file(&path)?, &path, untitled)
    })
    .await?
}

/// As `add_sound_file`, for a file dropped: sent as to `import_sound_data`, with `untitled` in a header too
#[tauri::command]
pub async fn add_sound_data(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<bool, String> {
    let (bytes, path) = dropped(&request)?;
    let untitled = header(&request, "untitled");
    blocking(move || add_imported(&app, decode_dropped(bytes, &path)?, &path, untitled)).await?
}

fn decode_file(path: &Path) -> Result<import::Decoded, String> {
    let file = fs::File::open(path).map_err(|error| crate::errors::in_english(&error))?;
    let extension = path.extension().and_then(|extension| extension.to_str());
    import::decode(Box::new(file), extension).map_err(String::from)
}

/// A file dropped: its bytes, and its name as a path
fn dropped(request: &tauri::ipc::Request<'_>) -> Result<(Vec<u8>, PathBuf), String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(import::UNSUPPORTED.into());
    };
    Ok((bytes.clone(), PathBuf::from(header(request, "name"))))
}

fn decode_dropped(bytes: Vec<u8>, path: &Path) -> Result<import::Decoded, String> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    import::decode(Box::new(std::io::Cursor::new(bytes)), extension).map_err(String::from)
}

fn keep_imported(app: &AppHandle, decoded: import::Decoded, path: &Path) -> Result<Imported, String> {
    Ok(Imported {
        seconds: keep_recording(app, &decoded.frames)?,
        name: name_of(path),
        cut_short: decoded.cut_short,
    })
}

fn add_imported(app: &AppHandle, decoded: import::Decoded, path: &Path, untitled: String) -> Result<bool, String> {
    let (start, end) = audio::loud_span(&decoded.frames).ok_or(import::SILENT)?;
    let cut = Cut {
        start,
        end,
        fade: true,
        even: true,
    };
    let name = Some(name_of(path)).filter(|name| !name.is_empty()).unwrap_or(untitled);
    add_sound(app, &decoded.frames, name, cut, Origin::Recorded)?;
    Ok(decoded.cut_short)
}

/// A file's name without its extension, as long as a sound's can be
fn name_of(path: &Path) -> String {
    path.file_stem()
        .and_then(|stem| stem.to_str())
        .unwrap_or_default()
        .trim()
        .chars()
        .take(MAX_NAME)
        .collect()
}

/// A header the window sent, as `encodeURIComponent` writes it
fn header(request: &tauri::ipc::Request<'_>, name: &str) -> String {
    request
        .headers()
        .get(name)
        .and_then(|value| value.to_str().ok())
        .map(percent_decoded)
        .unwrap_or_default()
}

/// The window sends a file's name as `encodeURIComponent` does, headers being ASCII
fn percent_decoded(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut decoded = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let escaped = (bytes[index] == b'%')
            .then(|| text.get(index + 1..index + 3))
            .flatten()
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match escaped {
            Some(byte) => {
                decoded.push(byte);
                index += 3;
            }
            None => {
                decoded.push(bytes[index]);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&decoded).into_owned()
}

/// The recorder left: a recording going on is kept as if stopped, its length in seconds
#[tauri::command]
pub async fn close_recorder(app: AppHandle) -> Result<Option<f32>, String> {
    blocking(move || match stop_and_close(&app) {
        Some(frames) if !frames.is_empty() => keep_recording(&app, &frames).map(Some),
        _ => Ok(None),
    })
    .await?
}

/// The editor closed: what it had open goes
#[tauri::command]
pub fn close_sound(app: AppHandle) {
    forget_open(&app);
}

#[tauri::command]
pub fn own_sounds(state: State<OwnSoundsState>) -> Vec<Shown> {
    state.shown()
}

/// The overview of a stretch of the recording, from `from` to `to` seconds, for the editor: `sound` none for the latest
/// recording
#[tauri::command]
pub async fn sound_peaks(
    app: AppHandle,
    sound: Option<String>,
    from: f32,
    to: f32,
    count: usize,
) -> Result<Vec<u8>, String> {
    blocking(move || {
        let frames = read_open(&app, sound.as_deref())?;
        let at = |seconds: f32| ((seconds.max(0.0) * audio::RATE as f32) as usize).min(frames.len());
        let (from, to) = (at(from), at(to));
        Ok(audio::peaks(&frames[from.min(to)..to], count.min(4000)))
    })
    .await?
}

/// Where the sound is heard, in seconds, for the editor's Trim the silence: none when the recording is all silence
#[tauri::command]
pub async fn loud_span_of(app: AppHandle, sound: Option<String>) -> Result<Option<(f32, f32)>, String> {
    blocking(move || Ok(audio::loud_span(&read_open(&app, sound.as_deref())?))).await?
}

/// The cut part as a WAV file, to hear it
#[tauri::command]
pub async fn sound_audio(app: AppHandle, sound: Option<String>, cut: Cut) -> Result<tauri::ipc::Response, String> {
    blocking(move || {
        let frames = read_once(&app, sound.as_deref())?;
        Ok(tauri::ipc::Response::new(audio::wav(&audio::render(&frames, &cut))))
    })
    .await?
}

/// Saves a new sound from the latest recording, or a sound cut again; then sends it to Voicemod if asked. Its id.
#[tauri::command]
pub async fn save_own_sound(app: AppHandle, edit: Edit) -> Result<String, String> {
    let name: String = edit.name.trim().chars().take(MAX_NAME).collect();
    if name.is_empty() {
        return Err("no name".into());
    }
    let reading = app.clone();
    let source = edit.sound.clone();
    let frames = blocking(move || read_once(&reading, source.as_deref())).await??;
    let cut = Cut {
        start: edit.cut.start.clamp(0.0, audio::seconds(&frames)),
        end: edit.cut.end.clamp(0.0, audio::seconds(&frames)),
        ..edit.cut
    };
    if cut.end - cut.start < 0.05 {
        return Err("too short".into());
    }
    let peaks = audio::peaks(&audio::render(&frames, &cut), PEAKS);
    let id = match &edit.sound {
        Some(id) if edit.as_new => {
            let copied = new_id();
            fs::copy(file(&app, Some(id))?, file(&app, Some(&copied))?)
                .map_err(|error| crate::errors::in_english(&error))?;
            let first = app.state::<OwnSoundsState>().get(id);
            // Its look goes with it
            let copy_picture = || -> Result<u64, String> {
                let from = file(&app, Some(id))?.with_extension("png");
                fs::copy(from, file(&app, Some(&copied))?.with_extension("png")).map_err(|error| error.to_string())
            };
            let picture = first
                .as_ref()
                .and_then(|first| first.picture.clone())
                .filter(|_| copy_picture().is_ok());
            let sound = OwnSound {
                id: copied.clone(),
                name,
                created: now_millis(),
                recorded: audio::seconds(&frames),
                cut,
                peaks,
                voicemod: None,
                outdated: false,
                pending: false,
                origin: first.as_ref().map_or(Origin::Recorded, |first| first.origin),
                fresh: false,
                place: None,
                colour: first.as_ref().and_then(|first| first.colour),
                picture,
            };
            change(&app, |sounds| sounds.insert(0, sound))?;
            copied
        }
        Some(id) => {
            // Saved again, it is tried again: the window no longer shows why it failed
            let state = app.state::<OwnSoundsState>();
            let mut busy = state.busy.lock().unwrap();
            if matches!(busy.get(id), Some(Busy::Failed(_))) {
                busy.remove(id);
            }
            drop(busy);
            change(&app, |sounds| {
                if let Some(sound) = sounds.iter_mut().find(|sound| &sound.id == id) {
                    sound.outdated |= sound.voicemod.is_some() && (sound.cut != cut || sound.name != name);
                    sound.name = name;
                    sound.cut = cut;
                    sound.peaks = peaks;
                    sound.fresh = false;
                }
            })?;
            id.clone()
        }
        None => {
            let id = new_id();
            fs::rename(file(&app, None)?, file(&app, Some(&id))?).map_err(|error| crate::errors::in_english(&error))?;
            forget_open(&app);
            let sound = OwnSound {
                id: id.clone(),
                name,
                created: now_millis(),
                recorded: audio::seconds(&frames),
                cut,
                peaks,
                voicemod: None,
                outdated: false,
                pending: false,
                origin: Origin::Recorded,
                fresh: false,
                place: None,
                colour: None,
                picture: None,
            };
            change(&app, |sounds| sounds.insert(0, sound))?;
            crate::wrapped::count(&app, crate::stats::Event::Recorded);
            id
        }
    };
    let needs_sending = app
        .state::<OwnSoundsState>()
        .get(&id)
        .is_some_and(|sound| sound.voicemod.is_none() || sound.outdated);
    if edit.to_voicemod && needs_sending {
        let sending = app.clone();
        let sound = id.clone();
        tauri::async_runtime::spawn(async move { send(&sending, &sound).await });
    }
    Ok(id)
}

/// The editor opened a sound: it is no longer new
#[tauri::command]
pub fn seen_own_sound(app: AppHandle, id: String) {
    let fresh = app.state::<OwnSoundsState>().get(&id).is_some_and(|sound| sound.fresh);
    if fresh {
        let _ = change(&app, |sounds| {
            if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
                sound.fresh = false;
            }
        });
    }
}

/// Saves the replay's last seconds as a new sound, the silence at both ends cut off, and sends it to Voicemod if the
/// settings say so
pub async fn save_replay(app: &AppHandle) -> ReplayOutcome {
    let settings = app.state::<crate::settings::SettingsState>().get().replay;
    let taking = app.clone();
    let Ok(Some(frames)) = blocking(move || taking.state::<replay::Replay>().take()).await else {
        return ReplayOutcome::Off;
    };
    let Some((start, end)) = audio::loud_span(&frames) else {
        return ReplayOutcome::Silent;
    };
    let name = format!("Replay {}", chrono::Local::now().format("%H:%M"));
    let cut = Cut {
        start,
        end,
        fade: true,
        even: true,
    };
    let adding = app.clone();
    let added = blocking(move || add_sound(&adding, &frames, name, cut, Origin::Replay)).await;
    let id = match added {
        Ok(Ok(id)) => id,
        Ok(Err(error)) | Err(error) => {
            crate::errors::log(format!("cannot save the replay: {error}"));
            return ReplayOutcome::Failed;
        }
    };
    if settings.send {
        let sending = app.clone();
        let sound = id.clone();
        tauri::async_runtime::spawn(async move { send(&sending, &sound).await });
    }
    ReplayOutcome::Saved {
        id,
        seconds: end - start,
        sent: settings.send,
    }
}

/// A new sound from a whole recording, first in the list: its id
fn add_sound(app: &AppHandle, frames: &[Frame], name: String, cut: Cut, origin: Origin) -> Result<String, String> {
    let id = new_id();
    let path = file(app, Some(&id))?;
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    }
    fs::write(&path, audio::wav(frames)).map_err(|error| crate::errors::in_english(&error))?;
    let sound = OwnSound {
        id: id.clone(),
        name: name.chars().take(MAX_NAME).collect(),
        created: now_millis(),
        recorded: audio::seconds(frames),
        cut,
        peaks: audio::peaks(&audio::render(frames, &cut), PEAKS),
        voicemod: None,
        outdated: false,
        pending: false,
        origin,
        fresh: true,
        place: None,
        colour: None,
        picture: None,
    };
    change(app, |sounds| sounds.insert(0, sound))?;
    Ok(id)
}

#[tauri::command]
pub async fn send_own_sound(app: AppHandle, id: String) {
    send(&app, &id).await;
}

/// Sends a sound to Voicemod, in place of the one it was there; while Voicemod is closed it waits to be sent
async fn send(app: &AppHandle, id: &str) {
    let state = app.state::<OwnSoundsState>();
    let Some(sound) = state.get(id) else { return };
    {
        let mut busy = state.busy.lock().unwrap();
        if busy.get(id) == Some(&Busy::Sending) {
            return;
        }
        busy.insert(id.to_string(), Busy::Sending);
    }
    show(app);
    let voicemod = app.state::<Voicemod>().inner().clone();
    if !bridge_ready(app, &voicemod).await {
        if voicemod_open(app) {
            set_busy(app, id, Some(Busy::Failed(Failure::NoBridge)));
        } else {
            let _ = change(app, |sounds| set_pending(sounds, id, true));
            set_busy(app, id, None);
        }
        return;
    }
    let result = match soundboard(app, &voicemod).await {
        Some(soundboard) => add(app, &voicemod, &sound, soundboard).await,
        None => Err(Failure::NoSoundboard),
    };
    let added = match result {
        Ok(added) => added,
        // Voicemod closed on the way: it goes once Voicemod opens again
        Err(Failure::NoBridge) if !voicemod_open(app) => {
            let _ = change(app, |sounds| set_pending(sounds, id, true));
            set_busy(app, id, None);
            return;
        }
        Err(failure) => {
            let _ = change(app, |sounds| set_pending(sounds, id, false));
            set_busy(app, id, Some(Busy::Failed(failure)));
            return;
        }
    };
    // The user may have changed or deleted it while it went
    let mut there = false;
    let mut changed = false;
    let mut place = None;
    let _ = change(app, |sounds| {
        if let Some(stored) = sounds.iter_mut().find(|stored| stored.id == id) {
            there = true;
            changed = stored.cut != sound.cut || stored.name != sound.name;
            stored.voicemod = Some(added.clone());
            stored.outdated = changed;
            stored.pending = false;
            place = stored.place.take();
        }
    });
    set_busy(app, id, None);
    if !there {
        if voicemod.remove_sound(&added.id, &added.soundboard).await.is_err() {
            crate::errors::log("cannot remove a deleted own sound from Voicemod");
        }
        return;
    }
    if let Some(place) = place {
        pad::put_on_pad(app, &place, &added.id, &sound.name, sound.colour);
    }
    if let Some(old) = sound.voicemod.clone().filter(|old| old.id != added.id) {
        replace_in_pads(app, &old.id, Some((&added.id, &sound.name)));
        if voicemod.remove_sound(&old.id, &old.soundboard).await.is_err() {
            crate::errors::log("cannot remove a sound's old copy from Voicemod");
        }
    }
    if changed {
        Box::pin(send(app, id)).await;
    }
}

fn voicemod_open(app: &AppHandle) -> bool {
    app.state::<Mutex<crate::device::Status>>().lock().unwrap().voicemod == crate::voicemod::VoicemodStatus::Connected
}

/// Whether Voicemod's bridge takes sounds, given a moment when Voicemod has just opened
async fn bridge_ready(app: &AppHandle, voicemod: &Voicemod) -> bool {
    let waiting = Instant::now();
    while !voicemod.takes_sounds() {
        if !voicemod_open(app) || waiting.elapsed() > BRIDGE_WAIT {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    true
}

fn set_pending(sounds: &mut [OwnSound], id: &str, pending: bool) {
    if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
        sound.pending = pending;
    }
}

async fn add(
    app: &AppHandle,
    voicemod: &Voicemod,
    sound: &OwnSound,
    soundboard: String,
) -> Result<InVoicemod, Failure> {
    let reading = app.clone();
    let (id, cut) = (sound.id.clone(), sound.cut);
    let data = blocking(move || {
        let frames = read(&reading, Some(&id))?;
        let wav = audio::wav(&audio::render(&frames, &cut));
        Ok::<_, String>(format!("data:audio/wav;base64,{}", BASE64_STANDARD.encode(wav)))
    })
    .await
    .and_then(|data| data)
    .map_err(|error| {
        crate::errors::log(format!("cannot read an own sound: {error}"));
        Failure::NoFile
    })?;
    let new = NewSound {
        name: sound.name.clone(),
        file_type: "wav",
        data,
        soundboard: soundboard.clone(),
    };
    match voicemod.add_sound(new).await {
        Ok(id) => Ok(InVoicemod { id, soundboard }),
        Err(refusal) => {
            crate::errors::log(format!("Voicemod did not take an own sound: {refusal:?}"));
            Err(match refusal {
                Refusal::Away => Failure::NoBridge,
                Refusal::Refused(_) => Failure::Refused,
                Refusal::NoAnswer => Failure::NoAnswer,
            })
        }
    }
}

/// The user's own soundboard in Voicemod, made if there is none
async fn soundboard(app: &AppHandle, voicemod: &Voicemod) -> Option<String> {
    let state = app.state::<OwnSoundsState>();
    let mut made = state.made.lock().await;
    let waiting = Instant::now();
    loop {
        let (known, own) = {
            let library = app.state::<LibraryState>();
            let library = library.0.lock().unwrap();
            (library.has_soundboards(), library.own_soundboards())
        };
        if let Some(first) = own.into_iter().next() {
            return Some(first);
        }
        if let Some((id, at)) = made.as_ref()
            && at.elapsed() < MADE_SHOWS
        {
            return Some(id.clone());
        }
        if known || waiting.elapsed() > SOUNDBOARDS_WAIT {
            break;
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    let id = voicemod
        .make_soundboard(SOUNDBOARD_NAME)
        .await
        .inspect_err(|refusal| crate::errors::log(format!("Voicemod did not make a soundboard: {refusal:?}")))
        .ok()?;
    *made = Some((id.clone(), Instant::now()));
    Some(id)
}

/// The bridge is there: the sounds saved while Voicemod was closed go now
pub fn voicemod_ready(app: &AppHandle) {
    let waiting: Vec<String> = app
        .state::<OwnSoundsState>()
        .sounds
        .lock()
        .unwrap()
        .iter()
        .filter(|sound| sound.pending)
        .map(|sound| sound.id.clone())
        .collect();
    if waiting.is_empty() {
        return;
    }
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        for id in waiting {
            send(&app, &id).await;
        }
    });
}

/// Why a sound could not be deleted
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotDeleted {
    /// Voicemod is closed, or does not take changes from the app: it would keep the sound
    VoicemodAway,
    Refused,
}

/// Deletes a sound, and its copy in Voicemod if asked, with the pads that play it
#[tauri::command]
pub async fn delete_own_sound(app: AppHandle, id: String, from_voicemod: bool) -> Result<(), NotDeleted> {
    let Some(sound) = app.state::<OwnSoundsState>().get(&id) else {
        return Ok(());
    };
    if from_voicemod && let Some(copy) = &sound.voicemod {
        let voicemod = app.state::<Voicemod>().inner().clone();
        if !voicemod.takes_sounds() {
            return Err(NotDeleted::VoicemodAway);
        }
        match voicemod.remove_sound(&copy.id, &copy.soundboard).await {
            Ok(()) => replace_in_pads(&app, &copy.id, None),
            Err(Refusal::Away) => return Err(NotDeleted::VoicemodAway),
            Err(_) => return Err(NotDeleted::Refused),
        }
    }
    let _ = change(&app, |sounds| sounds.retain(|sound| sound.id != id));
    app.state::<OwnSoundsState>().busy.lock().unwrap().remove(&id);
    forget_open(&app);
    if let Ok(path) = file(&app, Some(&id)) {
        let _ = fs::remove_file(path.with_extension("png"));
        let _ = fs::remove_file(path);
    }
    Ok(())
}

/// The pad a sound not in Voicemod yet goes on once there. One that got there meanwhile goes on it now: the pad it went
/// on, none while it waits.
#[tauri::command]
pub fn set_own_sound_place(app: AppHandle, id: String, place: pad::Place) -> Result<Option<u8>, String> {
    let mut there = None;
    change(&app, |sounds| {
        if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
            match &sound.voicemod {
                Some(copy) => there = Some((copy.id.clone(), sound.name.clone(), sound.colour)),
                None => sound.place = Some(place.clone()),
            }
        }
    })?;
    Ok(there.and_then(|(copy, name, colour)| pad::put_on_pad(&app, &place, &copy, &name, colour)))
}

#[tauri::command]
pub fn set_own_sound_colour(app: AppHandle, id: String, colour: Option<[u8; 3]>) -> Result<(), String> {
    let before = app.state::<OwnSoundsState>().get(&id);
    change(&app, |sounds| {
        if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
            sound.colour = colour;
        }
    })?;
    // Its pads follow, but for one given a colour of its own
    let Some((old, in_voicemod)) = before.and_then(|sound| Some((sound.colour, sound.voicemod?.id))) else {
        return Ok(());
    };
    let mut pages = app.state::<CustomPagesState>().get();
    let mut changed = false;
    for pad in pages.iter_mut().flat_map(|page| page.pads.iter_mut()).flatten() {
        let plays_it = matches!(&pad.content, Content::Sound { id, .. } if *id == in_voicemod);
        if plays_it && (pad.colour.is_none() || pad.colour == old) && pad.colour != colour {
            pad.colour = colour;
            changed = true;
        }
    }
    if changed {
        crate::custom_pages::apply(&app, pages)?;
    }
    Ok(())
}

/// A picture for the sound, as a PNG the window made square and small, in the body and its sound in the `id` header;
/// an empty body takes it away
#[tauri::command]
pub fn set_own_sound_picture(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<(), String> {
    let id = request
        .headers()
        .get("id")
        .and_then(|id| id.to_str().ok())
        .filter(|id| app.state::<OwnSoundsState>().get(id).is_some())
        .ok_or("no such sound")?
        .to_string();
    let tauri::ipc::InvokeBody::Raw(png) = request.body() else {
        return Err("not a picture".into());
    };
    keep_picture(&app, &id, png)
}

fn keep_picture(app: &AppHandle, id: &str, png: &[u8]) -> Result<(), String> {
    if !png.is_empty() && !png.starts_with(b"\x89PNG") {
        return Err("not a picture".into());
    }
    let path = file(app, Some(id))?.with_extension("png");
    let checksum = if png.is_empty() {
        let _ = fs::remove_file(&path);
        None
    } else {
        fs::write(&path, png).map_err(|error| crate::errors::in_english(&error))?;
        Some(format!("{:x}", md5::compute(png)))
    };
    change(app, |sounds| {
        if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
            sound.picture = checksum;
        }
    })
}

/// Writes the sounds picked as a pack, where the user picked: how many went in
#[tauri::command]
pub async fn export_pack(app: AppHandle, ids: Vec<String>, path: String) -> Result<usize, String> {
    blocking(move || pack::write(&app, &ids, &PathBuf::from(path))).await?
}

/// A pack opened, by its token: the window imports or closes the one it shows, not one opened after it
#[derive(Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct OpenedPack {
    token: u64,
    #[serde(flatten)]
    summary: pack::Summary,
}

#[tauri::command]
pub async fn open_pack_file(app: AppHandle, path: String) -> Result<OpenedPack, String> {
    let bytes = blocking(move || {
        let size = fs::metadata(&path)
            .map_err(|error| crate::errors::in_english(&error))?
            .len();
        if size > pack::MAX_PACK {
            return Err(pack::TOO_BIG.to_string());
        }
        fs::read(&path).map_err(|error| crate::errors::in_english(&error))
    })
    .await??;
    open_pack(app, bytes).await
}

/// A pack dropped on the window, its bytes as the body
#[tauri::command]
pub async fn open_pack_data(app: AppHandle, request: tauri::ipc::Request<'_>) -> Result<OpenedPack, String> {
    let tauri::ipc::InvokeBody::Raw(bytes) = request.body() else {
        return Err(pack::NOT_A_PACK.into());
    };
    open_pack(app, bytes.clone()).await
}

/// Reads a pack and keeps it for `import_pack`, in place of one opened before: what it has
async fn open_pack(app: AppHandle, bytes: Vec<u8>) -> Result<OpenedPack, String> {
    static OPENED: AtomicU64 = AtomicU64::new(0);
    let token = OPENED.fetch_add(1, Ordering::SeqCst) + 1;
    blocking(move || {
        let read = pack::read(bytes).map_err(String::from)?;
        let summary = read.summary(&app);
        *app.state::<OwnSoundsState>().pack.lock().unwrap() = Some((token, read));
        Ok(OpenedPack { token, summary })
    })
    .await?
}

/// The pack `token`, out of the state, if it is still the one kept
fn take_pack(app: &AppHandle, token: u64) -> Option<pack::Pack> {
    let state = app.state::<OwnSoundsState>();
    let mut kept = state.pack.lock().unwrap();
    match kept.take() {
        Some((kept_token, opened)) if kept_token == token => Some(opened),
        other => {
            *kept = other;
            None
        }
    }
}

/// Adds a pack opened, and sends its sounds to Voicemod if asked: how many were added
#[tauri::command]
pub async fn import_pack(app: AppHandle, token: u64, send_them: bool) -> Result<usize, String> {
    let adding = app.clone();
    let added = blocking(move || take_pack(&adding, token).map(|opened| opened.import(&adding)))
        .await?
        .ok_or(pack::NOT_A_PACK)?;
    let count = added.len();
    if send_them {
        tauri::async_runtime::spawn(async move {
            for id in added {
                send(&app, &id).await;
            }
        });
    }
    Ok(count)
}

#[tauri::command]
pub fn close_pack(app: AppHandle, token: u64) {
    take_pack(&app, token);
}

/// A sound's picture, for the window's pad-image://localhost/own/<id>/<checksum>
pub fn picture(app: &AppHandle, id: &str, checksum: &str) -> Option<Vec<u8>> {
    let sound = app.state::<OwnSoundsState>().get(id)?;
    if sound.picture.as_deref() != Some(checksum) {
        return None;
    }
    fs::read(file(app, Some(id)).ok()?.with_extension("png")).ok()
}

/// Writes the sound, as cut, where the user picked
#[tauri::command]
pub async fn export_own_sound(app: AppHandle, id: String, path: String) -> Result<(), String> {
    let cut = app.state::<OwnSoundsState>().get(&id).ok_or("no such sound")?.cut;
    blocking(move || {
        let frames = read(&app, Some(&id))?;
        fs::write(path, audio::wav(&audio::render(&frames, &cut))).map_err(|error| crate::errors::in_english(&error))
    })
    .await?
}

/// Points the pads, macros, knob gestures and wheel slices that play a sound in Voicemod, or pick it at random, to its
/// new copy, or clears the pads that play it when it is gone
fn replace_in_pads(app: &AppHandle, old: &str, new: Option<(&str, &str)>) {
    let mut pages = app.state::<CustomPagesState>().get();
    if replace_in_pages(&mut pages, old, new) {
        let _ = crate::custom_pages::apply(app, pages);
    }
    let Some((new_id, new_name)) = new else { return };
    let mut macros = app.state::<MacrosState>().get();
    if replace_in_macros(&mut macros, old, new_id, new_name) {
        let _ = crate::macros::apply(app, macros);
    }
    let mut settings = app.state::<SettingsState>().get();
    if replace_in_settings(&mut settings, old, new_id, new_name) {
        let _ = crate::settings::apply(app, settings);
    }
}

/// Whether a page changed
fn replace_in_pages(pages: &mut [CustomPage], old: &str, new: Option<(&str, &str)>) -> bool {
    let mut changed = false;
    for slot in pages.iter_mut().flat_map(|page| page.pads.iter_mut()) {
        let Some(pad) = slot else { continue };
        match &mut pad.content {
            Content::Sound { id, name } if id == old => {
                changed = true;
                match new {
                    Some((new_id, new_name)) => {
                        *id = new_id.to_string();
                        *name = new_name.to_string();
                    }
                    None => *slot = None,
                }
            }
            Content::Task { task } => {
                if let Some((new_id, new_name)) = new {
                    changed |= task.replace_sound(old, new_id, new_name);
                }
            }
            _ => {}
        }
    }
    changed
}

/// Whether a macro changed
fn replace_in_macros(macros: &mut [Macro], old: &str, new_id: &str, new_name: &str) -> bool {
    let mut changed = false;
    for one in macros {
        let timed = one
            .timeline
            .iter_mut()
            .flat_map(|timeline| timeline.actions.iter_mut().map(|action| &mut action.step));
        for step in one.steps.iter_mut().chain(timed) {
            match step {
                Step::Sound { id, name, .. } if id == old => {
                    *id = new_id.to_string();
                    *name = new_name.to_string();
                    changed = true;
                }
                Step::Task { task } => changed |= task.replace_sound(old, new_id, new_name),
                _ => {}
            }
        }
        for clip in one.timeline.iter_mut().flat_map(|timeline| timeline.clips.iter_mut()) {
            if clip.id == old {
                clip.id = new_id.to_string();
                clip.name = new_name.to_string();
                changed = true;
            }
        }
    }
    changed
}

/// Whether a knob gesture or a wheel slice changed
fn replace_in_settings(settings: &mut Settings, old: &str, new_id: &str, new_name: &str) -> bool {
    let knob = &mut settings.knob;
    let gestures = [&mut knob.tap, &mut knob.double_tap, &mut knob.long_press];
    let mut changed = false;
    for action in gestures.into_iter().chain(settings.wheel.slices.iter_mut()) {
        if let PressAction::Task { task } = action {
            changed |= task.replace_sound(old, new_id, new_name);
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::knob::KnobSettings;
    use crate::tasks::{Picked, Pool, Task};

    fn random(id: &str, name: &str) -> Task {
        let picked = |id: &str, name: &str| Picked {
            id: id.into(),
            name: name.into(),
        };
        Task::RandomSound {
            from: Pool::Sounds {
                sounds: vec![picked(id, name), picked("other", "Horn")],
            },
            no_repeat: false,
        }
    }

    #[test]
    fn a_sound_sent_again_stays_on_its_pads_and_in_their_random_picks() {
        let mut pages: Vec<CustomPage> = serde_json::from_value(serde_json::json!([{
            "id": "page-1",
            "name": "Mine",
            "pads": [
                {"kind": "sound", "id": "old", "name": "Laugh"},
                {"kind": "task", "task": random("old", "Laugh")},
                {"kind": "sound", "id": "other", "name": "Horn"},
                null
            ]
        }]))
        .unwrap();
        assert!(replace_in_pages(&mut pages, "old", Some(("new", "Laugh 2"))));
        let content = |pages: &[CustomPage], index: usize| pages[0].pads[index].as_ref().map(|pad| pad.content.clone());
        assert_eq!(
            content(&pages, 0),
            Some(Content::Sound {
                id: "new".into(),
                name: "Laugh 2".into()
            })
        );
        assert_eq!(
            content(&pages, 1),
            Some(Content::Task {
                task: random("new", "Laugh 2")
            })
        );
        assert!(!replace_in_pages(&mut pages, "old", Some(("newer", "Laugh 3"))));
        // Gone from Voicemod: its pad is cleared, a random pick passes it by
        assert!(replace_in_pages(&mut pages, "new", None));
        assert_eq!(content(&pages, 0), None);
        assert_eq!(
            content(&pages, 1),
            Some(Content::Task {
                task: random("new", "Laugh 2")
            })
        );
    }

    #[test]
    fn a_sound_sent_again_stays_in_the_macros_and_their_random_picks() {
        let mut macros: Vec<Macro> = serde_json::from_value(serde_json::json!([{
            "id": "macro-1",
            "name": "Entrance",
            "steps": [
                {"type": "sound", "id": "old", "name": "Laugh"},
                {"type": "task", "task": random("old", "Laugh")}
            ],
            "timeline": {
                "clips": [{"id": "old", "name": "Laugh"}],
                "actions": [{"at": 500, "type": "task", "task": random("old", "Laugh")}]
            }
        }]))
        .unwrap();
        assert!(replace_in_macros(&mut macros, "old", "new", "Laugh 2"));
        let entrance = &macros[0];
        assert_eq!(
            entrance.steps[0],
            Step::Sound {
                id: "new".into(),
                name: "Laugh 2".into(),
                wait_end: false
            }
        );
        let picks_the_new_one = Step::Task {
            task: random("new", "Laugh 2"),
        };
        assert_eq!(entrance.steps[1], picks_the_new_one);
        let timeline = entrance.timeline.as_ref().unwrap();
        assert_eq!(
            (timeline.clips[0].id.as_str(), timeline.clips[0].name.as_str()),
            ("new", "Laugh 2")
        );
        assert_eq!(timeline.actions[0].step, picks_the_new_one);
        assert!(!replace_in_macros(&mut macros, "old", "newer", "Laugh 3"));
    }

    #[test]
    fn a_sound_sent_again_stays_in_the_knobs_and_the_wheels_random_picks() {
        let picks = |id: &str, name: &str| PressAction::Task { task: random(id, name) };
        let mut settings = Settings {
            knob: KnobSettings {
                double_tap: picks("old", "Laugh"),
                ..KnobSettings::default()
            },
            ..Settings::default()
        };
        settings.wheel.slices.push(picks("old", "Laugh"));
        assert!(replace_in_settings(&mut settings, "old", "new", "Laugh 2"));
        assert_eq!(settings.knob.double_tap, picks("new", "Laugh 2"));
        assert_eq!(settings.wheel.slices.last(), Some(&picks("new", "Laugh 2")));
        assert!(!replace_in_settings(&mut settings, "old", "newer", "Laugh 3"));
    }
}
