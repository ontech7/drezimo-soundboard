//! The Wrapped's counts (`stats.rs`), kept in `stats.json` in the app's config folder: written at most once a minute
//! and when the app quits, so a busy knob never writes the disk at each step.

use crate::custom_pages::LibraryState;
use crate::settings::SettingsState;
use crate::stats::{Event, Ranked, Stats, Wrapped};
use chrono::{Local, NaiveDateTime};
use serde::Serialize;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

const FILE_NAME: &str = "stats.json";
const SAVE_EVERY: Duration = Duration::from_secs(60);

pub struct StatsState(Mutex<Keeper>);

/// One write at a time, so older counts never land over newer ones
static WRITING: Mutex<()> = Mutex::new(());

struct Keeper {
    stats: Stats,
    dirty: bool,
    /// The file could not be read: never written over, so nothing in it is lost
    writable: bool,
}

impl Keeper {
    fn record(&mut self, event: Event, at: NaiveDateTime) -> Vec<&'static str> {
        self.dirty = true;
        self.stats.record(event, at)
    }

    /// The counts to write, when they changed since they were last taken
    fn unsaved(&mut self) -> Option<Stats> {
        if !self.dirty || !self.writable {
            return None;
        }
        self.dirty = false;
        Some(self.stats.clone())
    }
}

/// The counts so far; the first time, with the plays Voicemod's log still has from before.
pub fn load(app: &AppHandle) -> StatsState {
    let mut writable = true;
    let mut stats = match path(app).map(fs::read_to_string) {
        Some(Ok(text)) => match serde_json::from_str::<Stats>(&text) {
            Ok(stats) => stats,
            Err(error) => {
                // Kept aside rather than written over: years of counts are worth a look
                crate::errors::log(format!(
                    "unreadable Wrapped counts at line {}, starting again",
                    error.line()
                ));
                writable = set_aside(app);
                Stats::default()
            }
        },
        Some(Err(error)) if error.kind() == std::io::ErrorKind::NotFound => Stats::default(),
        Some(Err(error)) => {
            // Maybe for a moment only (an antivirus, a backup): left where it is for the next start, and not written over
            crate::errors::log(format!(
                "cannot read the Wrapped counts: {}",
                crate::errors::in_english(&error)
            ));
            writable = false;
            Stats::default()
        }
        None => Stats::default(),
    };
    let dirty = !stats.log_imported;
    if !stats.log_imported {
        // The names their files give; the library's, when the window asks, for those without. With no log yet, at a
        // later start
        if let Some(plays) = crate::voicemod_log::past_plays() {
            stats.import(&plays);
        }
    }
    StatsState(Mutex::new(Keeper { stats, dirty, writable }))
}

/// Whether the file is out of the way, so a new one can be written
fn set_aside(app: &AppHandle) -> bool {
    // Each its own name, so an earlier one is never written over
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    path(app).is_some_and(|path| fs::rename(&path, path.with_extension(format!("json.{stamp}.unreadable"))).is_ok())
}

/// What was counted reaches the disk within a minute, even with nothing else happening after it
pub fn keep_saving(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(SAVE_EVERY);
            save_now(&app);
        }
    });
}

/// Counts something that just happened; the trophies it won go to the window. The disk is left to `keep_saving`, so a
/// pad's sound never waits for it.
pub fn count(app: &AppHandle, event: Event) {
    let Some(state) = app.try_state::<StatsState>() else {
        return;
    };
    let game = matches!(event, Event::Game { .. });
    let won = state.0.lock().unwrap().record(event, Local::now().naive_local());
    if !won.is_empty() {
        let _ = app.emit("trophies-won", won);
    }
    if game {
        let _ = app.emit("game-recorded", ());
    }
}

/// The counts as they are, for a backup
pub fn current(app: &AppHandle) -> Option<Stats> {
    Some(app.try_state::<StatsState>()?.0.lock().unwrap().stats.clone())
}

