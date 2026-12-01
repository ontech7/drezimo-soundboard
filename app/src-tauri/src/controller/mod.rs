//! What the device does, as in the simulator: the pads play the sounds of the current page, the function keys and
//! the knob drive Voicemod and the pages, and the LEDs and the display show what Voicemod is doing. Plain logic: it
//! gets each input with the time it happened and queues the messages for the board and the requests for Voicemod.

mod games;
mod knob;
mod overlay;
mod overrides;
mod pad_recording;
mod preview;
mod replay;
mod running;
mod screen;
mod screen_display;
mod show;
mod tasks;
mod wheel;
mod window;

pub use games::{Beep, Game, RoomView};
pub use pad_recording::PadRecording;
pub use running::MacroProgress;
pub use show::BoardShow;
pub use window::BoardView;

use crate::custom_pages::CustomPage;
use crate::display::Animator;
use crate::display::Frame;
use crate::display::texts::{ENGLISH, Texts};
use crate::knob::{Gesture, Gestures, KnobSettings};
use crate::macros::Macro;
use crate::mixer::{Channel, Mixer};
use crate::overlay::{Content as OverlayContent, Notice};
use crate::playback::{LoggedSound, Playback, State};
use crate::press_again::{self, ByMode, Command, Outcome};
use crate::protocol::{BoardMessage, COLUMNS, Effect, LED_COUNT, Led, PAD_COUNT, ROWS};
use crate::settings::ScreenDisplaySettings;
use crate::soundboard::{self, Action, Pad, Page, PlaybackMode, ShownPages, Sound, Soundboard, Voice};
use crate::stats::Event as Stat;
use crate::style::{Move, Shown as StyleShown, StyleMeter};
use crate::tasks::Task;
use crate::voicemod::{Request, VoicemodEvent, VoicemodStatus};
use crate::voicemod_log::{self, LogEvent, LogInput, LogLine, LogTracker};
use crate::wheel::WheelSettings;
pub use overrides::OwnOptions;
use serde::Serialize;
use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::mem;
use std::time::{Duration, Instant};

const PADS: usize = PAD_COUNT as usize;
/// How long a pressed pad shows yellow
const PRESS_FLASH: Duration = Duration::from_millis(200);
/// How long a pad outside the licence blinks red once pressed
const REFUSED_BLINK: Duration = Duration::from_millis(1200);
/// A key-up sent right after the key-down can leave a sound stuck in Voicemod (docs/project.md, section 8)
const MIN_HOLD: Duration = Duration::from_millis(200);
/// How long the soundboard menu stays open after the knob last moved
const MENU_TIME: Duration = Duration::from_secs(6);
/// The options a new bridge connection reads for the macros, unless read this recently: Voicemod's servers turn
/// away reads too close together
const OPTIONS_READ_AGAIN: Duration = Duration::from_secs(10);
/// How long a peeked name stays after the press
const PEEK_TIME: Duration = Duration::from_millis(2500);

// Function keys, from the left
const PREV: u8 = 0;
const NEXT: u8 = 1;
const STOP: u8 = 2;
const MUTE_ME: u8 = 3;
const VOICE: u8 = 4;
const HEAR_ME: u8 = 5;

// The simulator's colours
const BLUE: [u8; 3] = [47, 107, 255];
const PURPLE: [u8; 3] = [150, 80, 255];
const YELLOW: [u8; 3] = [255, 210, 26];
const GREEN: [u8; 3] = [34, 224, 90];
const DIM_RED: [u8; 3] = [90, 16, 16];
const RED: [u8; 3] = [255, 42, 42];
const WHITE: [u8; 3] = [120, 120, 130];
const AMBER: [u8; 3] = [255, 140, 0];
const CYAN: [u8; 3] = [0, 200, 220];
const PINK: [u8; 3] = [255, 60, 160];
const MAGENTA: [u8; 3] = [200, 60, 255];
const TEAL: [u8; 3] = [24, 200, 180];
const LIME: [u8; 3] = [123, 224, 74];
const GOLD: [u8; 3] = [255, 176, 32];
/// The peeked pad and the row the overview shows
const HIGHLIGHT: [u8; 3] = [200, 200, 210];

#[derive(Debug, PartialEq)]
pub enum Output {
    Board(String),
    Voicemod(Request),
    /// A new picture for the display, whether or not a board shows it
    Display(Frame),
    /// What the PC overlay shows now, or None to hide it
    Overlay(Option<OverlayContent>),
    /// For the error list of the support report
    Log(String),
    /// What the knob just did, for the window's list of key presses
    Gesture(Gesture),
    /// The sounds whose options a macro changed in Voicemod, as they were, to keep in case the app closes meanwhile
    Overrides(HashMap<String, OwnOptions>),
    /// Whether Drezimo's display shows on the PC screen now
    ScreenDisplay(bool),
    /// The style meter as it is now, or None once it went out
    Style(Option<StyleShown>),
    /// Save the instant replay's last seconds: what it did comes back to `replay_saved`
    SaveReplay,
    /// An empty pad held: what it recorded comes back to `pad_recorded`
    PadRecording(PadRecording),
    /// Keys, a text or a program, for the program in front
    Computer(crate::computer::Command),
    /// Something the Wrapped counts
    Stat(crate::stats::Event),
    /// A game's sound, for the computer's own output
    Beep(Beep),
}

#[derive(Clone, Debug, PartialEq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PageSummary {
    pub name: String,
    pub part: usize,
    pub parts: usize,
    pub number: usize,
    pub count: usize,
}

/// A held pad whose release does something to its sound
struct HeldSound {
    sound: Sound,
    since: Instant,
    /// Sent on release, if the sound still plays
    release: Command,
}

/// The row the overview shows, and until when: None while the knob is held, the row then going with it
struct RowShown {
    row: usize,
    until: Option<Instant>,
}

/// A volume the knob changed, on the display for a while
struct Level {
    label: String,
    percent: u16,
    max: u16,
    until: Instant,
}

/// What the knob sends to Voicemod at most once in a while, the last value always
#[derive(Clone, PartialEq, Eq, Hash)]
enum KnobSend {
    Channel(Channel),
    Sound(String),
    Voice,
}

struct Menu {
    selected: usize,
    until: Instant,
}

struct Peek {
    pad: u8,
    until: Instant,
}

/// Why the user did not hear a sound that played: only the others did
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum MutedBy {
    /// Voicemod's Mute for me
    Switch,
    /// The soundboard's volume for them, at zero in Voicemod's mixer
    Volume,
}

#[derive(Default)]
struct Switches {
    mute_for_me: bool,
    voice_changer: bool,
    hear_myself: bool,
    mic_muted: bool,
    background: bool,
}

