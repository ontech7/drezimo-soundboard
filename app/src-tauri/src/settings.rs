//! The app's own settings, in a JSON file in its config folder. The display's settings live on the board instead, so
//! they follow it to another computer (docs/project.md, section 4).

use crate::display::texts::{ENGLISH, ITALIAN, Texts};
use crate::knob::{KnobSettings, PressAction};
use crate::own_sounds::pad::PadRecordingSettings;
use crate::own_sounds::quick::QuickRecording;
use crate::own_sounds::replay::ReplaySettings;
use crate::press_again::{ByMode, PressAgain};
use crate::soundboard::ShownPages;
use crate::wheel::WheelSettings;
use serde::{Deserialize, Deserializer, Serialize};
use serde_json::Value;
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager, State};

pub const FILE_NAME: &str = "settings.json";

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Language {
    /// The system's, when there are words for it
    #[default]
    System,
    English,
    Italian,
}

impl Language {
    /// The language the app speaks: the one picked, or the system's.
    pub fn resolved(self) -> Self {
        match self {
            Self::System if sys_locale::get_locale().is_some_and(|locale| locale.starts_with("it")) => Self::Italian,
            Self::System => Self::English,
            picked => picked,
        }
    }

    pub fn texts(self) -> &'static Texts {
        match self.resolved() {
            Self::Italian => &ITALIAN,
            _ => &ENGLISH,
        }
    }
}

/// Where the overlay sits on the main screen
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Anchor {
    TopLeft,
    Top,
    TopRight,
    Left,
    Center,
    Right,
    BottomLeft,
    Bottom,
    #[default]
    BottomRight,
}

/// Longer than any screen's name the system gives
const MAX_SCREEN_NAME: usize = 100;

/// The screen the overlay shows on. A named one that is not connected gives way to the main screen.
#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum OverlayScreen {
    /// The screen the mouse is on when the overlay appears
    #[default]
    Mouse,
    Main,
    /// As the system names it
    Named(String),
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct OverlaySettings {
    pub enabled: bool,
    pub anchor: Anchor,
    /// In percent
    pub opacity: u8,
    /// How long it stays after a page change or the knob let go
    pub seconds: u8,
    /// Shows all the time, until a knob gesture hides it
    pub always: bool,
    /// In percent of the full size
    pub size: u8,
    pub screen: OverlayScreen,
}

impl OverlaySettings {
    /// Within the ranges the window offers
    pub fn checked(self) -> Self {
        Self {
            opacity: self.opacity.clamp(40, 100),
            seconds: self.seconds.clamp(1, 30),
            // Smaller, the names get too small to read on a screen at 100 %
            size: self.size.clamp(70, 100),
            screen: match self.screen {
                OverlayScreen::Named(name) if name.chars().count() > MAX_SCREEN_NAME => OverlayScreen::Mouse,
                screen => screen,
            },
            ..self
        }
    }
}

/// When Drezimo's display shows on the PC screen
#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ShowDisplay {
    #[default]
    Never,
    Always,
    /// While one of the actions picked is under way, and a moment after
    OnActions,
}

/// Drezimo's display on the PC screen, as the Overlay page sets it
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ScreenDisplaySettings {
    pub when: ShowDisplay,
    /// The actions it shows with: the soundboard menu open, a volume the knob changes, the knob held (a peek, the
    /// row overview, the action wheel), a page change
    pub on_menu: bool,
    pub on_volumes: bool,
    pub on_knob: bool,
    pub on_page: bool,
    /// Its own place and size; otherwise the overlay's place, beside it
    pub own_look: bool,
    pub anchor: Anchor,
    /// The screen's pixels for each of the display's dots, at a 100 % scale
    pub size: u8,
    /// The latest keys, pads and knob steps below it
    pub inputs: bool,
}

impl Default for ScreenDisplaySettings {
    fn default() -> Self {
        Self {
            when: ShowDisplay::Never,
            on_menu: true,
            on_volumes: true,
            on_knob: false,
            on_page: false,
            own_look: false,
            anchor: Anchor::BottomRight,
            size: 2,
            inputs: false,
        }
    }
}