/// Counts from a backup in place of these: on disk first, so that a failure leaves everything as it was
pub fn apply(app: &AppHandle, stats: Stats) -> Result<(), String> {
    let state = app.try_state::<StatsState>().ok_or("no counts yet")?;
    let _writing = WRITING.lock().unwrap();
    let mut keeper = state.0.lock().unwrap();
    // A file that could not be read is put aside, not written over
    if !keeper.writable {
        set_aside(app);
    }
    write(app, &stats)?;
    *keeper = Keeper {
        stats,
        dirty: false,
        writable: true,
    };
    let bests = keeper
        .stats
        .games
        .iter()
        .map(|(id, record)| (id.clone(), record.best))
        .collect();
    drop(keeper);
    crate::device::set_game_records(app, bests);
    let _ = app.emit("stats-replaced", ());
    Ok(())
}

/// Once a minute, and when the app quits
pub fn save_now(app: &AppHandle) {
    let Some(state) = app.try_state::<StatsState>() else {
        return;
    };
    let _writing = WRITING.lock().unwrap();
    // Written with the counts free, so a press meanwhile does not wait for the disk
    let Some(stats) = state.0.lock().unwrap().unsaved() else {
        return;
    };
    if let Err(error) = write(app, &stats) {
        crate::errors::log(format!("cannot keep the Wrapped counts: {error}"));
        state.0.lock().unwrap().dirty = true;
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
    let on_disk = || -> std::io::Result<()> {
        let mut file = fs::File::create(&written)?;
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        // On the disk before it takes the old one's place, so a power cut leaves one or the other whole
        file.sync_all()?;
        fs::rename(&written, &path)
    };
    on_disk().map_err(|error| crate::errors::in_english(&error))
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
    // A sound gone from the library, with no name left, makes room for the next
    wrapped.top_sounds.retain(|sound| !sound.name.is_empty());
    wrapped.top_sounds.truncate(crate::stats::TOP);
    Some(wrapped)
}

/// Each game's best result, by id, for the board's game room
pub fn game_bests(app: &AppHandle) -> HashMap<String, u32> {
    app.try_state::<StatsState>()
        .map(|state| {
            let keeper = state.0.lock().unwrap();
            keeper
                .stats
                .games
                .iter()
                .map(|(id, record)| (id.clone(), record.best))
                .collect()
        })
        .unwrap_or_default()
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GameBest {
    pub id: String,
    /// None for a game played with no result worth a record
    pub best: Option<u32>,
    /// The day it was made, as `YYYY-MM-DD`
    pub day: Option<String>,
    pub played: u32,
}

/// Each game's record and how many times it was played to the end
#[tauri::command]
pub fn game_records(state: State<StatsState>) -> Vec<GameBest> {
    let keeper = state.0.lock().unwrap();
    let stats = &keeper.stats;
    crate::controller::Game::ALL
        .into_iter()
        .filter_map(|game| {
            let id = game.id();
            let record = stats.games.get(id);
            let played = stats.lifetime.games_by.get(id).copied().unwrap_or(0);
            (record.is_some() || played > 0).then(|| GameBest {
                id: id.to_string(),
                best: record.map(|record| record.best),
                day: record.map(|record| record.day.clone()),
                played,
            })
        })
        .collect()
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

#[cfg(test)]
mod tests {
    use super::*;

    fn keeper(writable: bool) -> Keeper {
        Keeper {
            stats: Stats::default(),
            dirty: false,
            writable,
        }
    }

    fn now() -> NaiveDateTime {
        Local::now().naive_local()
    }

    #[test]
    fn counts_are_taken_once_to_be_written() {
        let mut keeper = keeper(true);
        assert_eq!(keeper.unsaved(), None, "nothing counted yet");
        keeper.record(Event::Pad(3), now());
        let taken = keeper.unsaved().unwrap();
        assert_eq!(taken, keeper.stats);
        assert_eq!(keeper.unsaved(), None, "already taken");
        keeper.record(Event::Pad(4), now());
        assert!(keeper.unsaved().is_some(), "a later count goes at the next save");
    }

    #[test]
    fn counts_over_an_unreadable_file_are_never_written() {
        let mut keeper = keeper(false);
        keeper.record(Event::Pad(3), now());
        assert_eq!(keeper.unsaved(), None);
    }
}