pub struct Controller {
    texts: &'static Texts,
    voicemod: VoicemodStatus,
    switches: Switches,
    pages: Vec<Page>,
    page: usize,
    /// The page to show again when the soundboards come back after Voicemod was away: soundboard and part
    resume: Option<(String, usize)>,
    playback: Playback,
    /// What a pad does when pressed again, unless the user picked it for that pad
    press_again: ByMode,
    /// Voicemod's bridge was found: a single sound can be stopped
    single_stop: bool,
    /// Voicemod's sounds as its log tells them
    log: LogTracker,
    /// As Voicemod last sent them, for the pages
    soundboards: Vec<Soundboard>,
    voices: Vec<Voice>,
    /// The user's own, made in the window
    custom: Vec<CustomPage>,
    macros: Vec<Macro>,
    /// The macro running, if any
    running: Option<running::Running>,
    /// The Macro editor's Try is starting one
    trying: bool,
    /// The sound the Pages editor previews
    preview: Option<String>,
    /// The style meter, while turned on
    style: Option<StyleMeter>,
    /// The voice loaded in Voicemod, and the one a pad asked for, until Voicemod confirms it
    current_voice: Option<String>,
    voice_asked: Option<String>,
    /// The soundboards came since Voicemod connected: until then the pages are not complete
    soundboards_loaded: bool,
    /// Every sound of every soundboard, by id
    sounds: HashMap<String, Sound>,
    /// The pads held down. The sound is kept, so its key-up still reaches it after a page change.
    held: HashMap<u8, Option<HeldSound>>,
    /// Those of them held from the window: the board and the window release only what they pressed
    window_held: HashSet<u8>,
    /// Until when each pressed pad shows yellow
    flashes: HashMap<u8, Instant>,
    /// Until when each pad outside the licence that was pressed blinks red
    refused: HashMap<u8, Instant>,
    /// Key-ups waiting for the minimum hold, and when they are due
    releases: Vec<(Instant, HeldSound)>,
    /// The keys a held pad keeps down on the computer, until it is let go
    held_keys: HashMap<u8, Vec<String>>,
    /// The sound a random pick played last, not picked again next time when asked
    last_random: Option<String>,
    roulette: Option<tasks::Roulette>,
    /// The Wrapped on the board, while the window shows it
    shown: Option<show::Shown>,
    /// The game room, while it has the board
    room: Option<games::Room>,
    game_records: HashMap<Game, u32>,
    dismissed: show::Dismissed,
    knob: Gestures,
    knob_settings: KnobSettings,
    wheel_settings: WheelSettings,
    /// The action wheel, while open
    wheel: Option<wheel::WheelOpen>,
    shown_pages: ShownPages,
    /// The sounds' volumes the knob set, saved in Voicemod from then
    sound_saves: HashMap<String, (f32, Instant)>,
    /// Each sound's length from its file, as Voicemod told it
    file_lengths: HashMap<String, Duration>,
    /// Turned, or held for a peek, since it went down: the overlay stays a little after it is let go
    knob_used: bool,
    row: Option<RowShown>,
    level: Option<Level>,
    /// Voicemod's volumes, as the knob changes them through its bridge
    mixer: Mixer,
    /// When a volume last went to Voicemod, and the latest one waiting to go
    knob_sent: HashMap<KnobSend, Instant>,
    knob_waiting: HashMap<KnobSend, Request>,
    /// When the sounds' saved volumes were last asked for, and whether they are to be asked again once allowed
    volumes_read: Option<Instant>,
    volumes_read_waiting: bool,
    menu: Option<Menu>,
    peek: Option<Peek>,
    /// The name of the last sound played, or of the last stop, and when
    last: Option<(String, Instant)>,
    /// A sound started while the user could not hear it: only the others did
    muted_play: Option<MutedBy>,
    /// The notice of the volume at zero closed: not shown again until the app starts again
    volume_notice_closed: bool,
    board_connected: bool,
    /// What the board's LEDs show, when known
    leds: [Option<Led>; LED_COUNT],
    /// Draws the display's screens, and sends their frames when they change
    display: Animator,
    /// Until when the overlay shows, besides while the knob is held or the menu open
    overlay_until: Option<Instant>,
    /// How long it shows; None when turned off
    overlay_time: Option<Duration>,
    /// The overlay shows all the time, unless the knob hid it
    overlay_always: bool,
    overlay_hidden: bool,
    /// What the overlay shows, as sent
    overlay: Option<OverlayContent>,
    /// The sounds whose own options a macro turned off in Voicemod, until put back
    overrides: HashMap<String, overrides::Override>,
    /// Those put back a moment ago, as they were, and when
    restored: HashMap<String, (OwnOptions, Instant)>,
    /// When Drezimo's display shows on the PC screen
    screen_display: ScreenDisplaySettings,
    /// Until when it shows after its last action, or for the Overlay page's preview
    display_until: Option<Instant>,
    display_preview_until: Option<Instant>,
    display_shown: bool,
    /// The page last seen, to tell a page change
    display_page: Option<(String, usize)>,
    /// One of its actions was under way at the last update
    display_wanted_before: bool,
    /// The instant replay is on
    replay_on: bool,
    /// Empty pads of the user's own pages record while held
    record_on_pads: bool,
    pad_hold: Option<pad_recording::PadHold>,
    /// The pads whose recordings are being saved, on their pages: one let go while another still uploads
    pad_saving: Vec<(String, u8)>,
    /// What the PC screen tells for a moment, as a replay saved, and until when
    notice: Option<(Notice, Instant)>,
    /// When `update` has something to do without any input
    next_update: Option<Instant>,
    outputs: Vec<Output>,
}

impl Default for Controller {
    fn default() -> Self {
        Self {
            texts: &ENGLISH,
            voicemod: VoicemodStatus::default(),
            switches: Switches::default(),
            pages: Vec::new(),
            page: 0,
            resume: None,
            playback: Playback::default(),
            press_again: ByMode::default(),
            single_stop: false,
            log: LogTracker::default(),
            soundboards: Vec::new(),
            voices: Vec::new(),
            custom: Vec::new(),
            macros: Vec::new(),
            running: None,
            trying: false,
            preview: None,
            style: None,
            current_voice: None,
            voice_asked: None,
            soundboards_loaded: false,
            sounds: HashMap::new(),
            held: HashMap::new(),
            window_held: HashSet::new(),
            flashes: HashMap::new(),
            refused: HashMap::new(),
            releases: Vec::new(),
            held_keys: HashMap::new(),
            last_random: None,
            roulette: None,
            shown: None,
            room: None,
            game_records: HashMap::new(),
            dismissed: show::Dismissed::default(),
            knob: Gestures::default(),
            knob_settings: KnobSettings::default(),
            wheel_settings: WheelSettings::default(),
            wheel: None,
            shown_pages: ShownPages::default(),
            sound_saves: HashMap::new(),
            file_lengths: HashMap::new(),
            knob_used: false,
            row: None,
            level: None,
            mixer: Mixer::default(),
            knob_sent: HashMap::new(),
            knob_waiting: HashMap::new(),
            volumes_read: None,
            volumes_read_waiting: false,
            menu: None,
            peek: None,
            last: None,
            muted_play: None,
            volume_notice_closed: false,
            board_connected: false,
            leds: [None; LED_COUNT],
            display: Animator::default(),
            overlay_until: None,
            overlay_time: Some(overlay::OVERLAY_TIME),
            overlay_always: false,
            overlay_hidden: false,
            overlay: None,
            overrides: HashMap::new(),
            restored: HashMap::new(),
            screen_display: ScreenDisplaySettings::default(),
            display_until: None,
            display_preview_until: None,
            display_shown: false,
            display_page: None,
            display_wanted_before: false,
            replay_on: false,
            record_on_pads: false,
            pad_hold: None,
            pad_saving: Vec::new(),
            notice: None,
            next_update: None,
            outputs: Vec::new(),
        }
    }
}

impl Controller {
    pub fn new(texts: &'static Texts) -> Self {
        Self {
            texts,
            ..Self::default()
        }
    }