impl ScreenDisplaySettings {
    pub fn checked(self) -> Self {
        Self {
            size: self.size.clamp(1, 3),
            ..self
        }
    }
}

impl Default for OverlaySettings {
    fn default() -> Self {
        Self {
            enabled: true,
            anchor: Anchor::default(),
            opacity: 100,
            seconds: 4,
            always: false,
            size: 100,
            screen: OverlayScreen::default(),
        }
    }
}

/// The style meter, a hidden extra (src/style.rs): found from the Settings page, then turned on in the Overlay page
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct StyleSettings {
    pub found: bool,
    pub enabled: bool,
    pub anchor: Anchor,
    /// In percent of the full size
    pub size: u8,
}

impl Default for StyleSettings {
    fn default() -> Self {
        Self {
            found: false,
            enabled: false,
            anchor: Anchor::Right,
            size: 100,
        }
    }
}

impl StyleSettings {
    pub fn checked(self) -> Self {
        Self {
            size: self.size.clamp(60, 160),
            ..self
        }
    }

    pub fn on(&self) -> bool {
        self.found && self.enabled
    }
}

/// Missing fields take their defaults, so a file from an older app still loads
#[derive(Clone, Debug, Deserialize, PartialEq, Eq, Serialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub language: Language,
    /// The LEDs' brightness, in percent: the board does not keep it
    pub led_brightness: u8,
    /// What a pad does when pressed again, by its sound's mode, unless the user picked it for that pad
    #[serde(deserialize_with = "by_mode_or_default")]
    pub press_again_by_mode: ByMode,
    pub overlay: OverlaySettings,
    /// Drezimo's display on the PC screen
    pub screen_display: ScreenDisplaySettings,
    /// Shows the window's page of technical details
    pub diagnostics: bool,
    /// The welcome tour was seen through or skipped: until then the app opens its window at start, the tour on top
    pub tour_seen: bool,
    /// The Macro section's guide was seen: until then it opens with the section
    pub macro_guide_seen: bool,
    /// The latest version whose news the window showed after an update: those of the versions since show next time
    pub news_seen: Option<String>,
    /// The notice that only the others hear the sounds, while Voicemod's Mute for me is on, was answered
    pub mute_for_me_notice_seen: bool,
    /// The month's Wrapped opens by itself; it is counted either way
    pub wrapped: bool,
    /// The latest month whose Wrapped the window showed, as `YYYY-MM`
    pub wrapped_seen: Option<String>,
    /// The game room's sounds, on the computer's own output
    pub game_sounds: bool,
    pub knob: KnobSettings,
    /// The action wheel's slices and look, for the knob's gestures that open it
    pub wheel: WheelSettings,
    /// Which of Voicemod's pages the board shows
    pub shown_pages: ShownPages,
    pub style: StyleSettings,
    pub replay: ReplaySettings,
    /// Recording on an empty pad of the user's own pages, held down
    pub pad_recording: PadRecordingSettings,
    /// What the replay and a pad held to record take
    pub quick_recording: QuickRecording,
    /// Starting with the system was set once, by the app on a Mac or by the user: the app never sets it again
    pub login_item_offered: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            language: Language::default(),
            led_brightness: 50,
            press_again_by_mode: ByMode::default(),
            overlay: OverlaySettings::default(),
            screen_display: ScreenDisplaySettings::default(),
            diagnostics: false,
            tour_seen: false,
            macro_guide_seen: false,
            news_seen: None,
            wrapped: true,
            wrapped_seen: None,
            game_sounds: true,
            mute_for_me_notice_seen: false,
            knob: KnobSettings::default(),
            wheel: WheelSettings::default(),
            shown_pages: ShownPages::default(),
            style: StyleSettings::default(),
            replay: ReplaySettings::default(),
            pad_recording: PadRecordingSettings::default(),
            quick_recording: QuickRecording::default(),
            login_item_offered: false,
        }
    }
}

