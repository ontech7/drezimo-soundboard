//! The instant replay as the board and the PC show it: saved from a pad, the knob or the wheel, as from the shortcut,
//! then what it did on the display and in a notice on the PC screen.

use super::{Controller, Output};
use crate::overlay::{Notice, NoticeIcon};
use crate::own_sounds::ReplayOutcome;
use std::time::{Duration, Instant};

const NOTICE_TIME: Duration = Duration::from_secs(3);

impl Controller {
    pub fn set_replay(&mut self, on: bool) {
        self.replay_on = on;
    }

    pub fn save_replay(&mut self) {
        self.outputs.push(Output::SaveReplay);
    }

    pub fn replay_saved(&mut self, outcome: &ReplayOutcome, now: Instant) {
        let words = &self.texts.replay;
        let notice = |icon, title: String, text: &str| Notice {
            icon,
            title,
            text: text.to_string(),
        };
        if matches!(outcome, ReplayOutcome::Saved { .. }) {
            self.count(crate::stats::Event::Replay);
        }
        let (shown, notice) = match outcome {
            ReplayOutcome::Saved { seconds, sent, .. } => {
                let length = self.texts.seconds(Duration::from_secs_f32(*seconds));
                let text = if *sent { words.sent } else { words.to_cut };
                (
                    format!("{} {length}", words.saved),
                    notice(NoticeIcon::Replay, format!("{} · {length}", words.saved), text),
                )
            }
            ReplayOutcome::Off => (
                words.off.to_string(),
                notice(NoticeIcon::ReplayOff, words.off_title.to_string(), words.off_text),
            ),
            ReplayOutcome::Silent => (
                words.silent.to_string(),
                notice(NoticeIcon::ReplayOff, words.silent.to_string(), words.silent_text),
            ),
            ReplayOutcome::Failed => (
                words.failed.to_string(),
                notice(NoticeIcon::ReplayOff, words.failed.to_string(), words.failed_text),
            ),
        };
        self.level = None;
        self.last = Some((shown, now));
        self.notice = Some((notice, now + NOTICE_TIME));
        if self.board_connected {
            self.outputs.push(Output::Board("WAKE".to_string()));
        }
    }
}