    /// The page to show once Voicemod sends its soundboards, as `shown_page` told it in an earlier run.
    pub fn start_on(&mut self, page: (String, usize)) {
        self.resume = Some(page);
    }

    /// The page shown, as soundboard and part, once the pages are complete.
    pub fn shown_page(&self) -> Option<(String, usize)> {
        self.soundboards_loaded.then(|| self.page_id(self.page)).flatten()
    }

    /// The words on the display, in the language picked, the action pads' names among them.
    pub fn set_texts(&mut self, texts: &'static Texts) {
        self.texts = texts;
        if self.pages_wanted() {
            self.rebuild_pages(false);
        }
    }

    /// The user's own pages, as the editor saved them. Shown once Voicemod sends what is on them.
    pub fn set_custom_pages(&mut self, pages: Vec<CustomPage>) {
        self.custom = pages;
        if self.pages_wanted() {
            self.rebuild_pages(false);
        }
    }

    /// Which of Voicemod's pages the board shows besides the user's own.
    pub fn set_shown_pages(&mut self, shown: ShownPages) {
        if shown == self.shown_pages {
            return;
        }
        self.shown_pages = shown;
        if self.pages_wanted() {
            self.rebuild_pages(false);
        }
    }

    /// What a pad does when pressed again, unless the user picked it for that pad.
    pub fn set_press_again(&mut self, by_mode: ByMode) {
        self.press_again = by_mode;
    }

    pub fn set_board_connected(&mut self, connected: bool, now: Instant) {
        if connected == self.board_connected {
            return;
        }
        self.board_connected = connected;
        // A board that connects waits for every LED and a picture; one that went away cannot report its keys' release
        self.leds = [None; LED_COUNT];
        self.display.forget();
        self.knob.reset();
        self.close_wheel();
        self.row = None;
        if connected {
            self.show_overlay(now);
        } else {
            let held: Vec<u8> = self
                .held
                .keys()
                .copied()
                .filter(|pad| !self.window_held.contains(pad))
                .collect();
            for pad in held {
                self.pad_released(pad, now);
            }
        }
    }

    pub fn board_message(&mut self, message: BoardMessage, now: Instant) {
        if self.in_game_room() {
            self.dismiss_show();
            match message {
                BoardMessage::Pad { index, pressed: true } => self.pad_pressed(index, now),
                BoardMessage::Pad { index, pressed: false } if !self.window_held.contains(&index) => {
                    self.pad_released(index, now)
                }
                BoardMessage::Button { index, pressed: true } => self.room_key(index, now),
                BoardMessage::Encoder { step } => self.knob_turned(step, now),
                BoardMessage::EncoderButton { pressed } => self.knob_pressed(pressed, now),
                _ => {}
            }
            return;
        }
        // A key pressed takes the board back from the Wrapped
        if matches!(
            message,
            BoardMessage::Pad { pressed: true, .. }
                | BoardMessage::Button { pressed: true, .. }
                | BoardMessage::Encoder { .. }
                | BoardMessage::EncoderButton { pressed: true }
        ) {
            self.dismiss_show();
        }
        match message {
            BoardMessage::Pad { index, pressed: true } => self.pad_pressed(index, now),
            // A pad held from the window is the window's to release
            BoardMessage::Pad { index, pressed: false } if !self.window_held.contains(&index) => {
                self.pad_released(index, now)
            }
            BoardMessage::Button { index, pressed: true } => self.button_pressed(index, now),
            BoardMessage::Encoder { step } => self.knob_turned(step, now),
            BoardMessage::EncoderButton { pressed } => self.knob_pressed(pressed, now),
            _ => {}
        }
    }

    pub fn voicemod_event(&mut self, event: VoicemodEvent, now: Instant) {
        match event {
            VoicemodEvent::Status(status) => {
                self.voicemod = status;
                // Its slices may point at pages that change
                self.close_wheel();
                // The waiting key-ups can no longer reach what played, and the soundboards may change meanwhile:
                // Voicemod sends them again once connected. What plays then is in the log, if followed.
                self.playback.reset();
                if status == VoicemodStatus::Connected {
                    self.resync(now);
                }
                self.releases.clear();
                self.running = None;
                self.roulette = None;
                self.switches = Switches::default();
                self.muted_play = None;
                if let Some(page) = self.page_id(self.page) {
                    self.resume = Some(page);
                }
                self.pages.clear();
                self.soundboards.clear();
                self.voices.clear();
                self.current_voice = None;
                self.voice_asked = None;
                self.soundboards_loaded = false;
                self.page = 0;
                self.menu = None;
                if self.voicemod_down() {
                    self.offline_pages();
                }
            }
            VoicemodEvent::Soundboards(soundboards) => {
                let first = !self.soundboards_loaded;
                self.soundboards = soundboards;
                self.soundboards_loaded = true;
                self.rebuild_pages(first);
            }
            VoicemodEvent::Voices { voices, current } => {
                self.voices = voices;
                if current.is_some() {
                    self.current_voice = current;
                }
                self.rebuild_pages(false);
            }
            VoicemodEvent::CurrentVoice(id) => {
                // A voice picked on the computer shows by name, as a sound started there; the board's already did.
                // One the knob went past, confirmed while it walks on, leaves the voice asked as it is.
                let walked_past =
                    self.voice_asked.as_ref().is_some_and(|asked| *asked != id) && self.knob_walking_voices(now);
                let asked_here = walked_past || self.voice_asked.take().is_some_and(|asked| asked == id);
                let changed = self.current_voice.as_ref().is_some_and(|current| *current != id);
                let name = self
                    .voices
                    .iter()
                    .find(|voice| voice.id == id)
                    .map(|voice| voice.name.clone());
                // Counted when Voicemod confirms it, whoever picked it: a pad, the knob or Voicemod itself; not one the
                // knob only went past
                if let Some(name) = name.as_ref().filter(|_| changed && !walked_past) {
                    self.count(Stat::Voice {
                        id: id.clone(),
                        name: name.clone(),
                    });
                }
                if let Some(name) = name.filter(|_| changed && !asked_here) {
                    self.last = Some((name, now));
                    if self.board_connected {
                        self.outputs.push(Output::Board("WAKE".to_string()));
                    }
                }
                self.current_voice = Some(id);
            }
            VoicemodEvent::License(_) => {}
            VoicemodEvent::ActiveSoundboard(id) => {
                // Voicemod also tells again of the soundboard already shown: that is no page change
                let shown = self.pages.get(self.page).is_some_and(|page| page.soundboard_id == id);
                let picked = self.pages.iter().position(|page| page.soundboard_id == id);
                if let Some(page) = picked.filter(|_| !shown) {
                    self.set_page(page, now);
                }
            }
            VoicemodEvent::MuteForMe(on) => {
                self.switches.mute_for_me = on;
                self.mixer.set_on(Channel::SoundboardForMe, !on);
                self.follow_muted_play();
            }
            VoicemodEvent::VoiceChanger(on) => self.switches.voice_changer = on,
            VoicemodEvent::HearMyself(on) => self.switches.hear_myself = on,
            VoicemodEvent::MuteMic(on) => self.switches.mic_muted = on,
            VoicemodEvent::Background(on) => self.switches.background = on,
            VoicemodEvent::SingleSoundStop(there) => {
                self.single_stop = there;
                self.volumes_forgotten();
                self.read_sound_volumes(now);
                // A new connection knows no sound's options: a macro's first play changes them from those read now
                if there {
                    self.overrides_reconnected();
                    if self.macros.iter().any(|item| item.timeline.is_some())
                        && self.volumes_read.is_none_or(|read| now >= read + OPTIONS_READ_AGAIN)
                    {
                        self.volumes_read = Some(now);
                        self.request(Request::ReadSoundVolumes);
                    }
                }
                self.follow_muted_play();
            }
            VoicemodEvent::MixerGain {
                channel,
                gain,
                enabled,
                ours,
            } => {
                self.mixer.voicemod_gain(channel, gain, enabled, ours);
                // Mute for me switched in Voicemod's own window, which the Control API may not tell
                if channel == Channel::SoundboardForMe
                    && !ours
                    && let Some(on) = enabled
                {
                    self.switches.mute_for_me = !on;
                }
                self.follow_muted_play();
            }
            VoicemodEvent::SoundVolumes(volumes) => self.mixer.sound_volumes(volumes),
            VoicemodEvent::SoundChanged => self.request(Request::ReadSoundboards),
            VoicemodEvent::OptionsApplied { sound, changed } => self.override_applied(&sound, changed, now),
            // Only for the window (src/pictures.rs) and the status
            VoicemodEvent::SoundLengths(lengths) => {
                self.file_lengths = lengths
                    .into_iter()
                    .map(|(id, seconds)| (id, Duration::from_secs_f32(seconds)))
                    .collect();
            }
            VoicemodEvent::Picture { .. } | VoicemodEvent::Version(_) | VoicemodEvent::Program(_) => {}
        }
    }

