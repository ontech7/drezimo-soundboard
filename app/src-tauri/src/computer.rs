//! The tasks done on the computer itself: keys pressed in the program in front, a program or a link opened, a text
//! typed where the cursor is. Keys and text go out on the main thread: off it, macOS drops the keys it has to look up
//! in the keyboard's layout. Neither goes out while Drezimo's own window has the keyboard: they would land in it.

use crate::tasks::MODIFIERS;
use enigo::{Direction, Enigo, InputResult, Key, Keyboard, Settings};
use std::cell::RefCell;
use tauri::AppHandle;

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
}

pub fn run(app: &AppHandle, command: Command) {
    if let Command::Open(target) = command {
        std::thread::spawn(move || open(&target));
        return;
    }
    // A release always goes out: the keys it lets go were pressed while another program was in front
    if !matches!(command, Command::Release(_)) && crate::window::is_focused(app) {
        crate::errors::log("keys from Drezimo not sent: Drezimo's own window was in front");
        return;
    }
    let _ = app.run_on_main_thread(move || {
        if let Err(error) = with_keyboard(|keyboard| send(keyboard, &command)) {
            crate::errors::log(format!("keys from Drezimo not sent: {error}"));
        }
    });
}

fn with_keyboard(work: impl FnOnce(&mut Enigo) -> InputResult<()>) -> Result<(), String> {
    KEYBOARD.with_borrow_mut(|keyboard| {
        if keyboard.is_none() {
            *keyboard = Some(Enigo::new(&Settings::default()).map_err(|error| error.to_string())?);
        }
        let keyboard = keyboard.as_mut().expect("made above");
        work(keyboard).map_err(|error| error.to_string())
    })
}

fn send(keyboard: &mut Enigo, command: &Command) -> InputResult<()> {
    match command {
        Command::Tap(keys) => {
            press(keyboard, keys)?;
            release(keyboard, keys)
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
    for key in ordered(keys) {
        keyboard.key(key, Direction::Press)?;
    }
    Ok(())
}

/// In the opposite order, every key even when one fails
fn release(keyboard: &mut Enigo, keys: &[String]) -> InputResult<()> {
    let mut outcome = Ok(());
    for key in ordered(keys).into_iter().rev() {
        let released = keyboard.key(key, Direction::Release);
        outcome = outcome.and(released);
    }
    outcome
}

fn ordered(keys: &[String]) -> Vec<Key> {
    let (modifiers, others): (Vec<&String>, Vec<&String>) =
        keys.iter().partition(|key| MODIFIERS.contains(&key.as_str()));
    modifiers
        .into_iter()
        .chain(others)
        .filter_map(|key| key_of(key))
        .collect()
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

/// As a double click in the system's file browser would, or the link in the default browser. Neither the program nor
/// the link goes into the error list, which the support report copies.
#[cfg(target_os = "macos")]
fn open(target: &str) {
    let opened = std::process::Command::new("/usr/bin/open").arg(target).status();
    if !opened.is_ok_and(|status| status.success()) {
        crate::errors::log("a program or link of a Drezimo pad could not be opened");
    }
}

#[cfg(windows)]
fn open(target: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (verb, file) = (wide("open"), wide(target));
    // SAFETY: both strings end with a nul and outlive the call
    let result = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    // Above 32 means it worked
    if result as usize <= 32 {
        crate::errors::log(format!(
            "a program or link of a Drezimo pad could not be opened (error {})",
            result as usize
        ));
    }
}

#[cfg(not(any(target_os = "macos", windows)))]
fn open(_target: &str) {}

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
        assert_eq!(key_of("M"), Some(Key::Unicode('m')));
    }

    #[test]
    fn presses_the_modifiers_first() {
        let keys = ["M", "shift", "ctrl"].map(String::from);
        assert_eq!(ordered(&keys), vec![Key::Shift, Key::Control, Key::Unicode('m')]);
    }
}
