//! The tasks done on the computer itself: keys pressed in the program in front, a program or a link opened, a text
//! typed where the cursor is. Keys and text go out on the main thread: off it, macOS drops the keys it has to look up
//! in the keyboard's layout. Neither goes out while Drezimo's own window has the keyboard: they would land in it.

use crate::tasks::{MEDIA_KEYS, MODIFIERS};
use enigo::{Direction, Enigo, InputResult, Key, Keyboard, NewConError, Settings};
use std::cell::{Cell, RefCell};
use std::sync::OnceLock;
use std::sync::mpsc::{self, Receiver, Sender};
use std::time::Duration;
use tauri::{AppHandle, Emitter};

/// Between a tapped shortcut's key-down and key-up: a program that looks at the keys now and then still sees them
const TAP_GAP: Duration = Duration::from_millis(30);

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Command {
    /// Pressed together and let go, modifiers first and last
    Tap(Vec<String>),
    /// Held down until released
    Press(Vec<String>),
    Release(Vec<String>),
    Type {
        text: String,
        enter: bool,
    },
    Open(String),
}

thread_local! {
    /// Made on the main thread at the first use: on macOS that is when the system asks for the permission
    static KEYBOARD: RefCell<Option<Enigo>> = const { RefCell::new(None) };
    /// macOS asks for the permission once a run, not at each press while it is missing
    static ASKED: Cell<bool> = const { Cell::new(false) };
}

/// A key by its name, or a letter, digit or punctuation key by its place on the keyboard: recorded by its place, it is
/// the key the user pressed whatever the keyboard's layout
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Stroke {
    Key(Key),
    Raw(u16),
}

pub fn run(app: &AppHandle, command: Command) {
    if let Command::Open(target) = command {
        std::thread::spawn(move || open(&target));
        return;
    }
    let _ = keyboard_queue(app).send(command);
}

/// The keys and texts, one after the other: a macro's steps come all at once, and Ctrl+A then Delete must not reach
/// the program as Ctrl+Delete
fn keyboard_queue(app: &AppHandle) -> &'static Sender<Command> {
    static QUEUE: OnceLock<Sender<Command>> = OnceLock::new();
    QUEUE.get_or_init(|| {
        let (sender, commands) = mpsc::channel();
        let app = app.clone();
        std::thread::spawn(move || send_in_order(commands, |command| send_on_main_thread(&app, command)));
        sender
    })
}

/// Each command once the one before is done: a tap's keys are let go before the next command goes
fn send_in_order(commands: Receiver<Command>, mut send_now: impl FnMut(Command) -> bool) {
    for command in commands {
        let Command::Tap(keys) = command else {
            send_now(command);
            continue;
        };
        // Let go after a moment, even when a key would not go down, so no modifier stays held
        if send_now(Command::Press(keys.clone())) {
            std::thread::sleep(TAP_GAP);
            send_now(Command::Release(keys));
        }
    }
}

/// Waits for the main thread to send it: false when Drezimo's own window was in front and it did not
fn send_on_main_thread(app: &AppHandle, command: Command) -> bool {
    let (done, sent) = mpsc::channel();
    let handle = app.clone();
    // On the main thread, where the window's focus is read without waiting for it
    let _ = app.run_on_main_thread(move || {
        if needs_focus_elsewhere(&command) && crate::window::is_focused(&handle) {
            crate::errors::log("keys from Drezimo not sent: Drezimo's own window was in front");
            let _ = done.send(false);
            return;
        }
        report(&handle, with_keyboard(|keyboard| send(keyboard, &command)));
        let _ = done.send(true);
    });
    // Nothing comes back once the app is closing
    sent.recv().unwrap_or(false)
}

/// A release always goes out: the keys it lets go were pressed while another program was in front. The media keys
/// work alone, whatever window is in front.
fn needs_focus_elsewhere(command: &Command) -> bool {
    match command {
        Command::Release(_) => false,
        Command::Tap(keys) | Command::Press(keys) => {
            keys.is_empty() || !keys.iter().all(|key| MEDIA_KEYS.contains(&key.as_str()))
        }
        _ => true,
    }
}

enum Failure {
    /// macOS lets no program press keys without the Accessibility permission
    NoPermission,
    Other(String),
}

fn report(app: &AppHandle, outcome: Result<(), Failure>) {
    match outcome {
        Ok(()) => {}
        Err(Failure::NoPermission) => {
            crate::errors::log("keys from Drezimo not sent: no Accessibility permission");
            // The window tells how to give it again: after an update the switch in System Settings can look on
            let _ = app.emit("keys-need-permission", ());
        }
        Err(Failure::Other(error)) => crate::errors::log(format!("keys from Drezimo not sent: {error}")),
    }
}

