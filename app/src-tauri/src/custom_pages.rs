//! The user's own pages of 36 pads, made in the window's Pages editor and kept in a JSON file in the app's config
//! folder. They come first on the board, before Voicemod's soundboards (docs/project.md, section 8).

use crate::pictures;
use crate::press_again::PressAgain;
use crate::protocol::{Effect, PAD_COUNT};
use crate::soundboard::{Action, Pad, PlaybackMode, Soundboard, Voice};
use crate::tasks::Task;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;
use tauri::{AppHandle, Emitter, Manager, State};

pub const FILE_NAME: &str = "pages.json";
/// Before every id the editor makes, so a page never takes a soundboard's id, nor the Favourites' or the Voices'
pub const ID_PREFIX: &str = "page-";
const PADS: usize = PAD_COUNT as usize;
const MAX_PAGES: usize = 50;
/// In characters, as the editor allows
const MAX_NAME: usize = 24;
const MAX_LABEL: usize = 20;
/// Voicemod's ids are 36 characters, the editor's about 40
pub const MAX_ID: usize = 64;
/// A sound's or a voice's name, kept for when Voicemod is away
const MAX_ITEM_NAME: usize = 100;

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPage {
    /// Made by the editor, never one of Voicemod's soundboard ids
    pub id: String,
    pub name: String,
    /// One per pad, from the top left; null for an empty pad
    #[serde(deserialize_with = "pads_known")]
    pub pads: Vec<Option<CustomPad>>,
    /// Kept without empty pads between the others: the editor moves the next ones up when one is cleared
    #[serde(default)]
    pub compact: bool,
}

/// A pad this app does not know, from another version, is left empty rather than losing the page.
fn pads_known<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Vec<Option<CustomPad>>, D::Error> {
    let pads = Vec::<Value>::deserialize(deserializer)?;
    Ok(pads.into_iter().map(|pad| CustomPad::deserialize(pad).ok()).collect())
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CustomPad {
    #[serde(flatten)]
    pub content: Content,
    /// Shown instead of its own name, when not empty
    #[serde(default)]
    pub label: String,
    /// The LED's colour at rest, instead of its kind's
    #[serde(default)]
    pub colour: Option<[u8; 3]>,
    /// How the LED moves at rest
    #[serde(
        default,
        deserialize_with = "crate::protocol::known_effect",
        skip_serializing_if = "Effect::is_solid"
    )]
    pub animation: Effect,
    /// A sound's, when pressed again: instead of the one set for every pad
    #[serde(
        default,
        deserialize_with = "crate::press_again::known",
        skip_serializing_if = "Option::is_none"
    )]
    pub press_again: Option<PressAgain>,
    /// A sound's volume when started from this pad, in percent: Voicemod's own when none, or when unreadable
    #[serde(default, deserialize_with = "percent", skip_serializing_if = "Option::is_none")]
    pub volume: Option<u8>,
}

/// A volume this app cannot read leaves the pad as it is, at Voicemod's own volume
fn percent<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Option<u8>, D::Error> {
    let value = Option::<Value>::deserialize(deserializer)?;
    Ok(value
        .and_then(|value| value.as_u64())
        .filter(|percent| *percent <= 100)
        .map(|percent| percent as u8))
}

#[derive(Clone, Debug, Deserialize, PartialEq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Content {
    /// By Voicemod's id, with its name when picked, for the editor to show while Voicemod is away or once it is gone
    Sound {
        id: String,
        #[serde(default)]
        name: String,
    },
    Voice {
        id: String,
        #[serde(default)]
        name: String,
    },
    Action {
        action: Action,
        /// The page a GoToPage action opens, by its id
        #[serde(default, skip_serializing_if = "Option::is_none")]
        page: Option<String>,
    },
    /// One of the user's macros, by its id
    Macro { id: String },
    /// One of the actions with options of their own
    Task { task: Task },
}

pub struct CustomPagesState(Mutex<Vec<CustomPage>>);

