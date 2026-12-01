mod backup;
mod board;
mod board_test;
mod computer;
mod controller;
mod custom_pages;
mod device;
mod display;
mod errors;
mod firmware;
mod game_sounds;
mod knob;
mod last_page;
mod macros;
mod mixer;
mod news;
mod overlay;
mod own_sounds;
#[cfg(target_os = "macos")]
mod picoboot;
mod pictures;
mod playback;
mod press_again;
mod protocol;
mod report;
mod settings;
mod shortcut;
mod sound_overrides;
mod soundboard;
mod stats;
mod style;
mod style_pictures;
mod tasks;
mod tour;
mod tray;
mod updates;
mod voicemod;
mod voicemod_bridge;
mod voicemod_log;
mod voicemod_program;
mod wheel;
mod window;
mod wrapped;

use std::sync::Mutex;
use tauri::{AppHandle, Manager, RunEvent};

/// A string as Windows' wide-character functions take it, with its closing zero.
#[cfg(windows)]
pub(crate) fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

/// Passed by the login item (settings.rs, windows/hooks.nsh): the app then starts in the tray, with no window
pub(crate) const AUTOSTART_ARG: &str = "--autostart";

pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|app, args, _| {
            // The login item can come after the user has opened the app, and maybe closed its window again
            if !args.iter().any(|arg| arg == AUTOSTART_ARG) {
                window::open(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(
            tauri_plugin_global_shortcut::Builder::new()
                .with_handler(|app, shortcut, event| shortcut::handle(app, shortcut, event.state))
                .build(),
        )
        .manage(own_sounds::replay::Replay::default())
        .manage(shortcut::Registered::default())
        .manage(window::WindowState::default())
        .manage(Mutex::new(device::Status::default()))
        .manage(device::DisplayFrame::default())
        .manage(device::BoardViewState::default())
        .manage(device::BoardTestState::default())
        .manage(device::GameRoomState::default())
        .manage(device::LastUse::default())
        .manage(custom_pages::LibraryState::default())
        .manage(updates::UpdateStateHolder::default())
        .manage(updates::Requests::default())
        .manage(backup::ImportState::default())
        .invoke_handler(tauri::generate_handler![
            device::status,
            device::display_frame,
            device::board_view,
            device::press_pad,
            device::preview_sound,
            device::set_style_picture,
            device::clear_style_picture,
            device::style_pictures,
            device::preview_style,
            device::set_preview_volume,
            device::stop_preview,
            device::press_key,
            device::hear_sounds_again,
            device::set_sound_mode,
            device::set_sound_stops_others,
            device::read_sound_lengths,
            device::close_volume_notice,
            device::turn_knob,
            device::press_knob,
            device::preview_screen_display,
            device::go_to_page,
            device::board_test,
            device::start_board_test,
            device::set_board_test_leds,
            device::set_board_test_display,
            device::restart_board_test,
            device::stop_board_test,
            device::set_display_settings,
            device::preview_led_brightness,
            device::preview_overlay,
            device::preview_wheel,
            report::report,
            settings::settings,
            settings::set_settings,
            settings::about,
            settings::start_at_login,
            settings::set_start_at_login,
            backup::export_configuration,
            backup::check_import,
            backup::cancel_import,
            backup::apply_import,
            backup::has_before_import,
            backup::restore_before_import,
            custom_pages::custom_pages,
            custom_pages::set_custom_pages,
            custom_pages::library,
            press_again::press_outcomes,
            macros::macros,
            macros::set_macros,
            macros::try_macro,
            macros::stop_macro,
            news::news,
            news::dismiss_news,
            overlay::screens,
            own_sounds::recording_devices,
            own_sounds::open_recorder,
            own_sounds::set_recorder_gain,
            own_sounds::start_recording,
            own_sounds::stop_recording,
            own_sounds::close_recorder,
            own_sounds::close_sound,
            own_sounds::own_sounds,
            own_sounds::sound_peaks,
            own_sounds::sound_audio,
            own_sounds::save_own_sound,
            own_sounds::send_own_sound,
            own_sounds::seen_own_sound,
            own_sounds::import_sound_file,
            own_sounds::import_sound_data,
            own_sounds::add_sound_file,
            own_sounds::add_sound_data,
            own_sounds::loud_span_of,
            own_sounds::set_own_sound_place,
            own_sounds::set_own_sound_colour,
            own_sounds::set_own_sound_picture,
            own_sounds::export_pack,
            wrapped::wrapped_due,
            device::show_on_board,
            wrapped::wrapped_months,
            wrapped::wrapped,
            wrapped::trophies,
            wrapped::game_records,
            computer::open_accessibility_settings,
            device::game_room,
            device::open_game_room,
            device::close_game_room,
            own_sounds::open_pack_file,
            own_sounds::open_pack_data,
            own_sounds::import_pack,
            own_sounds::close_pack,
            own_sounds::replay::replay_state,
            own_sounds::replay::replay_peaks,
            shortcut::shortcut_state,
            shortcut::try_shortcut,
            shortcut::hold_shortcut,
            device::save_replay_now,
            own_sounds::delete_own_sound,
            own_sounds::export_own_sound,
            updates::update_state,
            updates::check_for_updates,
            updates::install_update,
            voicemod_program::can_open_voicemod,
            voicemod_program::open_voicemod,
            tour::tour_pictures,
            window::window_ready
        ])
        .register_asynchronous_uri_scheme_protocol(pictures::SCHEME, |context, request, responder| {
            let app = context.app_handle().clone();
            let path = request.uri().path().to_string();
            tauri::async_runtime::spawn(async move { responder.respond(pictures::respond(&app, &path).await) });
        })
        .on_window_event(window::on_event)
        .setup(|app| {
            // A menu bar app: no Dock icon
            #[cfg(target_os = "macos")]
            app.set_activation_policy(tauri::ActivationPolicy::Accessory);

            app.manage(settings::load(app.handle()));
            app.manage(pictures::Pictures::new(app.handle()));
            app.manage(custom_pages::load(app.handle()));
            app.manage(macros::load(app.handle()));
            app.manage(news::load(app.handle()));
            app.manage(own_sounds::load(app.handle()));
            app.manage(wrapped::load(app.handle()));
            wrapped::keep_saving(app.handle());
            tray::create(app.handle())?;
            device::start(app.handle().clone());
            let settings = app.state::<settings::SettingsState>().get();
            app.state::<own_sounds::replay::Replay>()
                .apply(app.handle(), &settings.replay, &settings.quick_recording);
            shortcut::apply(app.handle(), &settings.replay);
            tray::set_replay(app.handle(), settings.replay.enabled);
            #[cfg(target_os = "macos")]
            settings::offer_login_item(app.handle());
            // A build made here does not replace itself with a published one
            if updates::OFFICIAL {
                updates::start(app.handle());
            }

            let tour_seen = app.state::<settings::SettingsState>().get().tour_seen;
            if !std::env::args().any(|arg| arg == AUTOSTART_ARG) || !tour_seen {
                window::open(app.handle());
            }
            Ok(())
        })
        .build(tauri::generate_context!())
        .expect("error while building the app")
        .run(on_run_event);
}

#[cfg_attr(not(target_os = "macos"), allow(unused_variables))]
fn on_run_event(app: &AppHandle, event: RunEvent) {
    match event {
        // The app lives on with no window; Quit in the tray menu exits with a code
        RunEvent::ExitRequested { api, code: None, .. } => api.prevent_exit(),
        RunEvent::Exit => wrapped::save_now(app),
        // Opened again from Finder while running
        #[cfg(target_os = "macos")]
        RunEvent::Reopen { .. } => window::open(app),
        _ => {}
    }
}