impl Settings {
    /// Within the ranges the window offers
    pub fn checked(mut self) -> Self {
        self.led_brightness = self.led_brightness.clamp(10, 100);
        self.overlay = self.overlay.checked();
        self.screen_display = self.screen_display.checked();
        self.knob = self.knob.checked();
        self.wheel = self.wheel.checked();
        self.shown_pages = self.shown_pages.checked();
        self.style = self.style.checked();
        self.replay = self.replay.checked();
        self
    }
}

/// The settings as the window sees them
#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsView {
    #[serde(flatten)]
    settings: Settings,
    /// The language the window speaks
    shown_language: Language,
}

impl From<Settings> for SettingsView {
    fn from(settings: Settings) -> Self {
        Self {
            shown_language: settings.language.resolved(),
            settings,
        }
    }
}

pub struct SettingsState(Mutex<Settings>);

impl SettingsState {
    pub fn get(&self) -> Settings {
        self.0.lock().unwrap().clone()
    }
}

/// The saved settings, or the defaults.
pub fn load(app: &AppHandle) -> SettingsState {
    SettingsState(Mutex::new(path(app).map(|path| load_from(&path)).unwrap_or_default()))
}

fn load_from(path: &Path) -> Settings {
    // No file is no error: a first start
    let text =
        fs::read_to_string(path).map_err(|error| (error.kind() != ErrorKind::NotFound).then(|| error.to_string()));
    match text.and_then(|text| read(&text).map_err(|error| Some(error.to_string()))) {
        Ok(settings) => settings.checked(),
        Err(None) => Settings::default(),
        Err(Some(error)) => {
            crate::errors::log(format!("unreadable settings, using the defaults: {error}"));
            set_aside(path);
            Settings::default()
        }
    }
}

/// Kept rather than written over at the next save, each under its own name so an earlier one stays too
fn set_aside(path: &Path) {
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S");
    let _ = fs::rename(path, path.with_extension(format!("json.{stamp}.unreadable")));
}

/// A settings file, the choices of older apps included: a single one for every pad before the choice by mode, the
/// replay's sources and devices and a pad's sources before they were shared.
pub fn read(text: &str) -> Result<Settings, serde_json::Error> {
    let mut value: Value = serde_json::from_str(text)?;
    if let Some(fields) = value.as_object_mut()
        && !fields.contains_key("pressAgainByMode")
        && let Some(one) = fields.get("pressAgain").cloned()
        && let Ok(one) = PressAgain::deserialize(one)
    {
        let by_mode = serde_json::to_value(ByMode::from_one(one))?;
        fields.insert("pressAgainByMode".into(), by_mode);
    }
    // A file from 1.5.0 or before
    if let Some(fields) = value.as_object_mut()
        && !fields.contains_key("quickRecording")
    {
        let quick = QuickRecording::from_before(fields.get("replay"), fields.get("padRecording"));
        fields.insert("quickRecording".into(), quick);
        // A long press left to do nothing opens the wheel, as it does for a new user
        if let Some(knob) = fields.get_mut("knob").and_then(Value::as_object_mut)
            && knob
                .get("longPress")
                .is_some_and(|action| matches!(PressAction::deserialize(action), Ok(PressAction::Nothing)))
        {
            knob.insert("longPress".into(), serde_json::to_value(PressAction::Wheel)?);
        }
    }
    let mut settings = Settings::deserialize(value)?;
    settings.press_again_by_mode = settings.press_again_by_mode.normalized();
    Ok(settings)
}

/// A broken choice by mode reads as the default, rather than losing every other setting.
fn by_mode_or_default<'de, D: Deserializer<'de>>(deserializer: D) -> Result<ByMode, D::Error> {
    Ok(ByMode::deserialize(Value::deserialize(deserializer)?).unwrap_or_default())
}

fn path(app: &AppHandle) -> Option<PathBuf> {
    Some(app.path().app_config_dir().ok()?.join(FILE_NAME))
}

fn save(app: &AppHandle, settings: &Settings) -> Result<(), String> {
    write(&path(app).ok_or("no config folder")?, settings)
}