impl CustomPagesState {
    pub fn get(&self) -> Vec<CustomPage> {
        self.0.lock().unwrap().clone()
    }
}

/// What the editor picks from: Voicemod's sounds and voices as it last sent them, kept while Voicemod is away
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Library {
    soundboards: Vec<LibrarySoundboard>,
    voices: Vec<LibraryItem>,
    /// Whether the board has a Favourites page
    favourites: bool,
    /// Whether it still has one with only the sounds in the licence shown
    licensed_favourites: bool,
    /// The sounds' lengths known so far, in seconds
    #[serde(skip)]
    lengths: HashMap<String, f32>,
    /// As Voicemod knows them from their files, which comes first
    #[serde(skip)]
    file_lengths: HashMap<String, f32>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
struct LibrarySoundboard {
    id: String,
    name: String,
    /// Made by the user in Voicemod
    custom: bool,
    sounds: Vec<LibraryItem>,
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
struct LibraryItem {
    id: String,
    name: String,
    /// Within the user's licence
    enabled: bool,
    /// On the pad-image scheme (src/pictures.rs)
    picture: Option<String>,
    /// A sound's, in seconds, once known
    length: Option<f32>,
    /// A sound's mode in Voicemod
    mode: Option<PlaybackMode>,
    /// A sound that stops every other one when it starts, as Voicemod is set
    stops_others: bool,
}

impl Library {
    /// A sound's name, from whichever soundboard has it
    pub fn sound_name(&self, id: &str) -> Option<String> {
        self.soundboards
            .iter()
            .flat_map(|soundboard| &soundboard.sounds)
            .find(|sound| sound.id == id)
            .map(|sound| sound.name.clone())
    }

    pub fn set_soundboards(&mut self, soundboards: &[Soundboard]) {
        let favourites = || {
            soundboards
                .iter()
                .flat_map(|soundboard| &soundboard.sounds)
                .filter(|sound| sound.favorited)
        };
        self.favourites = favourites().next().is_some();
        self.licensed_favourites = favourites().any(|sound| sound.enabled);
        self.soundboards = soundboards
            .iter()
            .map(|soundboard| LibrarySoundboard {
                id: soundboard.id.clone(),
                name: soundboard.name.clone(),
                custom: soundboard.custom,
                sounds: soundboard
                    .sounds
                    .iter()
                    .map(|sound| LibraryItem {
                        length: self.length(&sound.id),
                        ..item(Pad::Sound(sound.clone()))
                    })
                    .collect(),
            })
            .collect();
    }

    pub fn set_lengths(&mut self, lengths: &HashMap<String, Duration>) {
        self.lengths = lengths
            .iter()
            .map(|(id, length)| (id.clone(), length.as_secs_f32()))
            .collect();
        self.show_lengths();
    }

    pub fn set_file_lengths(&mut self, lengths: &HashMap<String, f32>) {
        self.file_lengths.clone_from(lengths);
        self.show_lengths();
    }

    fn length(&self, sound: &str) -> Option<f32> {
        self.file_lengths
            .get(sound)
            .or_else(|| self.lengths.get(sound))
            .copied()
    }

    fn show_lengths(&mut self) {
        let mut soundboards = std::mem::take(&mut self.soundboards);
        for sound in soundboards.iter_mut().flat_map(|soundboard| &mut soundboard.sounds) {
            sound.length = self.length(&sound.id);
        }
        self.soundboards = soundboards;
    }

    /// Whether Voicemod has sent its soundboards
    pub fn has_soundboards(&self) -> bool {
        !self.soundboards.is_empty()
    }

    /// The user's own soundboards in Voicemod, where new sounds go
    pub fn own_soundboards(&self) -> Vec<String> {
        self.soundboards
            .iter()
            .filter(|soundboard| soundboard.custom)
            .map(|soundboard| soundboard.id.clone())
            .collect()
    }

    pub fn set_voices(&mut self, voices: &[Voice]) {
        self.voices = voices.iter().map(|voice| item(Pad::Voice(voice.clone()))).collect();
    }
}

fn item(pad: Pad) -> LibraryItem {
    let stops_others = matches!(&pad, Pad::Sound(sound) if sound.stop_other_sounds);
    let (id, name, mode) = match &pad {
        Pad::Sound(sound) => (sound.id.clone(), sound.name.clone(), Some(sound.playback_mode)),
        Pad::Voice(voice) => (voice.id.clone(), voice.name.clone(), None),
        Pad::Action { name, .. } | Pad::Macro { name, .. } | Pad::Task { name, .. } => {
            (String::new(), name.clone(), None)
        }
    };
    LibraryItem {
        id,
        name,
        enabled: pad.enabled(),
        picture: pictures::path(&pad),
        length: None,
        mode,
        stops_others,
    }
}

#[derive(Default)]
pub struct LibraryState(pub Mutex<Library>);

/// Within what the editor offers: unique ids of its own, at most 50 pages of 36 pads, short names.
pub fn checked(pages: Vec<CustomPage>) -> Vec<CustomPage> {
    let mut ids = HashSet::new();
    pages
        .into_iter()
        .filter(|page| id_kept(&page.id, &mut ids))
        .take(MAX_PAGES)
        .enumerate()
        .map(|(index, mut page)| {
            page.name = shortened(&page.name, MAX_NAME);
            if page.name.is_empty() {
                page.name = format!("#{}", index + 1);
            }
            page.pads.resize(PADS, None);
            for slot in &mut page.pads {
                if slot.as_ref().is_some_and(|pad| !pad_kept(pad)) {
                    *slot = None;
                }
                let Some(pad) = slot else { continue };
                pad.label = shortened(&pad.label, MAX_LABEL);
                match &mut pad.content {
                    Content::Sound { name, .. } | Content::Voice { name, .. } => *name = shortened(name, MAX_ITEM_NAME),
                    Content::Task { task } => {
                        if let Some(kept) = task.clone().checked() {
                            *task = kept;
                        }
                    }
                    Content::Action { .. } | Content::Macro { .. } => {}
                }
                // Only a sound plays again, and has a volume
                if !matches!(pad.content, Content::Sound { .. }) {
                    pad.press_again = None;
                    pad.volume = None;
                }
                pad.volume = pad.volume.map(|volume| volume.min(100));
            }
            // Whoever emptied a pad, the editor or a sound deleted elsewhere, the ones after it move up
            if page.compact {
                let filled: Vec<_> = page.pads.drain(..).flatten().map(Some).collect();
                page.pads = filled;
                page.pads.resize(PADS, None);
            }
            page
        })
        .collect()
}

/// Page by page and pad by pad, so that what cannot be read is left out alone: the pages kept, and how many pages and
/// pads were left out. Pads past the board's are cut before they are read, and numbers brought into range.
pub fn from_values(values: Vec<Value>) -> (Vec<CustomPage>, usize, usize) {
    let count = values.len();
    let mut ids = HashSet::new();
    let mut dropped_pads = 0;
    let mut read = Vec::new();
    for mut value in values {
        if read.len() == MAX_PAGES {
            break;
        }
        let mut dropped = 0;
        if let Some(pads) = value.get_mut("pads").and_then(Value::as_array_mut) {
            dropped += pads.iter().skip(PADS).filter(|pad| !pad.is_null()).count();
            pads.truncate(PADS);
            pads.iter_mut().for_each(colour_into_range);
            dropped += pads
                .iter()
                .filter(|pad| !pad.is_null() && CustomPad::deserialize(*pad).map_or(true, |pad| !pad_kept(&pad)))
                .count();
        }
        let Ok(page) = CustomPage::deserialize(value) else {
            continue;
        };
        if id_kept(&page.id, &mut ids) {
            dropped_pads += dropped;
            read.push(page);
        }
    }
    let pages = checked(read);
    let dropped_pages = count - pages.len();
    (pages, dropped_pages, dropped_pads)
}

/// One of the editor's ids, not seen before
fn id_kept(id: &str, ids: &mut HashSet<String>) -> bool {
    id.starts_with(ID_PREFIX) && id.len() <= MAX_ID && ids.insert(id.to_string())
}

/// A number in a hand-made file at the nearest whole one in range, rather than losing what holds it
pub fn into_range(value: &mut Value, min: f64, max: f64) {
    if let Some(number) = value.as_f64() {
        *value = Value::from(number.clamp(min, max).round() as u64);
    }
}

/// A pad's or a macro's LED colour, each part 0 to 255
pub fn colour_into_range(item: &mut Value) {
    if let Some(colour) = item.get_mut("colour").and_then(Value::as_array_mut) {
        for part in colour {
            into_range(part, 0.0, 255.0);
        }
    }
}

/// Ids no longer than any the app makes or Voicemod uses
fn pad_kept(pad: &CustomPad) -> bool {
    match &pad.content {
        Content::Sound { id, .. } | Content::Voice { id, .. } | Content::Macro { id } => id.len() <= MAX_ID,
        Content::Action { page, .. } => page.as_ref().is_none_or(|page| page.len() <= MAX_ID),
        Content::Task { task } => task.clone().checked().is_some(),
    }
}

fn shortened(text: &str, max: usize) -> String {
    text.trim().chars().take(max).collect()
}

/// The saved pages, or none.
pub fn load(app: &AppHandle) -> CustomPagesState {
    let saved = path(app).and_then(|path| fs::read_to_string(path).ok());
    let pages = match saved.map(|text| serde_json::from_str::<Vec<Value>>(&text)) {
        Some(Ok(pages)) => from_values(pages).0,
        Some(Err(error)) => {
            // Kept aside rather than written over at the next save
            crate::errors::log(format!("unreadable pages, starting without: {error}"));
            if let Some(path) = path(app) {
                let _ = fs::rename(&path, path.with_extension("json.unreadable"));
            }
            Vec::new()
        }
        None => Vec::new(),
    };
    CustomPagesState(Mutex::new(pages))
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(FILE_NAME))
}

fn save(app: &AppHandle, pages: &[CustomPage]) -> Result<(), String> {
    let path = path(app).ok_or("no config folder")?;
    let folder = path.parent().ok_or("no config folder")?;
    fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    let text = serde_json::to_string_pretty(pages).map_err(|error| error.to_string())?;
    // Written aside first, so a crash never leaves half a file
    let written = path.with_extension("json.new");
    fs::write(&written, text).map_err(|error| crate::errors::in_english(&error))?;
    fs::rename(&written, &path).map_err(|error| crate::errors::in_english(&error))
}

#[tauri::command]
pub fn custom_pages(state: State<CustomPagesState>) -> Vec<CustomPage> {
    state.get()
}

#[tauri::command]
pub fn set_custom_pages(app: AppHandle, pages: Vec<CustomPage>) -> Result<Vec<CustomPage>, String> {
    apply(&app, pages)
}

/// The pages in use at once, everywhere, then saved
pub fn apply(app: &AppHandle, pages: Vec<CustomPage>) -> Result<Vec<CustomPage>, String> {
    let pages = checked(pages);
    app.state::<CustomPagesState>().0.lock().unwrap().clone_from(&pages);
    crate::device::apply_custom_pages(app, pages.clone());
    let _ = app.emit("custom-pages", &pages);
    save(app, &pages).inspect_err(|error| crate::errors::log(format!("cannot save the pages: {error}")))?;
    Ok(pages)
}

#[tauri::command]
pub fn library(state: State<LibraryState>) -> Library {
    state.0.lock().unwrap().clone()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_knows_when_the_licence_leaves_favourites_without_a_page() {
        use crate::soundboard::Sound;
        use crate::soundboard::tests::{sound, soundboard};
        let locked = Sound {
            favorited: true,
            enabled: false,
            ..sound("s1")
        };
        let mut library = Library::default();
        library.set_soundboards(&[soundboard("b1", vec![locked.clone(), sound("s2")])]);
        let sent = serde_json::to_value(&library).unwrap();
        assert_eq!(sent["favourites"], true);
        assert_eq!(sent["licensedFavourites"], false);
        library.set_soundboards(&[soundboard(
            "b1",
            vec![
                locked,
                Sound {
                    favorited: true,
                    ..sound("s2")
                },
            ],
        )]);
        assert_eq!(serde_json::to_value(&library).unwrap()["licensedFavourites"], true);
    }

    #[test]
    fn reads_and_writes_the_pages_file() {
        let json = r#"[{"id": "page-1", "name": "Gaming", "pads": [
            {"kind": "sound", "id": "s1", "name": "Honk", "label": "Fail", "colour": [255, 140, 40],
                "pressAgain": "pause", "volume": 30},
            {"kind": "sound", "id": "s2", "volume": 300},
            {"kind": "voice", "id": "v1", "pressAgain": "bounce"},
            {"kind": "action", "action": "muteMic"},
            {"kind": "action", "action": "goToPage", "page": "page-2"},
            {"kind": "action", "action": "somethingNew"},
            {"kind": "macro", "steps": []}]}]"#;
        let pages: Vec<CustomPage> = serde_json::from_str(json).unwrap();
        let pads = &pages[0].pads;
        assert_eq!(
            pads[0],
            Some(CustomPad {
                content: Content::Sound {
                    id: "s1".into(),
                    name: "Honk".into()
                },
                label: "Fail".into(),
                colour: Some([255, 140, 40]),
                animation: Default::default(),
                press_again: Some(PressAgain::Pause),
                volume: Some(30),
            })
        );
        assert!(
            matches!(&pads[1], Some(CustomPad { volume: None, .. })),
            "a volume it cannot read leaves the pad"
        );
        assert!(
            matches!(&pads[2], Some(CustomPad { content: Content::Voice { id, .. }, press_again: None, .. }) if id == "v1")
        );
        assert!(matches!(
            &pads[4],
            Some(CustomPad { content: Content::Action { action: Action::GoToPage, page: Some(page) }, .. }) if page == "page-2"
        ));
        assert_eq!(pads[5..], [None, None], "pads of another version stay empty");

        let written = serde_json::to_string(&pages).unwrap();
        assert_eq!(serde_json::from_str::<Vec<CustomPage>>(&written).unwrap(), pages);
    }

    #[test]
    fn keeps_the_pages_within_what_the_editor_offers() {
        let page = |id: &str, name: &str| CustomPage {
            id: id.into(),
            name: name.into(),
            compact: false,
            pads: vec![Some(CustomPad {
                content: Content::Action {
                    action: Action::MuteMic,
                    page: None,
                },
                label: "  a label far too long for the display  ".into(),
                colour: None,
                animation: Default::default(),
                press_again: Some(PressAgain::Stop),
                volume: None,
            })],
        };
        let pages = checked(vec![
            page("page-a", "  Gaming  "),
            page("page-a", "Again"),
            page("favourites", "Not an id of its own"),
            page("page-b", " "),
        ]);

        let names: Vec<_> = pages.iter().map(|page| page.name.as_str()).collect();
        assert_eq!(names, ["Gaming", "#2"]);
        assert_eq!(pages[0].pads.len(), PADS);
        let pad = pages[0].pads[0].as_ref().unwrap();
        assert_eq!(pad.label, "a label far too long");
        assert_eq!(pad.press_again, None, "an action is not played again");
    }

    #[test]
    fn a_page_without_gaps_closes_up() {
        let sound = |id: &str| {
            Some(CustomPad {
                content: Content::Sound {
                    id: id.into(),
                    name: id.into(),
                },
                label: String::new(),
                colour: None,
                animation: Default::default(),
                press_again: None,
                volume: None,
            })
        };
        let pads = vec![sound("s1"), None, sound("s3"), None, None, sound("s6")];
        let page = |compact| CustomPage {
            id: "page-a".into(),
            name: "Gaming".into(),
            compact,
            pads: pads.clone(),
        };
        let ids = |page: &CustomPage| -> Vec<Option<String>> {
            page.pads[..4]
                .iter()
                .map(|pad| match pad.as_ref().map(|pad| &pad.content) {
                    Some(Content::Sound { id, .. }) => Some(id.clone()),
                    _ => None,
                })
                .collect()
        };
        let closed = &checked(vec![page(true)])[0];
        assert_eq!(
            ids(closed),
            [Some("s1".into()), Some("s3".into()), Some("s6".into()), None]
        );
        assert_eq!(closed.pads.len(), PADS);
        let open = &checked(vec![page(false)])[0];
        assert_eq!(
            ids(open),
            [Some("s1".into()), None, Some("s3".into()), None],
            "gaps stay where allowed"
        );
    }

    #[test]
    fn long_ids_and_names_on_pads_are_cut_or_left_out() {
        let long = "x".repeat(65);
        let pads: Vec<Value> = vec![
            serde_json::json!({"kind": "sound", "id": long, "name": "Honk"}),
            serde_json::json!({"kind": "sound", "id": "s1", "name": "n".repeat(500)}),
            serde_json::json!({"kind": "action", "action": "goToPage", "page": long}),
            serde_json::json!({"kind": "macro", "id": long}),
            serde_json::json!({"kind": "voice", "id": "v1", "name": "Dark"}),
        ];
        let value = serde_json::json!([{"id": "page-1", "name": "Mine", "pads": pads}]);
        let (pages, dropped_pages, dropped_pads) = from_values(serde_json::from_value(value).unwrap());
        assert_eq!((dropped_pages, dropped_pads), (0, 3));
        let pads = &pages[0].pads;
        assert_eq!(pads[0], None);
        assert!(
            matches!(&pads[1], Some(CustomPad { content: Content::Sound { name, .. }, .. }) if name.chars().count() == MAX_ITEM_NAME)
        );
        assert_eq!(pads[2..4], [None, None]);
        assert!(pads[4].is_some());
    }

    #[test]
    fn reads_page_by_page_and_counts_what_it_leaves_out() {
        let values = serde_json::json!([
            {"id": "page-1", "name": "Mine", "pads": [{"kind": "sound", "id": "s1"}, {"kind": "flying"}, null, 7]},
            {"id": "page-2", "name": "Broken", "pads": 7},
            {"id": "favourites", "name": "Not its own id", "pads": []},
            "not a page",
            {"id": "page-1", "name": "Twice", "pads": []}
        ]);
        let (pages, dropped_pages, dropped_pads) = from_values(serde_json::from_value(values).unwrap());
        let names: Vec<_> = pages.iter().map(|page| page.name.as_str()).collect();
        assert_eq!(names, ["Mine"]);
        assert_eq!((dropped_pages, dropped_pads), (4, 2));
    }

    #[test]
    fn counts_what_it_leaves_out_once_and_past_the_last_pad() {
        let sound = serde_json::json!({"kind": "sound", "id": "s1"});
        let mut pads = vec![sound.clone(); PADS];
        pads.extend([sound.clone(), serde_json::Value::Null, sound.clone()]);
        let values = serde_json::json!([
            {"id": "page-1", "name": "Long", "pads": pads},
            // Left out as a page: its pads are not counted again
            {"id": "bad", "name": "x", "pads": [{"kind": "flying"}, {"kind": "flying"}]},
            {"id": "page-2", "name": "Bright", "pads": [{"kind": "sound", "id": "s1", "colour": [300, -5, 12.6]}]}
        ]);
        let (pages, dropped_pages, dropped_pads) = from_values(serde_json::from_value(values).unwrap());
        assert_eq!((pages.len(), dropped_pages, dropped_pads), (2, 1, 2));
        assert_eq!(pages[0].pads.len(), PADS);
        assert_eq!(pages[1].pads[0].as_ref().unwrap().colour, Some([255, 0, 13]));
    }
}
