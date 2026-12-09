mod commands;
mod discord;
mod downloads;
#[cfg(target_os = "linux")]
mod mpris;
mod palette;
mod settings;

use std::sync::Arc;
use tauri::{Emitter, Manager};
use unison_audio::Sink;
use unison_core::model::Member;
use unison_library::Library;
use unison_net::lyrics::LyricsRepository;
use unison_session::{Config, Controller, UiEvent};

pub struct AppState {
    pub ctl: Controller,
    pub lib: Arc<Library>,
    pub lyrics: LyricsRepository,
    pub settings: settings::Store,
    pub downloads: downloads::Manager,
    pub presence: Arc<discord::Presence>,
    pub personal: std::sync::Mutex<Option<(std::time::Instant, commands::Personal)>>,
    pub palettes: std::sync::Mutex<std::collections::HashMap<String, palette::Palette>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .setup(|app| {
            let cfg_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let store = settings::Store::load(cfg_dir.join("settings.json"));
            let s = store.get();
            let lib = Arc::new(Library::open(&data_dir.join("library.db")).map_err(|e| e.to_string())?);
            let handle = app.handle().clone();
            #[cfg(target_os = "linux")]
            let mpris: Arc<std::sync::OnceLock<mpris::Mpris>> = Arc::new(std::sync::OnceLock::new());
            #[cfg(target_os = "linux")]
            let mpris_ui = mpris.clone();
            let presence = Arc::new(discord::Presence::new(s.discord_enabled, s.discord_app_id.clone()));
            let presence_ui = presence.clone();
            let ui: unison_session::UiSink = Arc::new(move |ev: UiEvent| {
                presence_ui.on_event(&ev);
                #[cfg(target_os = "linux")]
                if let Some(m) = mpris_ui.get() {
                    m.on_event(&ev);
                }
                let _ = handle.emit("unison", ev);
            });
            let rt = tauri::async_runtime::handle().inner().clone();
            let ctl = Controller::start(
                Config {
                    me: Member { id: s.device_id.clone(), name: s.name.clone(), color: s.color, is_host: true },
                    yt_dlp: s.yt_dlp.clone(),
                    downloads_dir: Some(data_dir.join("downloads")),
                    sink: Sink::Device,
                },
                lib.clone(),
                ui,
                rt,
            )?;
            #[cfg(target_os = "linux")]
            if let Some(m) = mpris::Mpris::new(ctl.clone()) {
                let _ = mpris.set(m);
            }
            ctl.set_volume(s.volume);
            ctl.set_bass(s.bass);
            let lyrics = LyricsRepository::new(ctl.yt.http().clone());
            app.manage(AppState { ctl, lib, lyrics, settings: store, downloads: downloads::Manager::new(data_dir.join("downloads")), presence, personal: Default::default(), palettes: Default::default() });
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::search,
            commands::suggestions,
            commands::home,
            commands::collection,
            commands::artist,
            commands::browse,
            commands::related,
            commands::radio,
            commands::track_info,
            commands::lyrics,
            commands::snapshot,
            commands::dispatch,
            commands::play_tracks,
            commands::set_volume,
            commands::set_bass,
            commands::get_settings,
            commands::set_name,
            commands::favorites,
            commands::favorite_ids,
            commands::toggle_favorite,
            commands::add_favorites,
            commands::playlists,
            commands::playlist_tracks,
            commands::create_playlist,
            commands::rename_playlist,
            commands::delete_playlist,
            commands::add_to_playlist,
            commands::remove_playlist_track,
            commands::move_playlist_track,
            commands::saved,
            commands::save_item,
            commands::unsave_item,
            commands::subscriptions,
            commands::subscribe,
            commands::unsubscribe,
            commands::history,
            commands::most_played,
            commands::clear_history,
            commands::search_library,
            commands::home_shortcuts,
            commands::palette,
            commands::home_personal,
            commands::set_discord,
            commands::import_csv,
            commands::download_tracks,
            commands::downloads,
            commands::delete_download,
            commands::together_host,
            commands::together_join,
            commands::together_leave,
            commands::together_status,
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
