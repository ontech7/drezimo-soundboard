//! The keys that save an instant replay from any program, registered with the system while the replay and its
//! shortcut are on. The window picks them by the keys' codes, so they do not depend on the keyboard's layout.
//!
//! Registering waits for the main thread, where the shortcuts' handler runs too: the lock is never held meanwhile.

use crate::own_sounds::replay::ReplaySettings;
use serde::Serialize;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};
use tauri_plugin_global_shortcut::{Code, GlobalShortcutExt, Modifiers, Shortcut, ShortcutState};

const MAX_KEYS: usize = 3;

/// The shortcut registered, or why the one wanted could not be
#[derive(Default)]
pub struct Registered(Mutex<Current>);

#[derive(Default)]
struct Current {
    shortcut: Option<Shortcut>,
    refused: bool,
    /// The window is taking new keys: none is registered meanwhile
    held: bool,
}

#[derive(Clone, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ShortcutView {
    pub registered: bool,
    /// The wanted one belongs to another program
    pub taken: bool,
}

/// "Ctrl+Shift+KeyR": up to three keys, modifiers first, then one key by its code. A key that types, alone, would
/// stop the user typing it, so it needs a modifier.
pub fn parse(keys: &str) -> Option<Shortcut> {
    let parts: Vec<&str> = keys.split('+').map(str::trim).collect();
    if parts.len() > MAX_KEYS {
        return None;
    }
    let (key, names) = parts.split_last()?;
    let mut modifiers = Modifiers::empty();
    for name in names {
        let modifier = match *name {
            "Ctrl" => Modifiers::CONTROL,
            "Alt" => Modifiers::ALT,
            "Shift" => Modifiers::SHIFT,
            "Win" | "Cmd" => Modifiers::SUPER,
            _ => return None,
        };
        if modifiers.contains(modifier) {
            return None;
        }
        modifiers |= modifier;
    }
    let code: Code = key.parse().ok()?;
    if is_modifier(code) || (modifiers.is_empty() && !alone_is_fine(key)) {
        return None;
    }
    Some(Shortcut::new(Some(modifiers).filter(|held| !held.is_empty()), code))
}

fn is_modifier(code: Code) -> bool {
    matches!(
        code,
        Code::ControlLeft
            | Code::ControlRight
            | Code::AltLeft
            | Code::AltRight
            | Code::ShiftLeft
            | Code::ShiftRight
            | Code::MetaLeft
            | Code::MetaRight
    )
}

/// The function keys and the few others that type nothing
fn alone_is_fine(key: &str) -> bool {
    let function = key
        .strip_prefix('F')
        .is_some_and(|number| number.parse::<u8>().is_ok_and(|number| (1..=24).contains(&number)));
    function || matches!(key, "Pause" | "ScrollLock" | "Insert" | "PrintScreen")
}

fn wanted(settings: &ReplaySettings) -> Option<Shortcut> {
    (settings.enabled && settings.shortcut.enabled)
        .then(|| parse(&settings.shortcut.keys))
        .flatten()
}

/// Registers the shortcut the settings want in place of the one before, if any, unless the window is taking new keys
pub fn apply(app: &AppHandle, settings: &ReplaySettings) {
    let state = app.state::<Registered>();
    let wanted = wanted(settings).filter(|_| !state.0.lock().unwrap().held);
    let old = {
        let mut current = state.0.lock().unwrap();
        if current.shortcut == wanted && !current.refused {
            return;
        }
        current.refused = false;
        current.shortcut.take()
    };
    if let Some(old) = old {
        let _ = app.global_shortcut().unregister(old);
    }
    let mut refused = false;
    if let Some(shortcut) = wanted
        && let Err(error) = app.global_shortcut().register(shortcut)
    {
        crate::errors::log(format!("cannot register the replay's shortcut: {error}"));
        refused = true;
    }
    let view = {
        let mut current = state.0.lock().unwrap();
        current.shortcut = wanted.filter(|_| !refused);
        current.refused = refused;
        view(&current)
    };
    let _ = app.emit("shortcut", view);
}

fn view(current: &Current) -> ShortcutView {
    ShortcutView {
        registered: current.shortcut.is_some(),
        taken: current.refused,
    }
}

/// The system's shortcuts go to the replay
pub fn handle(app: &AppHandle, shortcut: &Shortcut, state: ShortcutState) {
    let ours = app.state::<Registered>().0.lock().unwrap().shortcut == Some(*shortcut);
    if ours && state == ShortcutState::Pressed {
        crate::device::save_replay(app);
    }
}

#[tauri::command]
pub fn shortcut_state(registered: tauri::State<Registered>) -> ShortcutView {
    view(&registered.0.lock().unwrap())
}

/// While the window takes new keys, the ones registered let them through, and save no replay
#[tauri::command]
pub fn hold_shortcut(app: AppHandle, held: bool) {
    app.state::<Registered>().0.lock().unwrap().held = held;
    apply(&app, &app.state::<crate::settings::SettingsState>().get().replay);
}

/// Whether the window may pick these keys: "invalid", or "taken" by another program
#[tauri::command]
pub fn try_shortcut(app: AppHandle, keys: String) -> Result<(), String> {
    let shortcut = parse(&keys).ok_or("invalid")?;
    if app.state::<Registered>().0.lock().unwrap().shortcut == Some(shortcut) {
        return Ok(());
    }
    app.global_shortcut().register(shortcut).map_err(|_| "taken")?;
    let _ = app.global_shortcut().unregister(shortcut);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_modifiers_and_a_key() {
        let shortcut = parse("Ctrl+Shift+KeyR").unwrap();
        assert_eq!(shortcut.mods, Modifiers::CONTROL | Modifiers::SHIFT);
        assert_eq!(shortcut.key, Code::KeyR);
        assert_eq!(parse("F9").unwrap().mods, Modifiers::empty());
        assert!(parse("Ctrl+Alt+F9").is_some());
        assert!(parse("Win+Digit1").is_some());
    }

    #[test]
    fn refuses_what_would_get_in_the_way() {
        assert!(parse("KeyR").is_none(), "a letter alone stops the user typing it");
        assert!(parse("Space").is_none());
        assert!(parse("Ctrl+Alt+Shift+KeyR").is_none(), "more than three keys");
        assert!(parse("Ctrl+Ctrl+KeyR").is_none());
        assert!(parse("Ctrl+ShiftLeft").is_none(), "a modifier is not the key");
        assert!(parse("Ctrl+Nonsense").is_none());
        assert!(parse("").is_none());
        assert!(parse("F25").is_none());
    }
}
