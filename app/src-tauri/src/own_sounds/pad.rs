//! Recording on an empty pad of the user's own pages, held down: the sources start with the press, a tap throws away
//! what they heard, and a hold becomes a sound trimmed to where it is heard, sent to Voicemod and put on that pad.

use super::audio::{self, Cut};
use super::recorder::{Recorder, Source};
use super::replay::ReplaySources;
use super::{Origin, OwnSoundsState, blocking};
use crate::custom_pages::{Content, CustomPad, CustomPagesState};
use serde::{Deserialize, Serialize};
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use tauri::{AppHandle, Manager};

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PadRecordingSettings {
    pub enabled: bool,
    pub sources: ReplaySources,
}

impl Default for PadRecordingSettings {
    fn default() -> Self {
        Self {
            enabled: true,
            sources: ReplaySources::Microphone,
        }
    }
}

/// Where a sound recorded on a pad goes once Voicemod has it
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Place {
    pub page: String,
    pub pad: u8,
}

/// What a recording on a pad became
#[derive(Clone, Debug, PartialEq)]
pub enum PadOutcome {
    /// On a pad, from 0: another than the one held if that one was filled meanwhile
    Placed {
        seconds: f32,
        pad: u8,
    },
    /// In Sounds only: Voicemod did not take it, or the page has no room left
    Kept {
        seconds: f32,
    },
    Silent,
    Failed,
}

/// The sources of the pad held now. Takes are counted by the board's loop: the one it still wants is marked at once, so
/// a tap that ends before its sources have opened closes them all the same.
#[derive(Default)]
pub struct PadRecorder {
    recorder: Recorder,
    /// 0 for none
    wanted: AtomicU64,
    /// The take whose sources are open, held while they open
    open: Mutex<Option<u64>>,
}

pub fn start(app: &AppHandle, take: u64) {
    app.state::<OwnSoundsState>().pad.wanted.store(take, Ordering::SeqCst);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let sources: Vec<Source> = app
            .state::<crate::settings::SettingsState>()
            .get()
            .pad_recording
            .sources
            .kinds()
            .into_iter()
            .map(|kind| Source {
                kind,
                device: None,
                gain: 1.0,
            })
            .collect();
        let pad = &app.state::<OwnSoundsState>().pad;
        let mut open = pad.open.lock().unwrap();
        if pad.wanted.load(Ordering::SeqCst) != take {
            return;
        }
        // The recorder tells the sources that cannot start in Diagnostics
        pad.recorder.open(None, &sources);
        pad.recorder.record();
        *open = Some(take);
    });
}

/// A tap: its sources close, what they heard goes
pub fn cancel(app: &AppHandle, take: u64) {
    release(app, take);
    let app = app.clone();
    tauri::async_runtime::spawn_blocking(move || {
        let pad = &app.state::<OwnSoundsState>().pad;
        let mut open = pad.open.lock().unwrap();
        if *open == Some(take) {
            *open = None;
            pad.recorder.close();
        }
    });
}

/// The pad let go: no longer wanted, before its recording is finished
pub fn release(app: &AppHandle, take: u64) {
    let _ = app
        .state::<OwnSoundsState>()
        .pad
        .wanted
        .compare_exchange(take, 0, Ordering::SeqCst, Ordering::SeqCst);
}

/// The hold's recording as a sound on `place`, once `release`d
pub async fn finish(app: &AppHandle, take: u64, place: Place) -> PadOutcome {
    let stopping = app.clone();
    let frames = blocking(move || {
        let pad = &stopping.state::<OwnSoundsState>().pad;
        let mut open = pad.open.lock().unwrap();
        if *open != Some(take) {
            return None;
        }
        *open = None;
        pad.recorder.stop()
    })
    .await
    .ok()
    .flatten();
    let Some(frames) = frames.filter(|frames| !frames.is_empty()) else {
        crate::errors::log("a recording on a pad has nothing: its sources did not start");
        return PadOutcome::Failed;
    };
    let Some((start, end)) = audio::loud_span(&frames) else {
        return PadOutcome::Silent;
    };
    let seconds = end - start;
    let cut = Cut {
        start,
        end,
        fade: true,
        even: true,
    };
    let name = format!("Pad {} {}", place.pad + 1, chrono::Local::now().format("%H:%M"));
    let adding = app.clone();
    let added = blocking(move || super::add_sound(&adding, &frames, name, cut, Origin::Pad)).await;
    let id = match added {
        Ok(Ok(id)) => id,
        Ok(Err(error)) | Err(error) => {
            crate::errors::log(format!("cannot save a recording on a pad: {error}"));
            return PadOutcome::Failed;
        }
    };
    let page = place.page.clone();
    let _ = super::change(app, |sounds| {
        if let Some(sound) = sounds.iter_mut().find(|sound| sound.id == id) {
            sound.place = Some(place);
        }
    });
    super::send(app, &id).await;
    let in_voicemod = app.state::<OwnSoundsState>().get(&id).and_then(|sound| sound.voicemod);
    match in_voicemod.and_then(|there| pad_of(app, &page, &there.id)) {
        Some(pad) => PadOutcome::Placed { seconds, pad },
        None => PadOutcome::Kept { seconds },
    }
}

/// Once in Voicemod, a sound recorded on a pad goes on it, or on the page's first empty pad if it was filled meanwhile
pub(super) fn put_on_pad(app: &AppHandle, place: &Place, voicemod_id: &str, name: &str) {
    let mut pages = app.state::<CustomPagesState>().get();
    let Some(page) = pages.iter_mut().find(|page| page.id == place.page) else {
        return;
    };
    let wanted = usize::from(place.pad);
    let free = if page.pads.get(wanted).is_some_and(Option::is_none) {
        wanted
    } else {
        let Some(free) = page.pads.iter().position(Option::is_none) else {
            return;
        };
        free
    };
    page.pads[free] = Some(CustomPad {
        content: Content::Sound {
            id: voicemod_id.to_string(),
            name: name.to_string(),
        },
        label: String::new(),
        colour: None,
        animation: Default::default(),
        press_again: None,
        volume: None,
    });
    let _ = crate::custom_pages::apply(app, pages);
}

/// The pad of a page that plays a sound: a page kept without gaps may have moved it up
fn pad_of(app: &AppHandle, page: &str, voicemod_id: &str) -> Option<u8> {
    let pages = app.state::<CustomPagesState>().get();
    let page = pages.iter().find(|one| one.id == page)?;
    let at = page.pads.iter().position(|pad| {
        pad.as_ref()
            .is_some_and(|pad| matches!(&pad.content, Content::Sound { id, .. } if id == voicemod_id))
    })?;
    u8::try_from(at).ok()
}