fn with_keyboard(work: impl FnOnce(&mut Enigo) -> InputResult<()>) -> Result<(), Failure> {
    KEYBOARD.with_borrow_mut(|keyboard| {
        if keyboard.is_none() {
            let settings = Settings {
                open_prompt_to_get_permissions: !ASKED.replace(true),
                ..Settings::default()
            };
            let made = Enigo::new(&settings).map_err(|error| match error {
                NewConError::NoPermission => Failure::NoPermission,
                error => Failure::Other(error.to_string()),
            })?;
            *keyboard = Some(made);
        }
        let keyboard = keyboard.as_mut().expect("made above");
        work(keyboard).map_err(|error| Failure::Other(error.to_string()))
    })
}

fn send(keyboard: &mut Enigo, command: &Command) -> InputResult<()> {
    match command {
        Command::Tap(keys) => {
            let pressed = press(keyboard, keys);
            release(keyboard, keys).and(pressed)
        }
        Command::Press(keys) => press(keyboard, keys),
        Command::Release(keys) => release(keyboard, keys),
        Command::Type { text, enter } => {
            keyboard.text(text)?;
            if *enter {
                keyboard.key(Key::Return, Direction::Click)?;
            }
            Ok(())
        }
        Command::Open(_) => Ok(()),
    }
}

/// Modifiers first, then the other keys in their order
fn press(keyboard: &mut Enigo, keys: &[String]) -> InputResult<()> {
    for stroke in ordered(keys) {
        strike(keyboard, stroke, Direction::Press)?;
    }
    Ok(())
}

fn strike(keyboard: &mut Enigo, stroke: Stroke, direction: Direction) -> InputResult<()> {
    match stroke {
        Stroke::Key(key) => keyboard.key(key, direction),
        Stroke::Raw(code) => keyboard.raw(code, direction),
    }
}

/// In the opposite order, every key even when one fails
fn release(keyboard: &mut Enigo, keys: &[String]) -> InputResult<()> {
    let mut outcome = Ok(());
    for stroke in ordered(keys).into_iter().rev() {
        let released = strike(keyboard, stroke, Direction::Release);
        outcome = outcome.and(released);
    }
    outcome
}

fn ordered(keys: &[String]) -> Vec<Stroke> {
    let (modifiers, others): (Vec<&String>, Vec<&String>) =
        keys.iter().partition(|key| MODIFIERS.contains(&key.as_str()));
    modifiers
        .into_iter()
        .chain(others)
        .filter_map(|key| place_of(key).map(Stroke::Raw).or_else(|| key_of(key).map(Stroke::Key)))
        .collect()
}

/// The letters, digits and punctuation, named as on a US keyboard, and the key beside the left Shift of European
/// keyboards, by their place: Windows' scan code, a Mac's key code
const PLACES: [(&str, u16, u16); 48] = [
    ("A", 0x1E, 0),
    ("B", 0x30, 11),
    ("C", 0x2E, 8),
    ("D", 0x20, 2),
    ("E", 0x12, 14),
    ("F", 0x21, 3),
    ("G", 0x22, 5),
    ("H", 0x23, 4),
    ("I", 0x17, 34),
    ("J", 0x24, 38),
    ("K", 0x25, 40),
    ("L", 0x26, 37),
    ("M", 0x32, 46),
    ("N", 0x31, 45),
    ("O", 0x18, 31),
    ("P", 0x19, 35),
    ("Q", 0x10, 12),
    ("R", 0x13, 15),
    ("S", 0x1F, 1),
    ("T", 0x14, 17),
    ("U", 0x16, 32),
    ("V", 0x2F, 9),
    ("W", 0x11, 13),
    ("X", 0x2D, 7),
    ("Y", 0x15, 16),
    ("Z", 0x2C, 6),
    ("1", 0x02, 18),
    ("2", 0x03, 19),
    ("3", 0x04, 20),
    ("4", 0x05, 21),
    ("5", 0x06, 23),
    ("6", 0x07, 22),
    ("7", 0x08, 26),
    ("8", 0x09, 28),
    ("9", 0x0A, 25),
    ("0", 0x0B, 29),
    ("`", 0x29, 50),
    ("-", 0x0C, 27),
    ("=", 0x0D, 24),
    ("[", 0x1A, 33),
    ("]", 0x1B, 30),
    ("\\", 0x2B, 42),
    (";", 0x27, 41),
    ("'", 0x28, 39),
    (",", 0x33, 43),
    (".", 0x34, 47),
    ("/", 0x35, 44),
    ("intlBackslash", 0x56, 10),
];

