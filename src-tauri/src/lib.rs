mod commands;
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
            let ui: unison_session::UiSink = Arc::new(move |ev: UiEvent| {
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
            ctl.set_volume(s.volume);
            ctl.set_bass(s.bass);
            let lyrics = LyricsRepository::new(ctl.yt.http().clone());
            app.manage(AppState { ctl, lib, lyrics, settings: store, palettes: Default::default() });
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
        ])
        .run(tauri::generate_context!())
        .expect("error while running tauri application");
}
