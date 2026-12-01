//! Recording on an empty pad of the user's own pages, held down: the sources start with the press, a tap throws away
//! what they heard, and a hold becomes a sound trimmed to where it is heard, sent to Voicemod and put on that pad.

use super::audio::Frame;
use super::audio::{self, Cut};
use super::recorder::{self, Kind, Recorder, Source};
use super::{Origin, OwnSoundsState, blocking};
use crate::custom_pages::{Content, CustomPad, CustomPagesState};
use serde::{Deserialize, Serialize};
use std::sync::{Mutex, mpsc};
use std::thread;
use tauri::{AppHandle, Manager};
use tokio::sync::oneshot;

/// What it records is the instant replay's choice too (`quick.rs`)
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct PadRecordingSettings {
    pub enabled: bool,
}

impl Default for PadRecordingSettings {
    fn default() -> Self {
        Self { enabled: true }
    }
}

/// Where a sound goes once Voicemod has it: recorded on a pad, or put on one in the window while Voicemod was closed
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
    /// Waiting for Voicemod, which closed on its way: it goes on the pad once Voicemod is back
    Waiting {
        seconds: f32,
    },
    /// In Sounds only: Voicemod did not take it, or the page has no room left
    Kept {
        seconds: f32,
    },
    Silent,
    Failed,
}

/// The sources of the pad held, opened, closed and stopped on a thread of their own, in the order the board's loop
/// asks: a quick tap or a second hold never overtakes the first's end
#[derive(Default)]
pub struct PadRecorder {
    jobs: Mutex<Option<mpsc::Sender<Job>>>,
}

enum Job {
    Start(Vec<Source>),
    /// A tap: what was heard goes
    Cancel,
    Finish(oneshot::Sender<Option<Vec<Frame>>>),
}

impl PadRecorder {
    fn send(&self, job: Job) {
        let mut jobs = self.jobs.lock().unwrap();
        let sender = jobs.get_or_insert_with(|| {
            let (sender, received) = mpsc::channel();
            thread::spawn(move || work(&received));
            sender
        });
        let _ = sender.send(job);
    }
}

fn work(jobs: &mpsc::Receiver<Job>) {
    let recorder = Recorder::default();
    for job in jobs {
        match job {
            Job::Start(sources) => {
                // The recorder tells the sources that cannot start in Diagnostics
                let gone: Vec<Kind> = recorder
                    .open(None, &sources)
                    .into_iter()
                    .filter(|(_, reason)| reason == recorder::GONE)
                    .map(|(kind, _)| kind)
                    .collect();
                // A device picked and since unplugged gives way to the system's
                if !gone.is_empty() {
                    let sources: Vec<Source> = sources
                        .into_iter()
                        .map(|source| {
                            if gone.contains(&source.kind) {
                                Source { device: None, ..source }
                            } else {
                                source
                            }
                        })
                        .collect();
                    recorder.open(None, &sources);
                }
                recorder.record();
            }
            Job::Cancel => recorder.close(),
            Job::Finish(answer) => {
                let _ = answer.send(recorder.stop());
            }
        }
    }
}

pub fn start(app: &AppHandle) {
    let quick = app.state::<crate::settings::SettingsState>().get().quick_recording;
    let sources = quick
        .sources
        .kinds()
        .into_iter()
        .map(|kind| Source {
            kind,
            device: quick.device(kind).map(str::to_string),
            gain: 1.0,
        })
        .collect();
    app.state::<OwnSoundsState>().pad.send(Job::Start(sources));
}

pub fn cancel(app: &AppHandle) {
    app.state::<OwnSoundsState>().pad.send(Job::Cancel);
}

/// The hold's recording as a sound on `place`. The recorder is asked for it at once, in the order the board's loop
/// asks: a hold that starts right after does not overtake it.
pub fn finish(app: &AppHandle, place: Place) -> impl Future<Output = PadOutcome> + use<> {
    let (answer, answered) = oneshot::channel();
    app.state::<OwnSoundsState>().pad.send(Job::Finish(answer));
    let app = app.clone();
    async move { save(&app, place, answered.await.ok().flatten()).await }
}

async fn save(app: &AppHandle, place: Place, frames: Option<Vec<Frame>>) -> PadOutcome {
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
    let Some(sound) = app.state::<OwnSoundsState>().get(&id) else {
        return PadOutcome::Failed;
    };
    if sound.pending {
        return PadOutcome::Waiting { seconds };
    }
    match sound.voicemod.and_then(|there| pad_of(app, &page, &there.id)) {
        Some(pad) => PadOutcome::Placed { seconds, pad },
        None => PadOutcome::Kept { seconds },
    }
}

/// Once in Voicemod, a sound goes on its pad, or on the page's first empty pad if it was filled meanwhile: the pad it
/// went on, if any
pub(super) fn put_on_pad(
    app: &AppHandle,
    place: &Place,
    voicemod_id: &str,
    name: &str,
    colour: Option<[u8; 3]>,
) -> Option<u8> {
    let mut pages = app.state::<CustomPagesState>().get();
    let page = pages.iter_mut().find(|page| page.id == place.page)?;
    let wanted = usize::from(place.pad);
    let free = if page.pads.get(wanted).is_some_and(Option::is_none) {
        wanted
    } else {
        page.pads.iter().position(Option::is_none)?
    };
    page.pads[free] = Some(CustomPad {
        content: Content::Sound {
            id: voicemod_id.to_string(),
            name: name.to_string(),
        },
        label: String::new(),
        colour,
        animation: Default::default(),
        press_again: None,
        volume: None,
    });
    let _ = crate::custom_pages::apply(app, pages);
    pad_of(app, &place.page, voicemod_id)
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