    /// Applies what is due by `now` and queues the changes for the LEDs and the display.
    pub fn update(&mut self, now: Instant) {
        self.update_knob(now);
        self.update_pad_hold(now);
        let (due, waiting): (Vec<_>, Vec<_>) = mem::take(&mut self.releases)
            .into_iter()
            .partition(|(at, _)| *at <= now);
        self.releases = waiting;
        for (_, HeldSound { sound, release, .. }) in due {
            // Not to a sound stopped meanwhile: Voicemod would take a key-up or a click as a press and start it again
            if self.playback.state(&sound.id).is_some() {
                self.command(release, &sound, now);
            }
        }
        self.flashes.retain(|_, until| *until > now);
        self.refused.retain(|_, until| *until > now);
        if self.playback.update(now) {
            self.resync(now);
        }
        self.expire_overrides(now);
        self.advance_macro(now);
        self.advance_roulette(now);
        self.advance_room(now);
        self.expire_show(now);
        self.restore_sounds(now);
        self.menu = self.menu.take().filter(|menu| menu.until > now);
        // A peek lasts while the knob is held, its blink only its time
        self.peek = self.peek.take().filter(|peek| peek.until > now || self.knob.is_down());
        self.last = self.last.take().filter(|(_, at)| now < *at + screen::LAST_SOUND_TIME);
        self.notice = self.notice.take().filter(|(_, until)| *until > now);
        if self.board_connected {
            self.refresh_leds(now);
        }

        self.update_wheel(now);
        let (screen, screen_changes) = self.screen(now);
        if let Some(frame) = self.display.frame(&screen, now) {
            self.outputs.push(Output::Display(frame));
        }
        self.overlay_until = self.overlay_until.filter(|until| *until > now);
        let overlay = self.overlay_content(now);
        if overlay != self.overlay {
            self.outputs.push(Output::Overlay(overlay.clone()));
            self.overlay = overlay;
        }

        self.update_screen_display(now);
        self.update_preview();
        if let Some(meter) = &mut self.style
            && meter.update(now)
        {
            let shown = meter.shown();
            self.outputs.push(Output::Style(shown));
        }

        let flashes = self.flashes.values().chain(self.refused.values()).copied();
        let releases = self.releases.iter().map(|(at, _)| *at);
        let menu_end = self.menu.as_ref().map(|menu| menu.until);
        // A peek held past its time only waits for the knob
        let peek_end = self.peek.as_ref().map(|peek| peek.until).filter(|until| *until > now);
        self.next_update = flashes
            .chain(releases)
            .chain(self.playback.next_change())
            .chain(menu_end)
            .chain(peek_end)
            .chain(screen_changes)
            .chain(self.display.next_frame())
            .chain(self.overlay_until)
            .chain(self.notice.as_ref().map(|(_, until)| *until))
            .chain(self.wheel_until())
            .chain(self.macro_wake())
            .chain(self.roulette_wake(now))
            .chain(self.show_wake())
            .chain(self.room_wake(now))
            .chain(self.override_wake())
            .chain(self.screen_display_wake())
            .chain(self.knob_wake())
            .chain(self.pad_hold_wake(now))
            .chain(self.style.as_ref().and_then(StyleMeter::next_change))
            .min();
    }

    /// When `update` has something to do without any input.
    pub fn next_update(&self) -> Option<Instant> {
        self.next_update
    }

    pub fn log_input(&mut self, input: LogInput, now: Instant) {
        match input {
            LogInput::Opened(history) => {
                // The past only teaches the sounds' lengths and what is playing now
                self.log = LogTracker::default();
                for line in &history {
                    if let Some(event) = self.log.feed(line) {
                        self.learn_length(&event);
                    }
                }
                self.playback.follow_log(true);
                self.resync(now);
            }
            LogInput::Lines(lines) => {
                let mut started_elsewhere = false;
                for line in &lines {
                    started_elsewhere |= self.log_line(line, now);
                }
                // A sound started from the computer brightens a dimmed display, as a key would
                if started_elsewhere && self.board_connected {
                    self.outputs.push(Output::Board("WAKE".to_string()));
                }
            }
            LogInput::Lost => self.playback.follow_log(false),
        }
    }

    /// The sounds' lengths known so far.
    pub fn sound_lengths(&self) -> &HashMap<String, Duration> {
        self.playback.lengths()
    }

    /// Changes whenever a sound's length is learned.
    pub fn lengths_learned(&self) -> u64 {
        self.playback.lengths_learned()
    }

    /// Why a sound that played was not heard by the user, while it is still so.
    pub fn played_while_muted(&self) -> Option<MutedBy> {
        self.muted_play
    }

    /// The sounds' lengths and saved volumes from Voicemod, for the Macro editor's time line: at most once a minute,
    /// as Voicemod asks its servers for them.
    pub fn read_sound_lengths(&mut self, now: Instant) {
        if self.single_stop && self.volumes_read.is_none_or(|read| now >= read + knob::READ_EVERY) {
            self.volumes_read = Some(now);
            self.request(Request::ReadSoundVolumes);
        }
    }

    /// A sound's mode in Voicemod, changed for good as in Voicemod's own window: through the bridge only.
    pub fn set_sound_mode(&mut self, id: &str, mode: PlaybackMode) {
        if self.single_stop && mode != PlaybackMode::Unknown {
            self.request(Request::SetSoundOptions {
                id: id.to_string(),
                mode: Some(mode),
                volume: None,
                stops_others: None,
            });
        }
    }

    /// Whether a sound stops every other one when it starts, changed for good in Voicemod: through the bridge only.
    pub fn set_sound_stops_others(&mut self, id: &str, stops_others: bool) {
        if self.single_stop {
            self.request(Request::SetSoundOptions {
                id: id.to_string(),
                mode: None,
                volume: None,
                stops_others: Some(stops_others),
            });
        }
    }

