//! Recording on an empty pad of the user's own pages: its sources start with the press, so the first word is kept;
//! past a short hold the pad blinks red and the display and the PC screen count the time, and letting go saves it.
//! A tap does nothing, as on any empty pad.

use super::{AMBER, Controller, Output, RED};
use crate::display::screens::{self, Screen};
use crate::overlay::{Notice, NoticeIcon};
use crate::own_sounds::pad::{PadOutcome, Place};
use crate::own_sounds::recorder::MAX_LENGTH;
use crate::protocol::{COLUMNS, Effect, Led};
use crate::voicemod::VoicemodStatus;
use std::time::{Duration, Instant};

/// Held this long, a press on an empty pad records
pub(super) const HOLD_TO_RECORD: Duration = Duration::from_millis(600);
const NOTICE_TIME: Duration = Duration::from_secs(4);
const SECOND: Duration = Duration::from_secs(1);

#[derive(Clone, Debug, PartialEq)]
pub enum PadRecording {
    Start,
    /// A tap: what was heard goes
    Cancel,
    Finish {
        place: Place,
    },
}

pub(super) struct PadHold {
    pad: u8,
    page: String,
    since: Instant,
}

impl Controller {
    pub fn set_record_on_pads(&mut self, on: bool, now: Instant) {
        self.record_on_pads = on;
        if !on && let Some(hold) = self.pad_hold.take() {
            self.end_hold(hold, false, now);
        }
    }

    /// An empty pad of the user's own page, which records while held
    pub(super) fn records(&self, pad: u8) -> bool {
        let Some(page) = self.pages.get(self.page) else {
            return false;
        };
        self.record_on_pads
            && self.voicemod == VoicemodStatus::Connected
            && self.custom.iter().any(|own| own.id == page.soundboard_id)
            && page.pads.get(usize::from(pad)).is_some_and(Option::is_none)
    }

    /// Starts recording on `pad` if it records: whether it did
    pub(super) fn record_on(&mut self, pad: u8, now: Instant) -> bool {
        if self.pad_hold.is_some() || !self.records(pad) {
            return false;
        }
        let page = self.pages[self.page].soundboard_id.clone();
        self.pad_hold = Some(PadHold { pad, page, since: now });
        self.outputs.push(Output::PadRecording(PadRecording::Start));
        true
    }

    /// The pad held to record was let go
    pub(super) fn pad_hold_released(&mut self, pad: u8, now: Instant) {
        if self.pad_hold.as_ref().is_some_and(|hold| hold.pad == pad) {
            let hold = self.pad_hold.take().unwrap();
            let long_enough = now >= hold.since + HOLD_TO_RECORD;
            self.end_hold(hold, long_enough, now);
        }
    }

    fn end_hold(&mut self, hold: PadHold, keep: bool, now: Instant) {
        let PadHold { pad, page, .. } = hold;
        if !keep {
            self.outputs.push(Output::PadRecording(PadRecording::Cancel));
            return;
        }
        self.pad_saving.push((page.clone(), pad));
        self.last = Some((self.texts.pad_recording.saving.to_string(), now));
        self.outputs.push(Output::PadRecording(PadRecording::Finish {
            place: Place { page, pad },
        }));
    }

    /// As long as a recording can be, it ends as if let go
    pub(super) fn update_pad_hold(&mut self, now: Instant) {
        if self
            .pad_hold
            .as_ref()
            .is_some_and(|hold| now >= hold.since + MAX_LENGTH)
        {
            let hold = self.pad_hold.take().unwrap();
            self.end_hold(hold, true, now);
        }
    }

    /// How long the pad has recorded, once held long enough to show it
    fn recording_for(&self, now: Instant) -> Option<(&PadHold, Duration)> {
        let hold = self.pad_hold.as_ref()?;
        let held = now.saturating_duration_since(hold.since);
        (held >= HOLD_TO_RECORD).then_some((hold, held))
    }

    /// When the hold shows, then each second its time changes, and when it ends by itself
    pub(super) fn pad_hold_wake(&self, now: Instant) -> Option<Instant> {
        let hold = self.pad_hold.as_ref()?;
        let shown = hold.since + HOLD_TO_RECORD;
        if now < shown {
            return Some(shown);
        }
        let held = now.saturating_duration_since(hold.since).as_secs() as u32;
        Some((hold.since + SECOND * (held + 1)).min(hold.since + MAX_LENGTH))
    }

