mod commands;
mod discord;
mod downloads;
mod local;
#[cfg(any(target_os = "linux", windows))]
mod mpris;
mod palette;
mod settings;
mod update;

use unison_core::model::SessionSnapshot;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use tauri::{Emitter, Manager};
use unison_audio::Sink;
use unison_core::model::Member;
use unison_library::Library;
use unison_net::lyrics::LyricsRepository;
use unison_session::{Config, Controller, UiEvent};

pub struct AppState {
    pub ctl: Controller,
    pub account: Arc<unison_net::account::Account>,
    pub sync: Arc<unison_sync::Syncer>,
    pub remote: Arc<unison_sync::remote::Remote>,
    /// Le lecteur d'ici, tel que le contrôle à distance le manie.
    pub remote_player: Arc<dyn unison_sync::remote::Player>,
    pub lib: Arc<Library>,
    pub lyrics: LyricsRepository,
    pub settings: Arc<settings::Store>,
    pub downloads: downloads::Manager,
    pub local: Arc<unison_library::local::LocalMusic>,
    pub presence: Arc<discord::Presence>,
    pub personal: std::sync::Mutex<Option<(std::time::Instant, commands::Personal)>>,
    pub palettes: std::sync::Mutex<std::collections::HashMap<String, palette::Palette>>,
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_opener::init())
        .plugin(tauri_plugin_dialog::init())
        .setup(|app| {
            let cfg_dir = app.path().app_config_dir()?;
            let data_dir = app.path().app_data_dir()?;
            let store = settings::Store::load(cfg_dir.join("settings.json"));
            let s = store.get();
            let lib = Arc::new(Library::open(&data_dir.join("library.db")).map_err(|e| e.to_string())?);
            let handle = app.handle().clone();
            #[cfg(any(target_os = "linux", windows))]
            let mpris: Arc<std::sync::OnceLock<mpris::Mpris>> = Arc::new(std::sync::OnceLock::new());
            #[cfg(any(target_os = "linux", windows))]
            let mpris_ui = mpris.clone();
            let presence = Arc::new(discord::Presence::new(s.discord_enabled));
            let presence_ui = presence.clone();
            // Vrai pendant qu'on pilote un autre appareil : l'interface montre alors sa lecture, pas la nôtre.
            let controlling = Arc::new(AtomicBool::new(false));
            let controlling_ui = controlling.clone();
            let ui: unison_session::UiSink = Arc::new(move |ev: UiEvent| {
                presence_ui.on_event(&ev);
                #[cfg(any(target_os = "linux", windows))]
                if let Some(m) = mpris_ui.get() {
                    m.on_event(&ev);
                }
                if controlling_ui.load(Ordering::Relaxed) && matches!(ev, UiEvent::State { .. } | UiEvent::Position { .. }) {
                    return;
                }
                let _ = handle.emit("unison", ev);
            });
            let rt = tauri::async_runtime::handle().inner().clone();
            let store = Arc::new(store);
            let lookup_store = store.clone();
            let ctl = Controller::start(
                Config {
                    sources: Arc::new(move |id| lookup_store.get().sources.iter().find(|c| c.id == id).map(|c| c.base.clone())),
                    me: Member { id: s.device_id.clone(), name: s.name.clone(), color: s.color, is_host: true },
                    yt_dlp: s.yt_dlp.clone(),
                    downloads_dir: Some(data_dir.join("downloads")),
                    sink: Sink::Device,
                },
                lib.clone(),
                ui,
                rt,
            )?;
            #[cfg(any(target_os = "linux", windows))]
            if let Some(m) = mpris::Mpris::new(ctl.clone(), main_hwnd(app)) {
                let _ = mpris.set(m);
            }
            ctl.resolver.set_cookies_browser(Some(s.yt_cookies_browser.clone()));
            // Sans yt-dlp sur l'ordinateur, il est téléchargé ici ; les titres demandés d'ici là attendent la fin.
            if let Ok(guard) = ctl.resolver.installing().try_lock_owned() {
                let (resolver, configured, dir) = (ctl.resolver.clone(), s.yt_dlp.clone(), data_dir.join("bin"));
                tauri::async_runtime::spawn(async move {
                    let _guard = guard;
                    match unison_net::ytdlp::ensure(&configured, &dir).await {
                        Ok(bin) => resolver.set_bin(bin),
                        Err(e) => eprintln!("yt-dlp : {e}"),
                    }
                });
            }
            ctl.set_volume(s.volume);
            ctl.set_bass(s.bass);
            ctl.set_saavn(s.prefer_saavn, s.data_saver);
            let local = Arc::new(unison_library::local::LocalMusic::open(data_dir.join("local.json"), data_dir.join("covers")));
            let files = local.clone();
            ctl.set_local_files(Arc::new(move |id| files.path_of(id)));
            let files = local.clone();
            std::thread::spawn(move || files.scan());
            let lyrics = LyricsRepository::new(ctl.yt.http().clone());
            build_tray(app.handle(), ctl.clone())?;
            let account = Arc::new(unison_net::account::Account::new(data_dir.join("account.json")));
            let sync = Arc::new(unison_sync::Syncer::new(account.clone(), lib.clone(), data_dir.join("sync.json"), s.device_id.clone()));
            let remote = Arc::new(unison_sync::remote::Remote::new(account.clone(), &s.device_id, &device_name()));
            start_sync(app.handle().clone(), sync.clone(), remote.clone(), lib.clone());
            start_playback_share(ctl.clone(), account.clone(), sync.clone());
            let remote_player: Arc<dyn unison_sync::remote::Player> =
                Arc::new(RemotePlayer { ctl: ctl.clone(), app: app.handle().clone(), controlling });
            let (r, player) = (remote.clone(), remote_player.clone());
            tauri::async_runtime::spawn(async move { r.run(player).await });
            // L'interface reçoit la liste des autres appareils quand elle change, sans la redemander sans cesse.
            let (r, handle) = (remote.clone(), app.handle().clone());
            tauri::async_runtime::spawn(async move {
                let mut shown = r.watch();
                while shown.changed().await.is_ok() {
                    let _ = handle.emit("remote-status", commands::RemoteStatus { target: r.target(), devices: r.devices() });
                }
            });
            app.manage(AppState { account, sync, remote, remote_player, ctl, local, lib, lyrics, settings: store, downloads: downloads::Manager::new(data_dir.join("downloads")), presence, personal: Default::default(), palettes: Default::default() });
            Ok(())
        })
        .on_window_event(|w, ev| {
            // Retour sur la fenêtre : on récupère tout de suite ce qui s'est passé sur les autres appareils.
            if let tauri::WindowEvent::Focused(true) = ev {
                if let Some(state) = w.try_state::<AppState>() {
                    let (app, sync, remote) = (w.app_handle().clone(), state.sync.clone(), state.remote.clone());
                    tauri::async_runtime::spawn(async move { sync_and_notify(&app, &sync, &remote).await });
                }
            }
            if let tauri::WindowEvent::CloseRequested { api, .. } = ev {
                let keep = w.try_state::<AppState>().map(|s| s.settings.get().tray).unwrap_or(false);
                if keep {
                    api.prevent_close();
                    let _ = w.hide();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            local::local_view,
            local::local_scan,
            local::local_add_folder,
            local::local_remove_folder,
            local::local_exclude_folder,
            local::local_include_folder,
            local::local_hide,
            local::local_restore,
            commands::wrapped_events,
            commands::blind_start,
            commands::blind_clip,
            commands::blind_end,
            update::check_update,
            update::install_update,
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
            commands::sleep_timer,
            commands::set_sleep_timer,
            commands::cancel_sleep_timer,
            commands::get_settings,
            commands::account_email,
            commands::account_sign_in,
            commands::account_sign_up,
            commands::account_sign_out,
            commands::sync_now,
            commands::sync_other_account,
            commands::sync_adopt,
            commands::resume_offer,
            commands::resume_play,
            commands::remote_status,
            commands::remote_choose,
            commands::account_delete,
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
            commands::set_tray_and_cookies,
            commands::sources,
            commands::add_source,
            commands::remove_source,
            commands::search_source,
            commands::set_prefer_saavn,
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
        .build(tauri::generate_context!())
        .expect("error while running tauri application")
        .run(|app, event| {
            if let tauri::RunEvent::Exit = event {
                leave(app);
            }
        });
}

/// À la fermeture : l'endroit exact de l'écoute est laissé sur le compte pour la reprendre ailleurs, et les autres
/// appareils cessent tout de suite d'afficher celui-ci. Deux secondes au plus.
fn leave(app: &tauri::AppHandle) {
    let Some(state) = app.try_state::<AppState>() else { return };
    state.remote.leave();
    let (ctl, sync) = (state.ctl.clone(), state.sync.clone());
    tauri::async_runtime::block_on(async move {
        let snap = ctl.snapshot();
        let publish = async {
            let Some(item) = snap.anchor.item.as_ref().filter(|_| !snap.shared() && !ctl.in_blind_test()) else { return };
            let now = unison_sync::resume::Playing {
                track: item.track.clone(),
                position_ms: snap.anchor.position_at(ctl.host_now()).max(0),
                playing: false,
            };
            let _ = sync.publish_playback(&now, &device_name()).await;
        };
        // Le temps aussi que le « au revoir » parte sur le canal.
        let _ = tokio::time::timeout(std::time::Duration::from_secs(2), async {
            tokio::join!(publish, tokio::time::sleep(std::time::Duration::from_millis(500)))
        })
        .await;
    });
}

/// Le nom de cet ordinateur, tel que les autres appareils l'affichent.
pub fn device_name() -> String {
    #[cfg(windows)]
    let name = std::env::var("COMPUTERNAME").ok();
    #[cfg(not(windows))]
    let name = std::fs::read_to_string("/etc/hostname").ok();
    name.map(|h| h.trim().to_owned()).filter(|h| !h.is_empty() && h != "localhost").unwrap_or_else(|| "Ordinateur".into())
}

/// Fenêtre principale, à laquelle Windows rattache les contrôles média (SMTC).
#[cfg(windows)]
fn main_hwnd(app: &tauri::App) -> Option<*mut std::ffi::c_void> {
    app.get_webview_window("main")?.hwnd().ok().map(|h| h.0 as *mut std::ffi::c_void)
}

#[cfg(target_os = "linux")]
fn main_hwnd(_: &tauri::App) -> Option<*mut std::ffi::c_void> {
    None
}

/// Synchronise la bibliothèque avec le compte au lancement, quelques secondes après chaque changement fait ici, dès
/// qu'un autre appareil annonce un changement, et sinon toutes les 5 minutes (sans effet hors connexion). Une synchro
/// sans rien de neuf ne coûte qu'une petite requête : voir `Syncer::run`.
fn start_sync(app: tauri::AppHandle, sync: Arc<unison_sync::Syncer>, remote: Arc<unison_sync::remote::Remote>, lib: Arc<Library>) {
    tauri::async_runtime::spawn(async move {
        loop {
            let sent = lib.revision();
            sync_and_notify(&app, &sync, &remote).await;
            let edited = async {
                while lib.revision() == sent {
                    tokio::time::sleep(std::time::Duration::from_secs(2)).await;
                }
            };
            tokio::select! {
                _ = edited => {}
                _ = remote.changed.notified() => {}
                _ = tokio::time::sleep(std::time::Duration::from_secs(5 * 60)) => {}
            }
        }
    });
}

/// Le lecteur de ce PC, tel que les autres appareils du compte le voient et le pilotent, et l'interface qui montre
/// celui qu'on pilote. Pendant une session à plusieurs, il ne se montre pas : la musique est celle de tout le monde.
/// Ni pendant un blind test : le titre est caché.
struct RemotePlayer {
    ctl: Controller,
    app: tauri::AppHandle,
    controlling: Arc<AtomicBool>,
}

impl RemotePlayer {
    fn private(&self) -> bool {
        self.ctl.snapshot().shared() || self.ctl.in_blind_test()
    }
}

impl unison_sync::remote::Player for RemotePlayer {
    fn playing(&self) -> Option<unison_sync::resume::Playing> {
        let snap = unison_sync::remote::Player::snapshot(self)?;
        let item = snap.anchor.item?;
        Some(unison_sync::resume::Playing { track: item.track, position_ms: snap.anchor.position_ms, playing: snap.anchor.playing })
    }

    fn perform(&self, action: unison_sync::remote::Action) {
        use unison_core::protocol::Cmd;
        use unison_sync::remote::Action;
        self.apply(match action {
            Action::Play => Cmd::Resume,
            Action::Pause => Cmd::Pause,
            Action::Next => Cmd::Skip,
            Action::Previous => Cmd::Previous,
            Action::Seek { position_ms } => Cmd::Seek { position_ms },
        });
    }

    fn snapshot(&self) -> Option<SessionSnapshot> {
        if self.private() {
            return None;
        }
        let mut snap = self.ctl.snapshot();
        snap.anchor.position_ms = snap.anchor.position_at(self.ctl.host_now()).max(0);
        snap.anchor.host_time_ms = 0;
        Some(snap)
    }

    fn apply(&self, cmd: unison_core::protocol::Cmd) {
        if !self.private() {
            self.ctl.dispatch(cmd);
        }
    }

    fn take(&self, snapshot: SessionSnapshot) {
        self.ctl.take(snapshot);
    }

    fn mirror(&self, snapshot: Option<&SessionSnapshot>) {
        self.controlling.store(snapshot.is_some(), Ordering::Relaxed);
        let snap = snapshot.cloned().unwrap_or_else(|| self.ctl.snapshot_for_ui());
        let position = UiEvent::Position {
            uid: snap.anchor.item.as_ref().map(|i| i.uid.clone()),
            position_ms: snap.anchor.position_ms,
            playing: snap.anchor.playing,
            loading: false,
        };
        let _ = self.app.emit("unison", UiEvent::State { snapshot: snap });
        let _ = self.app.emit("unison", position);
    }

    fn mine(&self) -> bool {
        !self.private()
    }
}

/// Dit au compte ce qu'on écoute ici, pour pouvoir le reprendre sur un autre appareil.
fn start_playback_share(ctl: Controller, account: Arc<unison_net::account::Account>, sync: Arc<unison_sync::Syncer>) {
    tauri::async_runtime::spawn(async move {
        let mut publisher = unison_sync::resume::Publisher::default();
        loop {
            tokio::time::sleep(std::time::Duration::from_secs(1)).await;
            if account.user_id().await.is_none() {
                publisher = Default::default();
                continue;
            }
            let snap = ctl.snapshot();
            // À plusieurs, c'est l'écoute de la session, pas la sienne.
            let (Some(item), false) = (snap.anchor.item.as_ref(), snap.shared() || ctl.in_blind_test()) else { continue };
            let now = unison_sync::resume::Playing {
                track: item.track.clone(),
                position_ms: snap.anchor.position_at(ctl.host_now()).max(0),
                playing: snap.anchor.playing,
            };
            let at = unison_core::session_logic::system_now();
            if publisher.due(&now, at) {
                match sync.publish_playback(&now, &device_name()).await {
                    Ok(()) => publisher.sent(now, at),
                    Err(e) => eprintln!("reprise de lecture : {e}"),
                }
            }
        }
    });
}

/// Une synchro ; l'interface est prévenue si elle a apporté du nouveau.
async fn sync_and_notify(app: &tauri::AppHandle, sync: &unison_sync::Syncer, remote: &unison_sync::remote::Remote) {
    let result = sync.run().await;
    if result.as_ref().is_ok_and(|r| r.sent) {
        remote.announce_changed();
    }
    match result {
        Ok(report) if report.changed() => {
            let _ = app.emit("library-synced", report);
        }
        Ok(_) => {}
        Err(e) => eprintln!("synchro : {e}"),
    }
}

fn build_tray(app: &tauri::AppHandle, ctl: Controller) -> tauri::Result<()> {
    use tauri::menu::{MenuBuilder, MenuItemBuilder};
    use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
    use unison_core::protocol::Cmd;
    let show = MenuItemBuilder::with_id("show", "Afficher Unison").build(app)?;
    let toggle = MenuItemBuilder::with_id("toggle", "Lecture / Pause").build(app)?;
    let next = MenuItemBuilder::with_id("next", "Suivant").build(app)?;
    let prev = MenuItemBuilder::with_id("prev", "Précédent").build(app)?;
    let quit = MenuItemBuilder::with_id("quit", "Quitter").build(app)?;
    let menu = MenuBuilder::new(app).items(&[&show, &toggle, &prev, &next]).separator().item(&quit).build()?;
    let reveal = |app: &tauri::AppHandle| {
        if let Some(w) = app.get_webview_window("main") {
            let _ = w.show();
            let _ = w.unminimize();
            let _ = w.set_focus();
        }
    };
    let mut b = TrayIconBuilder::with_id("unison").tooltip("Unison").menu(&menu).show_menu_on_left_click(false);
    if let Some(icon) = app.default_window_icon() {
        b = b.icon(icon.clone());
    }
    b.on_menu_event(move |app, ev| match ev.id().as_ref() {
        "show" => reveal(app),
        "toggle" => {
            let playing = ctl.snapshot().anchor.playing;
            ctl.dispatch(if playing { Cmd::Pause } else { Cmd::Resume });
        }
        "next" => ctl.dispatch(Cmd::Skip),
        "prev" => ctl.dispatch(Cmd::Previous),
        "quit" => app.exit(0),
        _ => {}
    })
    .on_tray_icon_event(|tray, ev| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = ev {
            if let Some(w) = tray.app_handle().get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
        }
    })
    .build(app)?;
    Ok(())
}