fn place_of(name: &str) -> Option<u16> {
    let &(_, scan, mac) = PLACES.iter().find(|(key, _, _)| *key == name)?;
    Some(if cfg!(target_os = "macos") { mac } else { scan })
}

const FUNCTION_KEYS: [Key; 20] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
    Key::F17,
    Key::F18,
    Key::F19,
    Key::F20,
];

/// As `tasks::known_key` names them
fn key_of(name: &str) -> Option<Key> {
    Some(match name {
        "ctrl" => Key::Control,
        "alt" => Key::Alt,
        "shift" => Key::Shift,
        "meta" => Key::Meta,
        "space" => Key::Space,
        "enter" => Key::Return,
        "tab" => Key::Tab,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::UpArrow,
        "down" => Key::DownArrow,
        "left" => Key::LeftArrow,
        "right" => Key::RightArrow,
        "home" => Key::Home,
        "end" => Key::End,
        "pageUp" => Key::PageUp,
        "pageDown" => Key::PageDown,
        "num0" => Key::Numpad0,
        "num1" => Key::Numpad1,
        "num2" => Key::Numpad2,
        "num3" => Key::Numpad3,
        "num4" => Key::Numpad4,
        "num5" => Key::Numpad5,
        "num6" => Key::Numpad6,
        "num7" => Key::Numpad7,
        "num8" => Key::Numpad8,
        "num9" => Key::Numpad9,
        "numAdd" => Key::Add,
        "numSubtract" => Key::Subtract,
        "numMultiply" => Key::Multiply,
        "numDivide" => Key::Divide,
        "numDecimal" => Key::Decimal,
        "playPause" => Key::MediaPlayPause,
        "nextTrack" => Key::MediaNextTrack,
        "previousTrack" => Key::MediaPrevTrack,
        "volumeUp" => Key::VolumeUp,
        "volumeDown" => Key::VolumeDown,
        "volumeMute" => Key::VolumeMute,
        _ => {
            if let Some(number) = name.strip_prefix('F').and_then(|number| number.parse::<usize>().ok()) {
                return FUNCTION_KEYS.get(number.checked_sub(1)?).copied();
            }
            let mut chars = name.chars();
            let (Some(key), None) = (chars.next(), chars.next()) else {
                return None;
            };
            Key::Unicode(key.to_ascii_lowercase())
        }
    })
}

/// System Settings at Privacy & Security › Accessibility, where Drezimo is let press keys
#[tauri::command]
pub fn open_accessibility_settings() {
    #[cfg(target_os = "macos")]
    std::thread::spawn(|| open("x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility"));
}

/// As a double click in the system's file browser would, or the link in the default browser. Neither the program nor
/// the link goes into the error list, which the support report copies.
fn open(target: &str) {
    if let Err(error) = try_open(target) {
        crate::errors::log(format!(
            "a program or link of a Drezimo pad could not be opened ({error})"
        ));
    }
}

/// As `open`, on a thread of its own: why it did not open, if it did not
#[cfg(target_os = "macos")]
pub fn try_open(target: &str) -> Result<(), String> {
    let status = std::process::Command::new("/usr/bin/open")
        .arg(target)
        .status()
        .map_err(|error| crate::errors::in_english(&error))?;
    if status.success() {
        Ok(())
    } else {
        Err(status.to_string())
    }
}

#[cfg(windows)]
pub fn try_open(target: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Com::{
        COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
    };
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(target));
    // A program starts in its own folder, as from a double click; a link has none
    let path = std::path::Path::new(target);
    let folder = path
        .is_absolute()
        .then(|| path.parent())
        .flatten()
        .map(|folder| wide(&folder.to_string_lossy()));
    let folder_pointer = folder.as_ref().map_or(std::ptr::null(), |folder| folder.as_ptr());
    // The shell wants COM on the thread for some links and shortcuts
    // SAFETY: a thread of its own, set up once and undone below
    let com = unsafe {
        CoInitializeEx(
            std::ptr::null(),
            (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) as u32,
        )
    };
    // SAFETY: the strings end with a nul and outlive the call
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            folder_pointer,
            SW_SHOWNORMAL,
        )
    };
    if com >= 0 {
        // SAFETY: matches the CoInitializeEx that worked above, on the same thread
        unsafe { CoUninitialize() };
    }
    // Above 32 means it worked
    if result as usize <= 32 {
        return Err(format!("error {}", result as usize));
    }
    Ok(())
}