fn write(path: &Path, settings: &Settings) -> Result<(), String> {
    // One at a time: two saves at once would share the file written aside
    static WRITING: Mutex<()> = Mutex::new(());
    let _writing = WRITING.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
    let folder = path.parent().ok_or("no config folder")?;
    fs::create_dir_all(folder).map_err(|error| crate::errors::in_english(&error))?;
    let text = serde_json::to_string_pretty(settings).map_err(|error| error.to_string())?;
    // Written aside first, so a crash never leaves half a file
    let written = path.with_extension("json.new");
    let on_disk = || -> std::io::Result<()> {
        let mut file = fs::File::create(&written)?;
        std::io::Write::write_all(&mut file, text.as_bytes())?;
        // On the disk before it takes the old one's place, so a power cut leaves one or the other whole
        file.sync_all()?;
        fs::rename(&written, path)
    };
    on_disk().map_err(|error| crate::errors::in_english(&error))
}

#[tauri::command]
pub fn settings(state: State<SettingsState>) -> SettingsView {
    state.get().into()
}

#[tauri::command]
pub fn set_settings(app: AppHandle, settings: Settings) -> Result<SettingsView, String> {
    apply(&app, settings)
}

/// The settings in use at once, everywhere, then saved
pub fn apply(app: &AppHandle, settings: Settings) -> Result<SettingsView, String> {
    let mut settings = settings.checked();
    {
        let state = app.state::<SettingsState>();
        let mut current = state.0.lock().unwrap();
        // A window that had the settings from before it was set does not undo it
        settings.login_item_offered |= current.login_item_offered;
        current.clone_from(&settings);
    }
    crate::device::apply_settings(app, settings.clone());
    app.state::<crate::own_sounds::replay::Replay>()
        .apply(app, &settings.replay, &settings.quick_recording);
    crate::shortcut::apply(app, &settings.replay);
    crate::tray::set_replay(app, settings.replay.enabled);
    crate::tray::set_language(app, settings.language);
    let view = SettingsView::from(settings.clone());
    let _ = app.emit("settings", view.clone());
    save(app, &settings).inspect_err(|error| crate::errors::log(format!("cannot save the settings: {error}")))?;
    Ok(view)
}

#[tauri::command]
pub fn about(app: AppHandle) -> About {
    About {
        version: app.package_info().version.to_string(),
        firmware: crate::firmware::VERSION.to_string(),
    }
}

#[derive(Serialize)]
pub struct About {
    version: String,
    /// The firmware the app gives the board
    firmware: String,
}

/// Starting with the system: None where the app cannot change it, as in a build that is not installed.
#[tauri::command]
pub fn start_at_login() -> Option<bool> {
    login::enabled()
}

#[tauri::command]
pub fn set_start_at_login(app: AppHandle, enabled: bool) -> Result<(), String> {
    mark_login_item_offered(&app);
    login::set(enabled)
}

/// On a Mac the app starts with the system from its first start, as the installer has it on Windows; a build made here
/// would start from its build folder, so only the published one
#[cfg(target_os = "macos")]
pub fn offer_login_item(app: &AppHandle) {
    let offered = app.state::<SettingsState>().get().login_item_offered;
    let exe = std::env::current_exe().unwrap_or_default();
    if !offers_login_item(offered, crate::updates::OFFICIAL, &exe.to_string_lossy()) {
        return;
    }
    let app = app.clone();
    std::thread::spawn(move || match login::set(true) {
        Ok(()) => mark_login_item_offered(&app),
        // Tried again at the next start
        Err(error) => crate::errors::log(error),
    });
}

#[cfg(any(target_os = "macos", test))]
fn offers_login_item(offered: bool, official: bool, exe: &str) -> bool {
    !offered && official && stays_in_place(exe)
}