    /// Red and blinking while it records, amber and breathing while it is saved, on the page it belongs to
    pub(super) fn pad_hold_led(&self, pad: u8, now: Instant) -> Option<Led> {
        let page = &self.pages.get(self.page)?.soundboard_id;
        if let Some((hold, _)) = self.recording_for(now)
            && hold.pad == pad
            && hold.page == *page
        {
            return Some(Led {
                color: RED,
                effect: Effect::Blink,
            });
        }
        self.pad_saving
            .iter()
            .any(|(saving, at)| *at == pad && saving == page)
            .then_some(Led {
                color: AMBER,
                effect: Effect::Breathe,
            })
    }

    pub(super) fn pad_hold_screen(&self, now: Instant, counter: &str) -> Option<Screen> {
        let (hold, held) = self.recording_for(now)?;
        let words = &self.texts.pad_recording;
        let pad = usize::from(hold.pad);
        Some(Screen::Peek {
            position: screens::position(pad / COLUMNS, pad % COLUMNS),
            counter: counter.to_string(),
            name: format!("{} {}", words.recording, clock(held)),
            info: words.let_go.to_string(),
            detail: String::new(),
            note: String::new(),
            locked: false,
            pad,
        })
    }

    pub(super) fn pad_hold_notice(&self, now: Instant) -> Option<Notice> {
        let (hold, held) = self.recording_for(now)?;
        let words = &self.texts.pad_recording;
        Some(Notice {
            icon: NoticeIcon::Replay,
            title: format!("{} · {}", words.recording, clock(held)),
            text: format!("{} {} · {}", words.pad, hold.pad + 1, words.let_go),
        })
    }

    /// What the recording held on `place` became: the others still being saved stay amber
    pub fn pad_recorded(&mut self, place: &Place, outcome: &PadOutcome, now: Instant) {
        let saved = self
            .pad_saving
            .iter()
            .position(|(page, pad)| *page == place.page && *pad == place.pad);
        if let Some(saved) = saved {
            self.pad_saving.remove(saved);
        }
        let words = &self.texts.pad_recording;
        let length = |seconds: f32| self.texts.seconds(Duration::from_secs_f32(seconds));
        if matches!(
            outcome,
            PadOutcome::Placed { .. } | PadOutcome::Waiting { .. } | PadOutcome::Kept { .. }
        ) {
            self.count(crate::stats::Event::Recorded);
        }
        let (shown, notice) = match outcome {
            PadOutcome::Placed { seconds, pad } => {
                let title = format!("{} {} · {}", words.saved_on, pad + 1, length(*seconds));
                (title.clone(), notice(NoticeIcon::Replay, title, words.ready))
            }
            PadOutcome::Waiting { seconds } => {
                let title = format!("{} · {}", words.kept, length(*seconds));
                (title.clone(), notice(NoticeIcon::Replay, title, words.waiting))
            }
            PadOutcome::Kept { seconds } => {
                let title = format!("{} · {}", words.kept, length(*seconds));
                (title.clone(), notice(NoticeIcon::ReplayOff, title, words.kept_text))
            }
            PadOutcome::Silent => (
                words.silent.to_string(),
                notice(NoticeIcon::ReplayOff, words.silent.to_string(), words.silent_text),
            ),
            PadOutcome::Failed => (
                words.failed.to_string(),
                notice(NoticeIcon::ReplayOff, words.failed.to_string(), words.failed_text),
            ),
        };
        self.last = Some((shown, now));
        self.notice = Some((notice, now + NOTICE_TIME));
        if self.board_connected {
            self.outputs.push(Output::Board("WAKE".to_string()));
        }
    }
}

fn notice(icon: NoticeIcon, title: String, text: &str) -> Notice {
    Notice {
        icon,
        title,
        text: text.to_string(),
    }
}

/// "0:04"
fn clock(held: Duration) -> String {
    let seconds = held.as_secs();
    format!("{}:{:02}", seconds / 60, seconds % 60)
}