#[cfg(not(any(target_os = "macos", windows)))]
pub fn try_open(_target: &str) -> Result<(), String> {
    Err("not available on this system".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_every_key_the_window_records() {
        for name in [
            "A",
            "7",
            "F1",
            "F20",
            "space",
            "pageUp",
            "ctrl",
            "meta",
            "volumeMute",
            "/",
        ] {
            assert!(key_of(name).is_some(), "{name}");
        }
        assert_eq!(key_of("F21"), None);
        assert_eq!(key_of("num7"), Some(Key::Numpad7));
        assert_eq!(key_of("numDecimal"), Some(Key::Decimal));
    }

    #[test]
    fn presses_the_modifiers_first() {
        let keys = ["M", "shift", "ctrl"].map(String::from);
        let m = if cfg!(target_os = "macos") { 46 } else { 0x32 };
        let strokes = [Stroke::Key(Key::Shift), Stroke::Key(Key::Control), Stroke::Raw(m)];
        assert_eq!(ordered(&keys), strokes);
    }

    #[test]
    fn sends_letters_and_digits_by_their_place_whatever_the_layout() {
        // On a French keyboard the key a US one calls Q types an A: the key recorded is the key pressed
        let keys = ["ctrl", "Q", "1", "intlBackslash"].map(String::from);
        let places = if cfg!(target_os = "macos") {
            [12, 18, 10]
        } else {
            [0x10, 0x02, 0x56]
        };
        let mut strokes = vec![Stroke::Key(Key::Control)];
        strokes.extend(places.map(Stroke::Raw));
        assert_eq!(ordered(&keys), strokes);
    }

    #[test]
    fn every_place_is_its_own_key() {
        let mut windows: Vec<u16> = PLACES.iter().map(|(_, scan, _)| *scan).collect();
        let mut mac: Vec<u16> = PLACES.iter().map(|(_, _, code)| *code).collect();
        windows.sort_unstable();
        windows.dedup();
        mac.sort_unstable();
        mac.dedup();
        assert_eq!(windows.len(), PLACES.len());
        assert_eq!(mac.len(), PLACES.len());
    }

    #[test]
    fn the_media_keys_go_out_whatever_window_is_in_front() {
        let keys = |names: &[&str]| names.iter().map(|name| name.to_string()).collect::<Vec<_>>();
        assert!(!needs_focus_elsewhere(&Command::Tap(keys(&["playPause"]))));
        assert!(!needs_focus_elsewhere(&Command::Release(keys(&["ctrl", "M"]))));
        assert!(needs_focus_elsewhere(&Command::Tap(keys(&["ctrl", "M"]))));
        assert!(needs_focus_elsewhere(&Command::Press(keys(&[]))));
        let text = Command::Type {
            text: "ciao".into(),
            enter: false,
        };
        assert!(needs_focus_elsewhere(&text));
    }

    #[test]
    fn a_command_goes_once_the_tap_before_has_let_go() {
        let (queue, commands) = mpsc::channel();
        queue.send(Command::Tap(keys(&["ctrl", "A"]))).unwrap();
        queue.send(Command::Tap(keys(&["delete"]))).unwrap();
        let text = Command::Type {
            text: "ciao".into(),
            enter: false,
        };
        queue.send(text.clone()).unwrap();
        drop(queue);
        let mut sent = Vec::new();
        send_in_order(commands, |command| {
            sent.push((command, std::time::Instant::now()));
            true
        });
        let order: Vec<&Command> = sent.iter().map(|(command, _)| command).collect();
        let expected = [
            Command::Press(keys(&["ctrl", "A"])),
            Command::Release(keys(&["ctrl", "A"])),
            Command::Press(keys(&["delete"])),
            Command::Release(keys(&["delete"])),
            text,
        ];
        assert_eq!(order, expected.iter().collect::<Vec<_>>());
        assert!(sent[1].1 - sent[0].1 >= TAP_GAP, "held a moment");
    }

    #[test]
    fn a_tap_held_back_lets_nothing_go() {
        let (queue, commands) = mpsc::channel();
        queue.send(Command::Tap(keys(&["ctrl", "M"]))).unwrap();
        drop(queue);
        let mut sent = Vec::new();
        send_in_order(commands, |command| {
            sent.push(command);
            false
        });
        assert_eq!(sent, [Command::Press(keys(&["ctrl", "M"]))]);
    }

    fn keys(names: &[&str]) -> Vec<String> {
        names.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn sends_punctuation_by_its_place() {
        let keys = ["ctrl", "-"].map(String::from);
        let minus = if cfg!(target_os = "macos") { 27 } else { 0x0C };
        assert_eq!(ordered(&keys), [Stroke::Key(Key::Control), Stroke::Raw(minus)]);
        for (key, _, _) in PLACES {
            assert!(crate::tasks::known_key(key), "{key}");
        }
    }
}