    /// Brings the sounds back to the user. The soundboard's volume for them at zero: up to 100 % and on, through the
    /// bridge, Mute for me included. Else Mute for me off, which brings the channel back at the user's own volume.
    pub fn hear_sounds_again(&mut self) {
        let channel = Channel::SoundboardForMe;
        let at_zero = self.mixer.gain_of(channel).is_some_and(|gain| gain <= 0.0);
        if self.single_stop && at_zero {
            self.knob_waiting.remove(&KnobSend::Channel(channel));
            self.request(Request::SetGain {
                channel,
                gain: 1.0,
                enabled: true,
            });
            // As Voicemod will tell: the app's own change does not come back
            self.mixer.voicemod_gain(channel, 1.0, Some(true), false);
            self.switches.mute_for_me = false;
        } else if self.switches.mute_for_me {
            self.request(Request::ToggleMuteForMe);
        }
        self.muted_play = None;
    }

    /// "Fine as it is" on the notice of the volume at zero: until the app starts again
    pub fn close_volume_notice(&mut self) {
        self.volume_notice_closed = true;
        self.follow_muted_play();
    }

    /// Why the user would not hear a sound played now
    fn silent_for_me(&self) -> Option<MutedBy> {
        if self.switches.mute_for_me {
            return Some(MutedBy::Switch);
        }
        let volume = self.mixer.gain_of(Channel::SoundboardForMe);
        volume.is_some_and(|gain| gain <= 0.0).then_some(MutedBy::Volume)
    }

    /// The notice of a sound not heard stays while the reason does, and follows it
    fn follow_muted_play(&mut self) {
        if self.muted_play.is_some() {
            self.muted_play = self.to_notice();
        }
    }

    /// Why the user would not hear a sound, unless the notice for it was closed
    fn to_notice(&self) -> Option<MutedBy> {
        let closed = |cause: &MutedBy| *cause == MutedBy::Volume && self.volume_notice_closed;
        self.silent_for_me().filter(|cause| !closed(cause))
    }

    /// Whether the playback shown comes from Voicemod's log, rather than from guesses.
    pub fn follows_log(&self) -> bool {
        self.playback.follows_log()
    }

    pub fn take_outputs(&mut self) -> Vec<Output> {
        mem::take(&mut self.outputs)
    }

    pub fn page(&self) -> Option<PageSummary> {
        let page = self.pages.get(self.page)?;
        Some(PageSummary {
            name: self.page_name(page).to_string(),
            part: page.part,
            parts: page.parts,
            number: self.page + 1,
            count: self.pages.len(),
        })
    }

    fn pad_pressed(&mut self, pad: u8, now: Instant) {
        if self.in_game_room() {
            self.room_pad(pad, now);
            return;
        }
        if self.held.contains_key(&pad) {
            return;
        }
        if self.knob.is_down() {
            // A peek: the name shows, nothing plays
            self.knob_peeked(now);
            self.held.insert(pad, None);
            self.peek = Some(Peek {
                pad,
                until: now + PEEK_TIME,
            });
            return;
        }
        if self.record_on(pad, now) {
            self.held.insert(pad, None);
            return;
        }
        self.count(Stat::Pad(pad));
        self.flashes.insert(pad, now + PRESS_FLASH);
        let waiting = self
            .sound_at(pad)
            .and_then(|sound| self.releases.iter().position(|(_, held)| held.sound.id == sound.id));
        if let Some(index) = waiting {
            let (_, held) = self.releases.remove(index);
            // Pressed again before its key-up went out: for Voicemod, the key was simply held all along
            if self.playback.state(&held.sound.id).is_some() {
                self.held.insert(pad, Some(held));
                return;
            }
        }

        if let Some(Pad::Task { task, name }) = self.pad_at(pad).cloned() {
            self.held.insert(pad, None);
            if self.voicemod == VoicemodStatus::Connected || !task.needs_voicemod() {
                // A random sound or the roulette then names what it plays
                self.last = Some((name, now));
                self.run_task(&task, Some(pad), now);
            }
            return;
        }

        if let Some(Pad::Action { action, name, page }) = self.pad_at(pad).cloned() {
            self.held.insert(pad, None);
            // The actions that need no Voicemod: they tell what they did by themselves
            if action == Action::SaveReplay {
                self.save_replay();
                return;
            }
            if action == Action::GameRoom {
                self.open_game_room(None, now);
                return;
            }
            if self.voicemod == VoicemodStatus::Connected || self.works_offline(pad) {
                self.act(action, page.as_deref(), now);
                let tells_itself = [
                    Action::StopSounds,
                    Action::RandomVoice,
                    Action::GoToPage,
                    Action::ResetVolumes,
                ];
                if !tells_itself.contains(&action) {
                    self.last = Some((name, now));
                }
            }
            return;
        }

        if let Some(Pad::Macro { id, .. }) = self.pad_at(pad).cloned() {
            self.held.insert(pad, None);
            if self.voicemod == VoicemodStatus::Connected || self.works_offline(pad) {
                let running_before = self.running.as_ref().is_some_and(|running| running.item.id == id);
                self.press_macro(&id, now);
                if !running_before && self.running.as_ref().is_some_and(|running| running.item.id == id) {
                    self.style_move(Move::Macro(id), now);
                }
            }
            return;
        }

        if let Some(voice) = self.voice_at(pad).cloned() {
            self.held.insert(pad, None);
            if self.voicemod == VoicemodStatus::Connected {
                if voice.enabled {
                    self.style_move(Move::Voice(voice.id.clone()), now);
                    self.load_voice(voice, now);
                } else {
                    self.refuse(pad, &voice.name, now);
                }
            }
            return;
        }

        let sound = self.sound_at(pad).cloned();
        let Some(sound) = sound.filter(|_| self.voicemod == VoicemodStatus::Connected) else {
            self.held.insert(pad, None);
            return;
        };
        if !sound.enabled {
            self.held.insert(pad, None);
            self.refuse(pad, &sound.name, now);
            return;
        }
        self.press_sound(Some(pad), Some(pad), sound, now);
    }

    /// A sound started by a pad, which holds it, or by a gesture, a step or the roulette, which let go at once.
    /// `pad`: whose own volume and press-again it takes; `held_by`: the pad whose key-up lets it go, else it goes by
    /// itself, after its length for a sound that loops while held
    fn press_sound(&mut self, pad: Option<u8>, held_by: Option<u8>, sound: Sound, now: Instant) {
        let outcome = self.outcome_at(pad, &sound);
        let active = self.playback.state(&sound.id).is_some();
        let commands = press_again::on_press(outcome.does, sound.playback_mode, active, self.single_stop);
        for &command in commands {
            self.command(command, &sound, now);
        }
        // Only a press that starts the sound, or a copy of it: not one that pauses, resumes or stops it
        let restarts = matches!(
            sound.playback_mode,
            PlaybackMode::PlayRestart | PlaybackMode::PlayOverlap
        );
        let starts = commands.last() == Some(&Command::KeyDown) && (!active || commands.len() > 1 || restarts);
        let own_volume = pad.and_then(|pad| self.pages.get(self.page)?.volume(pad));
        if let Some(percent) = own_volume.filter(|_| self.single_stop && starts) {
            let volume = f32::from(percent) / 100.0;
            self.request(Request::SetSoundVolume {
                id: sound.id.clone(),
                volume,
            });
            self.mixer.play_at(&sound.id, volume);
        }
        self.sound_started();
        if starts {
            self.style_move(Move::Sound(sound.id.clone()), now);
            self.count_sound(&sound);
        }
        self.last = Some((sound.name.clone(), now));
        let release = press_again::on_release(outcome.does, sound.playback_mode, self.single_stop);
        let held_sound = release.map(|release| HeldSound {
            sound,
            since: now,
            release,
        });
        match held_by {
            Some(pad) => {
                self.held.insert(pad, held_sound);
            }
            None => {
                if let Some(held) = held_sound {
                    let hold = match held.sound.playback_mode {
                        PlaybackMode::PlayLoopOnPress => {
                            self.playback.length(&held.sound.id).unwrap_or(MIN_HOLD).max(MIN_HOLD)
                        }
                        _ => MIN_HOLD,
                    };
                    self.releases.push((now + hold, held));
                }
            }
        }
    }

