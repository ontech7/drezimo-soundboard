//! Voicemod's program, for the window to open Voicemod while it is closed: the one its bridge was last found in, kept
//! in the app's config folder, or where Voicemod installs itself.

use std::fs;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager};

const FILE_NAME: &str = "voicemod-program.txt";

/// The launcher a Mac user opens, which starts the app it keeps up to date in Application Support: tried first, so
/// Voicemod still updates itself. Where Voicemod installs on Windows is not known for sure: there only the one seen.
#[cfg(target_os = "macos")]
const INSTALLED: Option<&str> = Some("/Applications/Voicemod.app");
#[cfg(not(target_os = "macos"))]
const INSTALLED: Option<&str> = None;

/// Kept only when it changed: the bridge is found again at each start of Voicemod.
pub fn seen(app: &AppHandle, program: &Path) {
    let (Some(opened), Some(path)) = (opened(program).to_str(), path(app)) else {
        return;
    };
    if fs::read_to_string(&path).is_ok_and(|kept| kept == opened) {
        return;
    }
    if let Err(error) = write(&path, opened) {
        crate::errors::log(format!("cannot keep where Voicemod is: {error}"));
    }
}

#[tauri::command]
pub fn can_open_voicemod(app: AppHandle) -> bool {
    program(&app).is_some()
}

/// Starts Voicemod as a double click would; the window then waits for it to connect.
#[tauri::command]
pub async fn open_voicemod(app: AppHandle) -> Result<(), String> {
    let program = program(&app).ok_or("Voicemod's program is not known")?;
    let (done, opened) = tokio::sync::oneshot::channel();
    // On a thread of its own, as the shell wants on Windows
    std::thread::spawn(move || {
        let _ = done.send(crate::computer::try_open(&program.to_string_lossy()));
    });
    let outcome = opened.await.unwrap_or_else(|_| Err("stopped".into()));
    if let Err(error) = &outcome {
        crate::errors::log(format!("Voicemod could not be opened ({error})"));
    }
    outcome
}

/// What opens it: on a Mac the app around the program, as `open` takes it
fn opened(program: &Path) -> &Path {
    if cfg!(target_os = "macos") {
        // …/Voicemod.app/Contents/MacOS/Voicemod
        program.ancestors().nth(3).unwrap_or(program)
    } else {
        program
    }
}

/// Where Voicemod installs, else the program seen last, while still there
fn program(app: &AppHandle) -> Option<PathBuf> {
    let seen = path(app).and_then(|path| fs::read_to_string(path).ok());
    INSTALLED
        .map(PathBuf::from)
        .into_iter()
        .chain(seen.map(PathBuf::from))
        .find(|program| program.exists())
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(FILE_NAME))
}

fn write(path: &Path, program: &str) -> Result<(), String> {
    let folder = path.parent().ok_or("no config folder")?;
    fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    // Written aside first, so a crash never leaves half a file
    let written = path.with_extension("txt.new");
    fs::write(&written, program).map_err(|error| crate::errors::in_english(&error))?;
    fs::rename(&written, path).map_err(|error| crate::errors::in_english(&error))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn opens_the_app_around_the_program_on_a_mac() {
        let program = Path::new("/Applications/Voicemod.app/Contents/MacOS/Voicemod");
        let app = Path::new("/Applications/Voicemod.app");
        assert_eq!(opened(program), if cfg!(target_os = "macos") { app } else { program });
    }
}