/// Kept, so the app never turns starting with the system on again
fn mark_login_item_offered(app: &AppHandle) {
    let state = app.state::<SettingsState>();
    let settings = {
        let mut current = state.0.lock().unwrap();
        if current.login_item_offered {
            return;
        }
        current.login_item_offered = true;
        current.clone()
    };
    let _ = app.emit("settings", SettingsView::from(settings.clone()));
    if let Err(error) = save(app, &settings) {
        crate::errors::log(format!("cannot save the settings: {error}"));
    }
}

/// The login item the installer adds (windows/hooks.nsh), which Windows' startup apps can also turn off.
#[cfg(windows)]
mod login {
    use crate::wide;
    use std::path::PathBuf;
    use windows_sys::Win32::Foundation::ERROR_SUCCESS;
    use windows_sys::Win32::System::Registry::{
        HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_BINARY, RRF_RT_REG_SZ, RegDeleteKeyValueW, RegGetValueW, RegSetKeyValueW,
    };

    const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";
    /// Where Windows' startup apps keep the ones turned off: an odd first byte
    const APPROVED: &str = r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run";
    const NAME: &str = "Drezimo Soundboard";

    pub fn enabled() -> Option<bool> {
        installed_exe()?;
        if !value_exists(RUN, RRF_RT_REG_SZ) {
            return Some(false);
        }
        let mut state = [0u8; 64];
        let mut size = state.len() as u32;
        let read = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(APPROVED).as_ptr(),
                wide(NAME).as_ptr(),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                state.as_mut_ptr().cast(),
                &mut size,
            )
        };
        Some(read != ERROR_SUCCESS || state[0] % 2 == 0)
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let exe = installed_exe().ok_or("the app is not installed")?;
        if enabled {
            write_run(&format!("\"{}\" {}", exe.display(), crate::AUTOSTART_ARG))?;
        } else {
            delete(RUN);
        }
        // Turned off in the startup apps, the Run value alone would stay off
        delete(APPROVED);
        Ok(())
    }

    fn write_run(command: &str) -> Result<(), String> {
        let data: Vec<u8> = wide(command).iter().flat_map(|unit| unit.to_le_bytes()).collect();
        let written = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                wide(RUN).as_ptr(),
                wide(NAME).as_ptr(),
                REG_SZ,
                data.as_ptr().cast(),
                data.len() as u32,
            )
        };
        if written == ERROR_SUCCESS {
            Ok(())
        } else {
            Err(format!("cannot write the login item (error {written})"))
        }
    }

    /// The app's path, when it runs from where the installer put it
    fn installed_exe() -> Option<PathBuf> {
        let exe = std::env::current_exe().ok()?;
        exe.with_file_name("uninstall.exe").is_file().then_some(exe)
    }

    fn value_exists(key: &str, kind: u32) -> bool {
        let found = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                wide(key).as_ptr(),
                wide(NAME).as_ptr(),
                kind,
                std::ptr::null_mut(),
                std::ptr::null_mut(),
                std::ptr::null_mut(),
            )
        };
        found == ERROR_SUCCESS
    }

    fn delete(key: &str) {
        unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, wide(key).as_ptr(), wide(NAME).as_ptr()) };
    }
}

/// A launch agent: launchd reads its file at each login, so the file alone turns it on. System Settings can also turn it
/// off among the login items, which the app cannot see.
#[cfg(target_os = "macos")]
mod login {
    use super::{agent_program, launch_agent, stays_in_place};
    use std::path::PathBuf;
    use std::{fs, io};

    const FILE: &str = "dev.drezimo.soundboard.plist";

    pub fn enabled() -> Option<bool> {
        let exe = installed_exe()?;
        let agent = fs::read_to_string(agents_folder()?.join(FILE));
        // With another path in it, the app has moved since and the agent starts nothing
        Some(agent.is_ok_and(|agent| agent.contains(&agent_program(&exe))))
    }