    /// What pressing a pad's sound again does: as picked for that pad, else as for its sound's mode.
    fn outcome_at(&self, pad: Option<u8>, sound: &Sound) -> Outcome {
        let picked = pad.and_then(|pad| self.pages.get(self.page)?.press_again(pad));
        press_again::outcome(
            picked.unwrap_or(self.press_again.get(sound.playback_mode)),
            sound.playback_mode,
            self.single_stop,
        )
    }

    fn command(&mut self, command: Command, sound: &Sound, now: Instant) {
        match command {
            Command::KeyDown => {
                self.request(Request::PlaySound {
                    id: sound.id.clone(),
                    key_down: true,
                });
                self.playback.press(sound, now);
            }
            Command::KeyUp => {
                self.request(Request::PlaySound {
                    id: sound.id.clone(),
                    key_down: false,
                });
                self.playback.release(sound, now);
            }
            Command::StopSound => {
                self.request(Request::StopSound(sound.id.clone()));
                self.playback.stop(&sound.id, now);
            }
            Command::StopAll => {
                // As the STOP key: a macro would play on
                self.finish_macro();
                self.stop_every_sound(now);
            }
        }
    }

    /// Outside the licence: Voicemod would not play it, and would not say so
    fn refuse(&mut self, pad: u8, name: &str, now: Instant) {
        self.refused.insert(pad, now + REFUSED_BLINK);
        self.last = Some((self.texts.pro_only.to_string(), now));
        self.outputs
            .push(Output::Log(format!("{name} is outside Voicemod's licence: not played")));
    }

    fn pad_released(&mut self, pad: u8, now: Instant) {
        // Only the pad that opened the room is still the soundboard's
        if self.in_game_room() && !self.held.contains_key(&pad) {
            return;
        }
        self.pad_hold_released(pad, now);
        self.release_keys(pad);
        // Voicemod takes every request as a press: only a release that does something sends one
        if let Some(Some(held)) = self.held.remove(&pad) {
            // Stopping every sound cannot leave one stuck: waiting would only stop those started meanwhile
            let at = match held.release {
                Command::StopAll => now,
                _ => now.max(held.since + MIN_HOLD),
            };
            self.releases.push((at, held));
        }
    }

    fn act(&mut self, action: Action, page: Option<&str>, now: Instant) {
        match action {
            Action::StopSounds => {
                self.finish_macro();
                self.stop_sounds(now);
            }
            Action::MuteMic => self.request(Request::ToggleMuteMic),
            Action::VoiceChanger => self.request(Request::ToggleVoiceChanger),
            Action::RandomVoice => self.random_voice(now),
            Action::HearMyself => self.request(Request::ToggleHearMyself),
            Action::MuteForMe => self.request(Request::ToggleMuteForMe),
            Action::Background => self.request(Request::ToggleBackground),
            Action::GoToPage => {
                let target = page.and_then(|id| self.pages.iter().position(|page| page.soundboard_id == id));
                if let Some(target) = target {
                    self.set_page(target, now);
                }
            }
            Action::Overlay => self.overlay_gesture(now),
            Action::ResetVolumes => self.reset_volumes(now),
            Action::SaveReplay => self.save_replay(),
            Action::GameRoom => self.open_game_room(None, now),
        }
    }

    fn stop_sounds(&mut self, now: Instant) {
        self.stop_every_sound(now);
        self.last = Some((self.texts.stop.to_string(), now));
    }

    fn stop_every_sound(&mut self, now: Instant) {
        self.roulette = None;
        self.playback.stop_all(now);
        self.request(Request::StopAllSounds);
    }

    fn load_voice(&mut self, voice: Voice, now: Instant) {
        self.ask_voice(voice.id);
        self.last = Some((voice.name, now));
    }

    /// A voice loaded now: one the knob still has waiting would follow and take its place
    fn ask_voice(&mut self, id: String) {
        self.knob_waiting.remove(&KnobSend::Voice);
        self.request(Request::LoadVoice(id.clone()));
        self.voice_asked = Some(id);
    }

    fn random_voice(&mut self, now: Instant) {
        if let Some(voice) = self.random_other_voice(now) {
            self.load_voice(voice, now);
        }
    }

    /// The voice loaded, or the one asked for last until Voicemod confirms it.
    fn voice_loaded(&self) -> Option<&String> {
        self.voice_asked.as_ref().or(self.current_voice.as_ref())
    }

    /// Any voice in the licence but the current one.
    fn random_other_voice(&self, now: Instant) -> Option<Voice> {
        let others: Vec<&Voice> = self
            .voices
            .iter()
            .filter(|voice| voice.enabled && self.voice_loaded() != Some(&voice.id))
            .collect();
        if others.is_empty() {
            return None;
        }
        let pick = RandomState::new().hash_one(now) as usize % others.len();
        Some(others[pick].clone())
    }

    fn button_pressed(&mut self, button: u8, now: Instant) {
        match button {
            PREV => self.turn_page(-1, now),
            NEXT => self.turn_page(1, now),
            STOP => {
                // A macro stops too, or it would play on
                self.finish_macro();
                self.stop_sounds(now);
            }
            MUTE_ME => self.request(Request::ToggleMuteForMe),
            VOICE => self.request(Request::ToggleVoiceChanger),
            HEAR_ME => self.request(Request::ToggleHearMyself),
            _ => {}
        }
    }

    fn turn_page(&mut self, step: isize, now: Instant) {
        let count = self.pages.len() as isize;
        if count > 0 {
            self.set_page((self.page as isize + step).rem_euclid(count) as usize, now);
        }
        if count > 1 {
            self.display.page_turned(step > 0);
        }
    }

    /// Goes to a page, and shows its sounds on the overlay.
    fn set_page(&mut self, page: usize, now: Instant) {
        self.change_page(page);
        self.show_overlay(now);
    }

    /// A pad's flash or red blink belongs to the page it was pressed on.
    fn change_page(&mut self, page: usize) {
        if page != self.page {
            self.roulette = None;
        }
        self.page = page;
        self.flashes.clear();
        self.refused.clear();
    }

