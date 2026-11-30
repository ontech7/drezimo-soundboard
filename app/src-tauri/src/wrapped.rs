//! The Wrapped's counts (`stats.rs`), kept in `stats.json` in the app's config folder: written at most once a minute
//! and when the app quits, so a busy knob never writes the disk at each step.

use crate::custom_pages::LibraryState;
use crate::settings::SettingsState;
use crate::stats::{Event, Ranked, Stats, Wrapped};
use chrono::Local;
use serde::Serialize;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const FILE_NAME: &str = "stats.json";
const SAVE_EVERY: Duration = Duration::from_secs(60);

pub struct StatsState(Mutex<Keeper>);

struct Keeper {
    stats: Stats,
    dirty: bool,
    saved: Instant,
}

/// The counts so far; the first time, with the plays Voicemod's log still has from before.
pub fn load(app: &AppHandle) -> StatsState {
    let saved = path(app).and_then(|path| fs::read_to_string(path).ok());
    let mut stats = match saved.map(|text| serde_json::from_str::<Stats>(&text)) {
        Some(Ok(stats)) => stats,
        Some(Err(error)) => {
            // Kept aside rather than written over: years of counts are worth a look
            crate::errors::log(format!("unreadable Wrapped counts, starting again: {error}"));
            if let Some(path) = path(app) {
                let _ = fs::rename(&path, path.with_extension("json.unreadable"));
            }
            Stats::default()
        }
        None => Stats::default(),
    };
    let dirty = !stats.log_imported;
    if !stats.log_imported {
        // Names come from the library when the window asks: Voicemod has not sent it yet
        stats.import(&crate::voicemod_log::past_plays(), |_| String::new());
    }
    StatsState(Mutex::new(Keeper {
        stats,
        dirty,
        saved: Instant::now(),
    }))
}

/// Counts something that just happened; the trophies it won go to the window.
pub fn count(app: &AppHandle, event: Event) {
    let Some(state) = app.try_state::<StatsState>() else {
        return;
    };
    let mut keeper = state.0.lock().unwrap();
    let won = keeper.stats.record(event, Local::now().naive_local());
    keeper.dirty = true;
    if keeper.saved.elapsed() >= SAVE_EVERY {
        save(app, &mut keeper);
    }
    drop(keeper);
    if !won.is_empty() {
        let _ = app.emit("trophies-won", won);
    }
}

/// When the app quits
pub fn save_now(app: &AppHandle) {
    if let Some(state) = app.try_state::<StatsState>() {
        save(app, &mut state.0.lock().unwrap());
    }
}

fn save(app: &AppHandle, keeper: &mut Keeper) {
    if !keeper.dirty {
        return;
    }
    keeper.saved = Instant::now();
    match write(app, &keeper.stats) {
        Ok(()) => keeper.dirty = false,
        Err(error) => crate::errors::log(format!("cannot keep the Wrapped counts: {error}")),
    }
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(FILE_NAME))
}

fn write(app: &AppHandle, stats: &Stats) -> Result<(), String> {
    let path = path(app).ok_or("no config folder")?;
    let folder = path.parent().ok_or("no config folder")?;
    fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    let text = serde_json::to_string(stats).map_err(|error| error.to_string())?;
    // Written aside first, so a crash never leaves half a file
    let written = path.with_extension("json.new");
    fs::write(&written, text).map_err(|error| crate::errors::in_english(&error))?;
    fs::rename(&written, &path).map_err(|error| crate::errors::in_english(&error))
}

/// The month just ended, when its Wrapped is to open by itself
#[tauri::command]
pub fn wrapped_due(state: State<StatsState>, settings: State<SettingsState>) -> Option<String> {
    let settings = settings.get();
    if !settings.wrapped {
        return None;
    }
    let due = state.0.lock().unwrap().stats.due(Local::now().date_naive())?;
    // Seen already, or a later one seen (a clock set back)
    let seen = settings
        .wrapped_seen
        .as_deref()
        .is_some_and(|seen| seen >= due.as_str());
    (!seen).then_some(due)
}

/// The months with a Wrapped, the latest first
#[tauri::command]
pub fn wrapped_months(state: State<StatsState>) -> Vec<String> {
    state.0.lock().unwrap().stats.months_done(Local::now().date_naive())
}

#[tauri::command]
pub fn wrapped(month: String, state: State<StatsState>, library: State<LibraryState>) -> Option<Wrapped> {
    let mut wrapped = state.0.lock().unwrap().stats.wrapped(&month)?;
    // Sounds read from Voicemod's log came without their names
    let library = library.0.lock().unwrap();
    let name = |ranked: &mut Ranked| {
        if ranked.name.is_empty() {
            ranked.name = library.sound_name(&ranked.id).unwrap_or_default();
        }
    };
    wrapped.top_sounds.iter_mut().for_each(name);
    Some(wrapped)
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Trophy {
    pub id: &'static str,
    /// The day it was won, as `YYYY-MM-DD`
    pub won: Option<String>,
}

/// Every trophy, won or not
#[tauri::command]
pub fn trophies(state: State<StatsState>) -> Vec<Trophy> {
    let keeper = state.0.lock().unwrap();
    crate::stats::TROPHIES
        .iter()
        .map(|&id| Trophy {
            id,
            won: keeper.stats.trophies.get(id).cloned(),
        })
        .collect()
}
