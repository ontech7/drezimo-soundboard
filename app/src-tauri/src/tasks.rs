//! The actions with options of their own: keys pressed on the computer, a program or a link opened, a text typed, a
//! sound picked at random and the roulette. Pads, knob gestures, wheel slices and macro steps carry the same `Task`.

use serde::{Deserialize, Serialize};
use std::time::Duration;

/// Three keys and the four modifiers
const MAX_KEYS: usize = 7;
const MAX_TARGET: usize = 2048;
/// In characters, as the editor allows
pub const MAX_TEXT: usize = 500;
const MAX_SOUNDS: usize = 100;
/// As a page's (`custom_pages.rs`)
const MAX_ID: usize = 64;
const MAX_NAME: usize = 100;

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "does", rename_all = "camelCase", rename_all_fields = "camelCase")]
pub enum Task {
    /// Keys pressed together in the program in front, modifiers first, or one media key
    Shortcut {
        keys: Vec<String>,
        /// Held down while the pad is: a push-to-talk
        #[serde(default)]
        hold: bool,
    },
    /// A program, a file or a link, as the system opens it
    Open { target: String },
    /// Typed where the cursor is
    Type {
        text: String,
        #[serde(default)]
        enter: bool,
    },
    RandomSound {
        from: Pool,
        /// Never the same sound twice in a row
        #[serde(default)]
        no_repeat: bool,
    },
    /// A light runs over the page's pads, slows down and plays the one it stops on
    Roulette {
        /// The voices too, not only the sounds
        #[serde(default)]
        voices: bool,
        #[serde(default)]
        spin: Spin,
    },
}

/// Where a random sound is picked from
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Pool {
    /// One of Voicemod's soundboards, by its id
    Soundboard {
        id: String,
    },
    /// The sounds on one of the user's own pages
    Page {
        id: String,
    },
    Sounds {
        sounds: Vec<Picked>,
    },
}

/// A sound by Voicemod's id, with its name for when Voicemod is away
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
pub struct Picked {
    pub id: String,
    #[serde(default)]
    pub name: String,
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Spin {
    Short,
    #[default]
    Medium,
    Long,
}

impl Spin {
    pub fn duration(self) -> Duration {
        Duration::from_millis(match self {
            Self::Short => 2000,
            Self::Medium => 3500,
            Self::Long => 6000,
        })
    }
}

/// The keys a shortcut presses down first, before the others
pub const MODIFIERS: [&str; 4] = ["ctrl", "alt", "shift", "meta"];
/// The keys that work alone, even with another program's window in front
pub const MEDIA_KEYS: [&str; 6] = [
    "playPause",
    "nextTrack",
    "previousTrack",
    "volumeUp",
    "volumeDown",
    "volumeMute",
];
/// The keypad's, by what they type
const NUMPAD_KEYS: [&str; 15] = [
    "num0",
    "num1",
    "num2",
    "num3",
    "num4",
    "num5",
    "num6",
    "num7",
    "num8",
    "num9",
    "numAdd",
    "numSubtract",
    "numMultiply",
    "numDivide",
    "numDecimal",
];
const NAMED_KEYS: [&str; 15] = [
    "space",
    "enter",
    "tab",
    "escape",
    "backspace",
    "delete",
    "up",
    "down",
    "left",
    "right",
    "home",
    "end",
    "pageUp",
    "pageDown",
    // Beside the left Shift on European keyboards: "<" on an Italian one
    "intlBackslash",
];
const PUNCTUATION: &str = "`-=[]\\;',./";

/// A key the window can record: a letter, a digit, F1 to F20, a named key, a keypad key, a modifier, a media key or
/// punctuation.
pub fn known_key(name: &str) -> bool {
    let mut chars = name.chars();
    let single = match (chars.next(), chars.next()) {
        (Some(only), None) => Some(only),
        _ => None,
    };
    single.is_some_and(|key| key.is_ascii_uppercase() || key.is_ascii_digit() || PUNCTUATION.contains(key))
        || name
            .strip_prefix('F')
            .and_then(|number| number.parse::<u8>().ok())
            .is_some_and(|number| (1..=20).contains(&number) && !name.starts_with("F0"))
        || NAMED_KEYS.contains(&name)
        || NUMPAD_KEYS.contains(&name)
        || MODIFIERS.contains(&name)
        || MEDIA_KEYS.contains(&name)
}

impl Task {
    /// A random sound and the roulette play Voicemod's sounds; the others work with Voicemod closed
    pub fn needs_voicemod(&self) -> bool {
        matches!(self, Self::RandomSound { .. } | Self::Roulette { .. })
    }

    /// Points a random pick at a sound's new copy in Voicemod: whether it had the old one
    pub fn replace_sound(&mut self, old: &str, new_id: &str, new_name: &str) -> bool {
        let Self::RandomSound {
            from: Pool::Sounds { sounds },
            ..
        } = self
        else {
            return false;
        };
        let mut replaced = false;
        for picked in sounds.iter_mut().filter(|picked| picked.id == old) {
            picked.id = new_id.to_string();
            picked.name = new_name.to_string();
            replaced = true;
        }
        replaced
    }

    /// As the editor names it, for the window's icons
    pub fn kind(&self) -> &'static str {
        match self {
            Self::Shortcut { .. } => "shortcut",
            Self::Open { .. } => "open",
            Self::Type { .. } => "type",
            Self::RandomSound { .. } => "randomSound",
            Self::Roulette { .. } => "roulette",
        }
    }