    /// After the soundboards or the voices changed: the page shown stays, if it is still there. The first soundboards
    /// after Voicemod (re)connected bring back the page shown before, once, or the first page of sounds.
    fn rebuild_pages(&mut self, first_soundboards: bool) {
        // Its pads may have moved
        self.roulette = None;
        let current = if first_soundboards {
            self.resume.take()
        } else if self.soundboards_loaded || self.voicemod_down() {
            // Without Voicemod, one of the user's own pages
            self.page_id(self.page)
        } else {
            // The voices came first: the first page until the soundboards come
            None
        };
        let selected = self.menu.as_ref().and_then(|menu| self.page_id(menu.selected));
        self.sounds = self
            .soundboards
            .iter()
            .flat_map(|soundboard| &soundboard.sounds)
            .map(|sound| (sound.id.clone(), sound.clone()))
            .collect();
        self.keep_override_flags();
        self.pages = soundboard::pages(
            &self.soundboards,
            &self.voices,
            &self.custom,
            &self.macros,
            &self.shown_pages,
            self.texts,
        );
        self.page = current
            .and_then(|id| self.find_page(&id))
            .unwrap_or_else(|| self.first_page());
        let remapped = selected.and_then(|id| self.find_page(&id));
        let last = self.pages.len().saturating_sub(1);
        if let Some(menu) = &mut self.menu {
            menu.selected = remapped.unwrap_or(menu.selected.min(last));
        }
    }

    /// Where to start with no page to go back to: a pad of the Voices pages loads a voice, and one pressed first is
    /// expected to play a sound.
    fn first_page(&self) -> usize {
        let voices = |page: &Page| page.soundboard_id == soundboard::VOICES_ID;
        self.pages.iter().position(|page| !voices(page)).unwrap_or(0)
    }

    /// The page of a soundboard and part, after the soundboards changed.
    fn find_page(&self, (id, part): &(String, usize)) -> Option<usize> {
        let same_soundboard = |page: &Page| page.soundboard_id == *id;
        let exact = self
            .pages
            .iter()
            .position(|page| same_soundboard(page) && page.part == *part);
        // A soundboard that shrank keeps its last page
        exact.or_else(|| self.pages.iter().rposition(same_soundboard))
    }

    /// True when the line tells of a sound started from the computer.
    fn log_line(&mut self, line: &LogLine, now: Instant) -> bool {
        let Some(event) = self.log.feed(line) else {
            return false;
        };
        self.learn_length(&event);
        // A log no longer trusted only teaches lengths
        if self.voicemod != VoicemodStatus::Connected || !self.playback.follows_log() {
            return false;
        }
        let sound = event.sound_id().and_then(|id| self.sounds.get(id));
        let unpredicted = self
            .playback
            .apply(&event, voicemod_log::instant_of(line.at, now), sound);
        let started = matches!(
            event,
            LogEvent::Played {
                from_start: true,
                state: State::Playing,
                ..
            }
        );
        let started_elsewhere = unpredicted && started;
        if started_elsewhere {
            // Outside the soundboards, as the Community's sounds are, a sound has no name the app knows
            let known = sound.map(|sound| sound.name.clone());
            self.last = Some((known.clone().unwrap_or_else(|| self.texts.community.to_string()), now));
            // Else the name its file gives, as for the plays read from before; the library's later, if it has one
            let filed = match &event {
                LogEvent::Played { name, .. } => name.clone(),
                _ => String::new(),
            };
            self.sound_started();
            if let Some(id) = event.sound_id() {
                self.style_move(Move::Sound(id.to_string()), now);
                // Without a name, the library may know it later: not one in the language of today
                self.count(Stat::Sound {
                    id: id.to_string(),
                    name: known.unwrap_or(filed),
                });
            }
        }
        started_elsewhere
    }

    /// Turned on or off from the Overlay page: off, it goes at once
    pub fn set_style(&mut self, on: bool) {
        if on == self.style.is_some() {
            return;
        }
        self.style = on.then(StyleMeter::default);
        if !on {
            self.outputs.push(Output::Style(None));
        }
    }

    fn style_move(&mut self, played: Move, now: Instant) {
        if let Some(meter) = &mut self.style {
            meter.add(played, now);
            let shown = meter.shown();
            self.outputs.push(Output::Style(shown));
        }
    }

    fn count(&mut self, event: Stat) {
        self.outputs.push(Output::Stat(event));
    }

    fn count_sound(&mut self, sound: &Sound) {
        self.count(Stat::Sound {
            id: sound.id.clone(),
            name: sound.name.clone(),
        });
    }

    fn sound_started(&mut self) {
        self.muted_play = self.muted_play.or(self.to_notice());
    }

    /// A whole play measures a sound's length; until then, its file may tell it.
    fn learn_length(&mut self, event: &LogEvent) {
        match event {
            LogEvent::Ended {
                id,
                length: Some(length),
                ..
            } => self.playback.learn_length(id, *length),
            LogEvent::Played {
                id,
                length: Some(length),
                ..
            } if self.playback.length(id).is_none() => self.playback.learn_length(id, *length),
            _ => {}
        }
    }

    /// Takes what plays from the log, when followed.
    fn resync(&mut self, now: Instant) {
        let Some(as_of) = self.log.as_of().filter(|_| self.playback.follows_log()) else {
            return;
        };
        let logged: Vec<LoggedSound> = self
            .log
            .active()
            .map(|active| LoggedSound {
                sound: self.sounds.get(active.id),
                state: active.state,
                started: voicemod_log::instant_of(active.started, now),
                id: active.id,
            })
            .collect();
        self.playback.resync(&logged, voicemod_log::instant_of(as_of, now), now);
    }

    /// Voicemod sent its soundboards since it connected: with no page, there is none to show.
    pub fn soundboards_loaded(&self) -> bool {
        self.soundboards_loaded
    }

    /// Voicemod sent its voices or soundboards since it connected: there are pages.
    fn has_lists(&self) -> bool {
        self.soundboards_loaded || !self.voices.is_empty()
    }

    /// Voicemod is closed, or refuses the app: not just connecting
    pub(super) fn voicemod_down(&self) -> bool {
        matches!(
            self.voicemod,
            VoicemodStatus::Unreachable | VoicemodStatus::KeyRejected | VoicemodStatus::MissingKey
        )
    }

    /// With Voicemod's lists, or without Voicemod at all: then the user's own pages, for their pads that need none
    pub(super) fn pages_wanted(&self) -> bool {
        self.has_lists() || self.voicemod_down()
    }

    /// The user's own pages alone, on the page shown before Voicemod went away if it is one of them
    fn offline_pages(&mut self) {
        self.rebuild_pages(false);
        if let Some(page) = self.resume.as_ref().and_then(|id| self.find_page(id)) {
            self.page = page;
        }
    }

    /// A pad that works with Voicemod closed
    pub(super) fn works_offline(&self, pad: u8) -> bool {
        match self.pad_at(pad) {
            Some(Pad::Task { task, .. }) => !task.needs_voicemod(),
            Some(Pad::Macro { id, .. }) => self.macro_works_offline(id),
            Some(Pad::Action { action, page, .. }) => match action {
                Action::SaveReplay | Action::GameRoom => true,
                Action::GoToPage => page
                    .as_deref()
                    .is_some_and(|id| self.pages.iter().any(|page| page.soundboard_id == id)),
                _ => false,
            },
            _ => false,
        }
    }

    fn page_id(&self, index: usize) -> Option<(String, usize)> {
        let page = self.pages.get(index)?;
        Some((page.soundboard_id.clone(), page.part))
    }

