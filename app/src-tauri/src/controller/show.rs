//! The Wrapped on the board: its LEDs and display show what the window's slide tells. For a while only: the window
//! renews it, so a window closed or gone leaves the board as it was within seconds. Any key ends it at once.

use super::{Controller, Output, PADS};
use crate::display::screens::Screen;
use crate::protocol::{Effect, Led};
use serde::Deserialize;
use std::time::{Duration, Instant};

const SHOWN_FOR: Duration = Duration::from_secs(10);
const MAX_TEXT: usize = 60;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase")]
pub struct BoardShow {
    /// Each pad's colour, from the top left; none for off
    pub leds: Vec<Option<[u8; 3]>>,
    #[serde(default)]
    pub blink: Vec<u8>,
    pub heading: String,
    pub name: String,
    #[serde(default)]
    pub detail: String,
}

pub(super) struct Shown {
    show: BoardShow,
    until: Instant,
}

/// What a key ended: sent again by the window, it stays off until the window moves to another slide
#[derive(Default)]
pub(super) struct Dismissed(Option<BoardShow>);

fn clipped(text: &str) -> String {
    text.trim().chars().take(MAX_TEXT).collect()
}

impl Controller {
    pub fn show_on_board(&mut self, show: Option<BoardShow>, now: Instant) {
        let Some(show) = show else {
            self.shown = None;
            self.dismissed = Dismissed::default();
            return;
        };
        let show = BoardShow {
            leds: show.leds.into_iter().take(PADS).collect(),
            blink: show.blink,
            heading: clipped(&show.heading),
            name: clipped(&show.name),
            detail: clipped(&show.detail),
        };
        if self.dismissed.0.as_ref() == Some(&show) {
            return;
        }
        self.dismissed = Dismissed::default();
        // A slide changed with the mouse is no input to the board: its display may have dimmed meanwhile
        let new = self.shown.as_ref().is_none_or(|shown| shown.show != show);
        if new && self.board_connected {
            self.outputs.push(Output::Board("WAKE".to_string()));
        }
        self.shown = Some(Shown {
            show,
            until: now + SHOWN_FOR,
        });
    }

    /// A key takes the board back: the same slide does not take it again
    pub(super) fn dismiss_show(&mut self) {
        if let Some(shown) = self.shown.take() {
            self.dismissed = Dismissed(Some(shown.show));
        }
    }

    pub(super) fn expire_show(&mut self, now: Instant) {
        self.shown = self.shown.take().filter(|shown| shown.until > now);
    }

    pub(super) fn show_wake(&self) -> Option<Instant> {
        self.shown.as_ref().map(|shown| shown.until)
    }

    /// While it shows, every LED: the function keys stay dark
    pub(super) fn shown_led(&self, index: usize) -> Option<Led> {
        let show = &self.shown.as_ref()?.show;
        let Some(Some(color)) = show.leds.get(index).filter(|_| index < PADS) else {
            return Some(Led::OFF);
        };
        let blinks = show.blink.iter().any(|&pad| usize::from(pad) == index);
        Some(Led {
            color: *color,
            effect: if blinks { Effect::Blink } else { Effect::Solid },
        })
    }

    pub(super) fn shown_screen(&self) -> Option<Screen> {
        let show = &self.shown.as_ref()?.show;
        Some(Screen::Card {
            heading: show.heading.clone(),
            name: show.name.clone(),
            detail: show.detail.clone(),
        })
    }
}