    pub fn set(enabled: bool) -> Result<(), String> {
        let exe = installed_exe().ok_or("the app is not installed")?;
        let folder = agents_folder().ok_or("no home folder")?;
        let done = if enabled {
            fs::create_dir_all(&folder).and_then(|()| fs::write(folder.join(FILE), launch_agent(&exe)))
        } else {
            fs::remove_file(folder.join(FILE)).or_else(|error| match error.kind() {
                io::ErrorKind::NotFound => Ok(()),
                _ => Err(error),
            })
        };
        done.map_err(|error| format!("cannot change the login item: {error}"))
    }

    fn installed_exe() -> Option<String> {
        let exe = std::env::current_exe().ok()?;
        exe.to_str().filter(|path| stays_in_place(path)).map(String::from)
    }

    fn agents_folder() -> Option<PathBuf> {
        Some(PathBuf::from(std::env::var_os("HOME")?).join("Library/LaunchAgents"))
    }
}

/// What launchd runs at login: the app in the menu bar, with no window. Without KeepAlive, Quit stays quit.
#[cfg(any(target_os = "macos", test))]
fn launch_agent(exe: &str) -> String {
    format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>Label</key>
	<string>dev.drezimo.soundboard</string>
	<key>ProgramArguments</key>
	<array>
		{program}
		<string>{autostart}</string>
	</array>
	<key>RunAtLoad</key>
	<true/>
	<key>ProcessType</key>
	<string>Interactive</string>
</dict>
</plist>
"#,
        program = agent_program(exe),
        autostart = crate::AUTOSTART_ARG
    )
}

/// The app's path, as the launch agent holds it
#[cfg(any(target_os = "macos", test))]
fn agent_program(exe: &str) -> String {
    let exe = exe.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;");
    format!("<string>{exe}</string>")
}

/// An app bundle at a lasting path: not one still on its disk image, nor one that macOS runs from a random copy because
/// it was opened where it was downloaded.
#[cfg(any(target_os = "macos", test))]
fn stays_in_place(exe: &str) -> bool {
    exe.contains(".app/Contents/MacOS/") && !exe.starts_with("/Volumes/") && !exe.contains("/AppTranslocation/")
}

#[cfg(not(any(windows, target_os = "macos")))]
mod login {
    pub fn enabled() -> Option<bool> {
        None
    }