    /// Within what the editor allows: known keys, short texts and ids. One still being filled in is kept, and does
    /// nothing until it is; None for what the editor never makes.
    pub fn checked(self) -> Option<Self> {
        match self {
            Self::Shortcut { keys, hold } => {
                let mut kept: Vec<String> = Vec::new();
                for key in keys.into_iter().filter(|key| known_key(key)) {
                    if !kept.contains(&key) {
                        kept.push(key);
                    }
                }
                kept.truncate(MAX_KEYS);
                // A media key goes alone
                let media = kept.iter().find(|key| MEDIA_KEYS.contains(&key.as_str())).cloned();
                let keys = media.map_or(kept, |media| vec![media]);
                Some(Self::Shortcut { keys, hold })
            }
            Self::Open { target } => {
                let target = target.trim().to_string();
                (target.len() <= MAX_TARGET).then_some(Self::Open { target })
            }
            Self::Type { text, enter } => {
                // A line break would press Enter: in a chat it sends each line apart
                let text = text
                    .chars()
                    .map(|char| if char == '\n' || char == '\r' { ' ' } else { char })
                    .take(MAX_TEXT)
                    .collect();
                Some(Self::Type { text, enter })
            }
            Self::RandomSound { from, no_repeat } => {
                let from = match from {
                    Pool::Soundboard { id } | Pool::Page { id } if id.len() > MAX_ID => return None,
                    Pool::Sounds { sounds } => Pool::Sounds {
                        sounds: sounds
                            .into_iter()
                            .filter(|sound| sound.id.len() <= MAX_ID)
                            .map(|sound| Picked {
                                name: sound.name.trim().chars().take(MAX_NAME).collect(),
                                id: sound.id,
                            })
                            .take(MAX_SOUNDS)
                            .collect(),
                    },
                    from => from,
                };
                Some(Self::RandomSound { from, no_repeat })
            }
            roulette @ Self::Roulette { .. } => Some(roulette),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn shortcut(keys: &[&str]) -> Task {
        Task::Shortcut {
            keys: keys.iter().map(|key| key.to_string()).collect(),
            hold: false,
        }
    }

    #[test]
    fn knows_the_keys_the_window_records() {
        for key in [
            "A",
            "Z",
            "0",
            "9",
            "F1",
            "F20",
            "space",
            "pageDown",
            "ctrl",
            "meta",
            "playPause",
            ";",
            "/",
            "intlBackslash",
            "num0",
            "numDivide",
        ] {
            assert!(known_key(key), "{key}");
        }
        for key in ["a", "F0", "F21", "F01", "Ctrl", "AB", "", "é", "insert"] {
            assert!(!known_key(key), "{key}");
        }
    }

    #[test]
    fn keeps_a_shortcut_within_what_the_editor_allows() {
        assert_eq!(
            shortcut(&["ctrl", "shift", "M", "M", "nonsense"]).checked(),
            Some(shortcut(&["ctrl", "shift", "M"]))
        );
        assert_eq!(
            shortcut(&["ctrl", "playPause", "A"]).checked(),
            Some(shortcut(&["playPause"]))
        );
        assert_eq!(
            shortcut(&["alt"]).checked(),
            Some(shortcut(&["alt"])),
            "a push-to-talk on Alt"
        );
        assert_eq!(shortcut(&[]).checked(), Some(shortcut(&[])), "not recorded yet");
    }

    #[test]
    fn cuts_long_texts_and_targets() {
        let long = Task::Type {
            text: "x".repeat(MAX_TEXT + 10),
            enter: false,
        };
        let Some(Task::Type { text, .. }) = long.checked() else {
            panic!("kept")
        };
        assert_eq!(text.chars().count(), MAX_TEXT);
        let lines = Task::Type {
            text: "GG\nsee you".into(),
            enter: false,
        };
        assert_eq!(
            lines.checked(),
            Some(Task::Type {
                text: "GG see you".into(),
                enter: false
            }),
            "on one line"
        );
        assert_eq!(
            Task::Open { target: "  ".into() }.checked(),
            Some(Task::Open { target: String::new() })
        );
        assert_eq!(
            Task::Open {
                target: "x".repeat(MAX_TARGET + 1)
            }
            .checked(),
            None
        );
    }

    #[test]
    fn reads_the_editors_json() {
        let task: Task =
            serde_json::from_str(r#"{"does":"randomSound","from":{"kind":"page","id":"page-1"},"noRepeat":true}"#)
                .unwrap();
        assert_eq!(
            task,
            Task::RandomSound {
                from: Pool::Page { id: "page-1".into() },
                no_repeat: true
            }
        );
        let task: Task = serde_json::from_str(r#"{"does":"roulette"}"#).unwrap();
        assert_eq!(
            task,
            Task::Roulette {
                voices: false,
                spin: Spin::Medium
            }
        );
    }

    #[test]
    fn a_random_pick_follows_a_sound_sent_again() {
        let picked = |id: &str, name: &str| Picked {
            id: id.into(),
            name: name.into(),
        };
        let mut task = Task::RandomSound {
            from: Pool::Sounds {
                sounds: vec![picked("old", "Laugh"), picked("other", "Horn")],
            },
            no_repeat: true,
        };
        assert!(task.replace_sound("old", "new", "Laugh 2"));
        assert_eq!(
            task,
            Task::RandomSound {
                from: Pool::Sounds {
                    sounds: vec![picked("new", "Laugh 2"), picked("other", "Horn")],
                },
                no_repeat: true,
            }
        );
        assert!(!task.replace_sound("old", "newer", "Laugh 3"), "already replaced");
        let mut page = Task::RandomSound {
            from: Pool::Page { id: "old".into() },
            no_repeat: false,
        };
        assert!(!page.replace_sound("old", "new", "Laugh 2"), "a page is no sound");
        assert!(!shortcut(&["A"]).replace_sound("old", "new", "Laugh 2"));
    }
}