    fn request(&mut self, request: Request) {
        if self.voicemod == VoicemodStatus::Connected {
            self.outputs.push(Output::Voicemod(request));
        }
    }

    fn pad_at(&self, pad: u8) -> Option<&Pad> {
        self.pages.get(self.page)?.pads.get(usize::from(pad))?.as_ref()
    }

    fn sound_at(&self, pad: u8) -> Option<&Sound> {
        match self.pad_at(pad)? {
            Pad::Sound(sound) => Some(sound),
            _ => None,
        }
    }

    fn voice_at(&self, pad: u8) -> Option<&Voice> {
        match self.pad_at(pad)? {
            Pad::Voice(voice) => Some(voice),
            _ => None,
        }
    }

    fn refresh_leds(&mut self, now: Instant) {
        for index in 0..LED_COUNT {
            let led = self.led(index, now);
            if self.leds[index] != Some(led) {
                self.leds[index] = Some(led);
                self.outputs.push(Output::Board(led.message(index)));
            }
        }
    }

    fn led(&self, index: usize, now: Instant) -> Led {
        if let Some(led) = self.room_led(index, now) {
            return led;
        }
        if let Some(led) = self.shown_led(index) {
            return led;
        }
        // Without Voicemod, what needs it blinks red; the pads that work meanwhile and the page keys light as ever
        let offline_lit = if index < PADS {
            self.works_offline(index as u8)
        } else {
            matches!((index - PADS) as u8, PREV | NEXT) && self.pages.len() > 1
        };
        if self.voicemod_down() && !offline_lit {
            Led {
                color: RED,
                effect: Effect::Blink,
            }
        } else if index < PADS {
            self.pad_led(index as u8, now)
        } else {
            self.button_led((index - PADS) as u8)
        }
    }

    fn pad_led(&self, pad: u8, now: Instant) -> Led {
        if let Some(row) = self.row.as_ref().map(|row| row.row) {
            if usize::from(pad) / COLUMNS == row {
                return Led::solid(HIGHLIGHT);
            }
            let led = self.content_led(pad, now);
            let dimmed = led.color.map(|level| (f32::from(level) * 0.2).round() as u8);
            return Led { color: dimmed, ..led };
        }
        if self
            .peek
            .as_ref()
            .is_some_and(|peek| peek.pad == pad && peek.until > now)
        {
            return Led {
                color: HIGHLIGHT,
                effect: Effect::Blink,
            };
        }
        if let Some(led) = self.pad_hold_led(pad, now) {
            return led;
        }
        if let Some(led) = self.roulette_led(pad, now) {
            return led;
        }
        if self.refused.contains_key(&pad) {
            return Led {
                color: RED,
                effect: Effect::Blink,
            };
        }
        if self.flashes.contains_key(&pad) {
            return Led::solid(YELLOW);
        }
        self.content_led(pad, now)
    }

    /// A sound blue, green while it plays; a voice purple, green while loaded; an action in its own colour, dim while
    /// what it switches is off. The user's colour, on their own pages, replaces the one at rest.
    fn content_led(&self, pad: u8, now: Instant) -> Led {
        let colour = self.pages.get(self.page).and_then(|page| page.colour(pad));
        let animation = self
            .pages
            .get(self.page)
            .map(|page| page.animation(pad))
            .unwrap_or_default();
        let at_rest = |usual| Led {
            color: colour.unwrap_or(usual),
            effect: animation,
        };
        match self.pad_at(pad) {
            None => Led::OFF,
            Some(content) if !content.enabled() => Led::solid(DIM_RED),
            Some(Pad::Voice(voice)) if self.current_voice.as_ref() == Some(&voice.id) => Led::solid(GREEN),
            Some(Pad::Voice(_)) => at_rest(PURPLE),
            Some(Pad::Sound(sound)) => match self.playback.state(&sound.id) {
                None => at_rest(BLUE),
                Some(State::Playing) => Led::solid(GREEN),
                Some(State::Paused) => Led {
                    color: GREEN,
                    effect: Effect::Breathe,
                },
            },
            Some(Pad::Macro { id, .. }) => {
                let item = self.macros.iter().find(|item| item.id == *id);
                let color = colour.or(item.and_then(|item| item.colour)).unwrap_or(AMBER);
                let running = self.running.as_ref().is_some_and(|running| running.item.id == *id);
                // Its pad's own animation, else the macro's; breathing while it runs
                let rest = if animation.is_solid() {
                    item.map(|item| item.animation).unwrap_or_default()
                } else {
                    animation
                };
                // Running, it breathes, or blinks when it breathes at rest
                let effect = match (running, rest) {
                    (true, Effect::Breathe) => Effect::Blink,
                    (true, _) => Effect::Breathe,
                    (false, _) => rest,
                };
                Led { color, effect }
            }
            Some(Pad::Task { task, .. }) => at_rest(task_colour(task)),
            Some(Pad::Action { action, page, .. }) => {
                let on = match action {
                    Action::StopSounds => !self.playback.is_empty(),
                    Action::MuteMic => self.switches.mic_muted,
                    Action::VoiceChanger => self.switches.voice_changer,
                    Action::HearMyself => self.switches.hear_myself,
                    Action::MuteForMe => self.switches.mute_for_me,
                    Action::Background => self.switches.background,
                    Action::RandomVoice => true,
                    // Dim when its page is gone
                    Action::GoToPage => page
                        .as_ref()
                        .is_some_and(|id| self.pages.iter().any(|page| page.soundboard_id == *id)),
                    Action::Overlay => self.overlay_shown(now),
                    Action::ResetVolumes => self.single_stop,
                    Action::SaveReplay => self.replay_on,
                    Action::GameRoom => true,
                };
                let color = colour.unwrap_or(action_colour(*action));
                if on {
                    Led {
                        color,
                        effect: animation,
                    }
                } else {
                    Led::solid(color.map(|level| level / 4))
                }
            }
        }
    }

    fn button_led(&self, button: u8) -> Led {
        let lit = |on: bool, color| if on { Led::solid(color) } else { Led::OFF };
        match button {
            PREV | NEXT => lit(self.pages.len() > 1, WHITE),
            STOP => lit(!self.playback.is_empty(), RED),
            MUTE_ME => lit(self.switches.mute_for_me, AMBER),
            VOICE => lit(self.switches.voice_changer, GREEN),
            HEAR_ME => lit(self.switches.hear_myself, GREEN),
            _ => Led::OFF,
        }
    }
}

fn task_colour(task: &Task) -> [u8; 3] {
    match task {
        Task::Shortcut { .. } => TEAL,
        Task::Open { .. } => WHITE,
        Task::Type { .. } => LIME,
        Task::RandomSound { .. } => GOLD,
        Task::Roulette { .. } => PINK,
    }
}

/// As the function key that does the same, where there is one
fn action_colour(action: Action) -> [u8; 3] {
    match action {
        Action::StopSounds | Action::MuteMic | Action::SaveReplay => RED,
        Action::VoiceChanger | Action::HearMyself => GREEN,
        Action::RandomVoice => PURPLE,
        Action::MuteForMe => AMBER,
        Action::Background => CYAN,
        Action::GoToPage | Action::ResetVolumes => WHITE,
        Action::Overlay => PINK,
        Action::GameRoom => MAGENTA,
    }
}

#[cfg(test)]
mod tests;