    pub fn set(_enabled: bool) -> Result<(), String> {
        Err("not available on this system".to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_launch_agent_starts_the_app_with_no_window() {
        let agent = launch_agent("/Applications/R&B <1>.app/Contents/MacOS/drezimo");
        assert!(agent.contains("<string>/Applications/R&amp;B &lt;1&gt;.app/Contents/MacOS/drezimo</string>"));
        assert!(agent.contains("<string>--autostart</string>"));
        assert!(agent.contains("<key>RunAtLoad</key>\n\t<true/>"));
        assert!(!agent.contains("KeepAlive"));
    }

    #[test]
    fn only_a_bundle_at_a_lasting_path_can_start_at_login() {
        let in_bundle = "Drezimo Soundboard.app/Contents/MacOS/drezimo";
        assert!(stays_in_place(&format!("/Applications/{in_bundle}")));
        assert!(stays_in_place(&format!("/Users/me/Applications/{in_bundle}")));
        assert!(!stays_in_place("/Users/me/drezimo/app/src-tauri/target/debug/drezimo"));
        assert!(!stays_in_place(&format!("/Volumes/Drezimo Soundboard/{in_bundle}")));
        assert!(!stays_in_place(&format!(
            "/private/var/folders/ab/T/AppTranslocation/1234/d/{in_bundle}"
        )));
    }

    #[test]
    fn the_published_app_starts_with_the_mac_from_its_first_start_only() {
        let installed = "/Applications/Drezimo Soundboard.app/Contents/MacOS/drezimo";
        assert!(offers_login_item(false, true, installed));
        assert!(
            !offers_login_item(true, true, installed),
            "set once already: the user's choice stays"
        );
        assert!(!offers_login_item(false, false, installed), "a build made here");
        assert!(!offers_login_item(
            false,
            true,
            "/Volumes/Drezimo Soundboard/Drezimo Soundboard.app/Contents/MacOS/drezimo"
        ));
    }

    #[test]
    fn the_login_item_set_once_is_kept_in_the_file() {
        assert!(!Settings::default().login_item_offered);
        assert!(!read("{}").unwrap().login_item_offered, "an older file");
        assert!(read(r#"{"loginItemOffered": true}"#).unwrap().login_item_offered);
    }

    #[test]
    fn a_screen_name_longer_than_any_screens_is_the_mouses() {
        let named = |length: usize| OverlaySettings {
            screen: OverlayScreen::Named("s".repeat(length)),
            ..OverlaySettings::default()
        };
        assert_eq!(named(100).checked().screen, named(100).screen);
        assert_eq!(named(101).checked().screen, OverlayScreen::Mouse);
    }

    #[test]
    fn an_older_file_loads_with_the_new_fields() {
        let older = r#"{
            "language": "italian",
            "ledBrightness": 70,
            "overlay": { "enabled": true, "anchor": "top", "opacity": 90, "seconds": 5, "size": 80 },
            "diagnostics": true,
            "tourSeen": true,
            "pressAgain": "bounce"
        }"#;
        let settings: Settings = serde_json::from_str(older).unwrap();
        assert_eq!(settings.language, Language::Italian);
        assert_eq!(settings.led_brightness, 70);
        assert_eq!(settings.overlay.anchor, Anchor::Top);
        assert!(settings.tour_seen);
        assert!(!settings.mute_for_me_notice_seen);
        assert_eq!(settings.press_again_by_mode, ByMode::default());
        assert_eq!(settings.overlay.screen, OverlayScreen::Mouse);
        assert_eq!(settings.knob, KnobSettings::default());
    }

    #[test]
    fn the_overlays_screen_keeps_its_json_forms() {
        for (screen, json) in [
            (OverlayScreen::Mouse, r#""mouse""#),
            (OverlayScreen::Main, r#""main""#),
            (OverlayScreen::Named("DELL U2720Q".into()), r#"{"named":"DELL U2720Q"}"#),
        ] {
            assert_eq!(serde_json::to_string(&screen).unwrap(), json);
            assert_eq!(serde_json::from_str::<OverlayScreen>(json).unwrap(), screen);
        }
    }

    #[test]
    fn an_old_single_choice_migrates_and_is_not_written_again() {
        let settings = read(r#"{"pressAgain": "stop"}"#).unwrap();
        assert_eq!(settings.press_again_by_mode, ByMode::from_one(PressAgain::Stop));
        let written = serde_json::to_value(&settings).unwrap();
        assert!(written.get("pressAgain").is_none());
        assert!(written.get("pressAgainByMode").is_some());
        // Both present: the new one wins
        let both = read(r#"{"pressAgain": "stop", "pressAgainByMode": {}}"#).unwrap();
        assert_eq!(both.press_again_by_mode, ByMode::default());
    }

    #[test]
    fn the_replay_and_a_pad_held_share_what_they_record() {
        use crate::own_sounds::quick::QuickSources;
        let quick = |text: &str| read(text).unwrap().quick_recording;
        assert_eq!(Settings::default().quick_recording.sources, QuickSources::Computer);
        let replay_on = quick(
            r#"{"replay": {"enabled": true, "sources": "both", "microphone": "mic-1", "output": null},
                "padRecording": {"sources": "computer"}}"#,
        );
        assert_eq!(replay_on.sources, QuickSources::Both, "the replay's, when on");
        assert_eq!(replay_on.microphone.as_deref(), Some("mic-1"));
        assert_eq!(replay_on.output, None);
        let replay_off =
            quick(r#"{"replay": {"sources": "microphone", "output": "out-1"}, "padRecording": {"sources": "both"}}"#);
        assert_eq!(
            replay_off.sources,
            QuickSources::Both,
            "the pad's, when the replay is off"
        );
        assert_eq!(
            replay_off.output.as_deref(),
            Some("out-1"),
            "the devices are the replay's either way"
        );
        assert_eq!(
            quick(r#"{"padRecording": {"enabled": true, "sources": "microphone"}}"#).sources,
            QuickSources::Computer,
            "the pad's microphone was the old default"
        );
        assert_eq!(quick(r#"{"ledBrightness": 30}"#), QuickRecording::default());
        assert_eq!(
            quick(r#"{"quickRecording": {"sources": "microphone"}, "replay": {"enabled": true, "sources": "both"}}"#)
                .sources,
            QuickSources::Microphone,
            "a shared choice is never read again from the old ones"
        );
    }

    #[test]
    fn a_long_press_that_did_nothing_before_opens_the_wheel() {
        assert_eq!(Settings::default().knob.long_press, PressAction::Wheel);
        assert_eq!(Settings::default().wheel, WheelSettings::default(), "with its slices");
        let long_press = |long_press: PressAction, since: bool| {
            let mut file = serde_json::json!({ "knob": { "longPress": long_press } });
            if since {
                file["quickRecording"] = serde_json::to_value(QuickRecording::default()).unwrap();
            }
            read(&file.to_string()).unwrap().knob.long_press
        };
        assert_eq!(
            long_press(PressAction::Nothing, false),
            PressAction::Wheel,
            "from 1.5.0"
        );
        assert_eq!(
            long_press(PressAction::MuteMic, false),
            PressAction::MuteMic,
            "picked then"
        );
        assert_eq!(
            long_press(PressAction::Nothing, true),
            PressAction::Nothing,
            "picked since"
        );
        assert_eq!(read("{}").unwrap().knob.long_press, PressAction::Wheel);
    }

    #[test]
    fn a_choice_by_mode_reads_as_the_window_offers_it() {
        let settings = read(r#"{"pressAgainByMode": {"playRestart": "restart", "playPause": "stop"}}"#).unwrap();
        assert_eq!(settings.press_again_by_mode.play_restart, PressAgain::Voicemod);
        assert_eq!(settings.press_again_by_mode.play_pause, PressAgain::Stop);
    }

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("drezimo-settings-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn an_unreadable_file_is_kept_aside_not_written_over() {
        let folder = folder("unreadable");
        let path = folder.join(FILE_NAME);
        fs::write(&path, "{ not quite json").unwrap();
        assert_eq!(load_from(&path), Settings::default());
        let aside = || {
            fs::read_dir(&folder)
                .unwrap()
                .map(|entry| entry.unwrap().path())
                .filter(|path| path.to_string_lossy().ends_with(".unreadable"))
                .map(|path| fs::read_to_string(path).unwrap())
                .collect::<Vec<_>>()
        };
        assert_eq!(aside(), ["{ not quite json"]);
        write(&path, &Settings::default()).unwrap();
        assert_eq!(aside(), ["{ not quite json"], "still there after a save");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_file_that_is_not_text_is_kept_aside_too() {
        let folder = folder("not-text");
        let path = folder.join(FILE_NAME);
        fs::write(&path, [0xff, 0xfe, 0x7b]).unwrap();
        assert_eq!(load_from(&path), Settings::default());
        assert!(!path.exists());
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "kept under another name");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn saved_settings_load_again() {
        let folder = folder("saved");
        let path = folder.join(FILE_NAME);
        assert_eq!(load_from(&path), Settings::default(), "none yet");
        let settings = Settings {
            led_brightness: 30,
            tour_seen: true,
            ..Settings::default()
        };
        write(&path, &settings).unwrap();
        assert_eq!(load_from(&path), settings);
        assert_eq!(fs::read_dir(&folder).unwrap().count(), 1, "nothing left aside");
        let _ = fs::remove_dir_all(&folder);
    }

    #[test]
    fn a_broken_choice_by_mode_keeps_the_other_settings() {
        for broken in ["null", r#""stop""#, "[1, 2]"] {
            let settings = read(&format!(r#"{{"ledBrightness": 30, "pressAgainByMode": {broken}}}"#)).unwrap();
            assert_eq!(settings.led_brightness, 30, "{broken}");
            assert_eq!(settings.press_again_by_mode, ByMode::default(), "{broken}");
        }
    }
}
