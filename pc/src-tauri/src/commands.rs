use crate::settings::Settings;
use crate::AppState;
use serde::Serialize;
use tauri::State;
use unison_core::frecency::{self, PlayContext};
use unison_core::lyrics::Lyrics;
use unison_core::model::*;
use unison_core::protocol::Cmd;
use unison_core::session_logic::system_now;
use unison_core::sleep_timer::SleepTimer;
use unison_library::*;
use unison_net::account::Outcome;
use unison_session::SleepStatus;
use unison_net::innertube::SearchFilter;
use unison_net::parser::{ArtistPage, CollectionPage, Section, YtItem};
use unison_net::saavn;

type R<T> = std::result::Result<T, String>;

fn e<E: std::fmt::Display>(err: E) -> String {
    err.to_string()
}

// ---- catalogue ----

#[tauri::command]
pub async fn search(s: State<'_, AppState>, query: String, filter: SearchFilter) -> R<Vec<YtItem>> {
    s.ctl.yt.search(&query, filter).await.map_err(e)
}

#[tauri::command]
pub async fn suggestions(s: State<'_, AppState>, input: String) -> R<Vec<String>> {
    s.ctl.yt.suggestions(&input).await.map_err(e)
}

#[tauri::command]
pub async fn home(s: State<'_, AppState>) -> R<Vec<Section>> {
    s.ctl.yt.home().await.map_err(e)
}

#[tauri::command]
pub async fn collection(s: State<'_, AppState>, browse_id: String) -> R<CollectionPage> {
    s.ctl.yt.collection(&browse_id).await.map_err(e)
}

#[tauri::command]
pub async fn artist(s: State<'_, AppState>, browse_id: String) -> R<ArtistPage> {
    s.ctl.yt.artist(&browse_id).await.map_err(e)
}

#[tauri::command]
pub async fn browse(s: State<'_, AppState>, browse_id: String, params: Option<String>) -> R<Vec<Section>> {
    s.ctl.yt.browse(&browse_id, params.as_deref()).await.map_err(e)
}

#[tauri::command]
pub async fn related(s: State<'_, AppState>, video_id: String) -> R<Vec<Section>> {
    s.ctl.yt.related(&video_id).await.map_err(e)
}

#[tauri::command]
pub async fn radio(s: State<'_, AppState>, video_id: String) -> R<Vec<Track>> {
    s.ctl.yt.radio(&video_id).await.map_err(e)
}

#[tauri::command]
pub async fn track_info(s: State<'_, AppState>, video_id: String) -> R<Option<Track>> {
    s.ctl.yt.track(&video_id).await.map_err(e)
}

#[tauri::command]
pub async fn lyrics(s: State<'_, AppState>, track: Track) -> R<Option<Lyrics>> {
    Ok(s.lyrics.lyrics_for(&track).await)
}

// ---- lecture ----

#[tauri::command]
pub fn snapshot(s: State<'_, AppState>) -> SessionSnapshot {
    match s.remote.target() {
        Some(_) => s.remote.mirrored().unwrap_or_default(),
        None => s.ctl.snapshot_for_ui(),
    }
}

#[tauri::command]
pub fn dispatch(s: State<'_, AppState>, cmd: Cmd) {
    match s.remote.target() {
        Some(device) => {
            // Un fichier de ce disque ne peut pas se jouer sur l'autre appareil : on ne l'ajoute pas à sa file.
            let cmd = match cmd {
                Cmd::Add { ref track, .. } if unison_library::local::is_local(&track.id) => return,
                Cmd::AddMany { mut tracks, play_next, auto } => {
                    tracks.retain(|t| !unison_library::local::is_local(&t.id));
                    if tracks.is_empty() {
                        return;
                    }
                    Cmd::AddMany { tracks, play_next, auto }
                }
                other => other,
            };
            s.remote.send_cmd(&device, cmd)
        }
        None => s.ctl.dispatch(cmd),
    }
}

#[tauri::command]
pub fn play_tracks(s: State<'_, AppState>, tracks: Vec<Track>, index: i32, shuffle: bool, ctx: Option<PlayContext>) {
    if let Some(device) = s.remote.target() {
        // Un fichier de ce disque ne peut se jouer qu'ici : on revient sur ce PC.
        let local = tracks.get(index.max(0) as usize).is_some_and(|t| unison_library::local::is_local(&t.id));
        if !local {
            return s.remote.send_cmd(&device, Cmd::PlayAll { tracks, index, shuffle });
        }
        s.remote.release(s.remote_player.as_ref());
    }
    s.ctl.play_tracks(tracks, index, shuffle, ctx);
}

#[tauri::command]
pub fn set_volume(s: State<'_, AppState>, volume: f32) {
    s.ctl.set_volume(volume);
    s.settings.update(|c| c.volume = volume);
}

#[tauri::command]
pub fn sleep_timer(s: State<'_, AppState>) -> Option<SleepStatus> {
    s.ctl.sleep_timer()
}

/// `minutes` absent : arrêt à la fin du titre en cours.
#[tauri::command]
pub fn set_sleep_timer(s: State<'_, AppState>, minutes: Option<u32>) -> bool {
    s.ctl.set_sleep_timer(match minutes {
        Some(m) => SleepTimer::in_minutes(m, system_now()),
        None => SleepTimer::TrackEnd,
    })
}

#[tauri::command]
pub fn cancel_sleep_timer(s: State<'_, AppState>) {
    s.ctl.cancel_sleep_timer();
}

#[tauri::command]
pub fn set_bass(s: State<'_, AppState>, level: usize) {
    s.ctl.set_bass(level);
    s.settings.update(|c| c.bass = level);
}

#[tauri::command]
pub fn get_settings(s: State<'_, AppState>) -> Settings {
    s.settings.get()
}

/// L'adresse du compte Unison connecté, ou rien.
#[tauri::command]
pub async fn account_email(s: State<'_, AppState>) -> R<Option<String>> {
    Ok(s.account.email().await)
}

/// Vrai si l'on est connecté.
#[tauri::command]
pub async fn account_sign_in(s: State<'_, AppState>, email: String, password: String) -> R<bool> {
    Ok(s.account.sign_in(&email, &password).await? == Outcome::SignedIn)
}

/// Faux s'il faut d'abord confirmer l'adresse avec le lien reçu par e-mail.
#[tauri::command]
pub async fn account_sign_up(s: State<'_, AppState>, email: String, password: String) -> R<bool> {
    Ok(s.account.sign_up(&email, &password).await? == Outcome::SignedIn)
}

/// Synchronise tout de suite et dit ce qui a changé sur cet ordinateur.
#[tauri::command]
pub async fn sync_now(app: tauri::AppHandle, s: State<'_, AppState>) -> R<unison_sync::Report> {
    let report = s.sync.run().await?;
    if report.sent {
        s.remote.announce_changed();
    }
    if report.changed() {
        let _ = tauri::Emitter::emit(&app, "library-synced", report.clone());
    }
    Ok(report)
}

/// Vrai si cet ordinateur garde la bibliothèque d'un autre compte et attend qu'on choisisse quoi en faire.
#[tauri::command]
pub async fn sync_other_account(s: State<'_, AppState>) -> R<bool> {
    Ok(s.sync.other_account().await)
}

/// Garde la bibliothèque de cet ordinateur (ajoutée au compte) ou l'efface, puis synchronise.
#[tauri::command]
pub async fn sync_adopt(app: tauri::AppHandle, s: State<'_, AppState>, keep_here: bool) -> R<unison_sync::Report> {
    let report = s.sync.adopt(keep_here).await?;
    if report.sent {
        s.remote.announce_changed();
    }
    // Effacée ou complétée : les pages ouvertes se rechargent.
    let _ = tauri::Emitter::emit(&app, "library-synced", report.clone());
    Ok(report)
}

/// L'écoute d'un autre appareil à proposer, si l'on n'est pas déjà en train d'écouter quelque chose ici.
#[tauri::command]
pub async fn resume_offer(s: State<'_, AppState>) -> R<Option<unison_sync::resume::Offer>> {
    let snap = s.ctl.snapshot();
    if snap.anchor.playing || snap.shared() || s.remote.target().is_some() {
        return Ok(None);
    }
    // Un appareil ouvert en ce moment se choisit dans le lecteur : la proposition ne sert que pour un appareil fermé.
    let open = s.remote.devices();
    let offer = s.sync.remote_playback().await?.filter(|o| !open.iter().any(|d| d.pickable && d.id == o.device));
    // Déjà au même endroit du même titre : rien à proposer.
    Ok(offer.filter(|o| {
        !snap.anchor.item.as_ref().is_some_and(|i| i.track.id == o.track.id && (snap.anchor.position_ms - o.position_ms).abs() < 5_000)
    }))
}

#[tauri::command]
pub fn resume_play(s: State<'_, AppState>, device: String, track: Track, position_ms: i64) {
    // A file on the other device's disk cannot be played here.
    if unison_library::local::is_local(&track.id) {
        return;
    }
    // S'il est joignable en direct, il se met en pause immédiatement.
    s.remote.send(&device, unison_sync::remote::Action::Pause);
    s.ctl.play_at(track.clone(), position_ms);
    // L'autre appareil est prévenu tout de suite, sans attendre le prochain envoi.
    let sync = s.sync.clone();
    tauri::async_runtime::spawn(async move {
        let now = unison_sync::resume::Playing { track, position_ms, playing: true };
        if let Err(e) = sync.publish_playback(&now, &crate::device_name()).await {
            eprintln!("reprise de lecture : {e}");
        }
    });
}

#[derive(Clone, serde::Serialize)]
pub struct RemoteStatus {
    /// L'appareil qu'on pilote ; absent si la musique se joue ici.
    pub target: Option<String>,
    pub devices: Vec<unison_sync::remote::Device>,
}

/// Les autres appareils du compte ouverts en ce moment, et celui qu'on pilote.
#[tauri::command]
pub fn remote_status(s: State<'_, AppState>) -> RemoteStatus {
    RemoteStatus { target: s.remote.target(), devices: s.remote.devices() }
}

/// Choisit où la musique se joue : `None` pour ce PC.
#[tauri::command]
pub fn remote_choose(s: State<'_, AppState>, device: Option<String>) {
    s.remote.choose(device.as_deref(), s.remote_player.as_ref());
}

#[tauri::command]
pub async fn account_sign_out(s: State<'_, AppState>) -> R<()> {
    s.account.sign_out().await;
    Ok(())
}

/// Deletes the Unison account and its synced data (GDPR right to erasure).
#[tauri::command]
pub async fn account_delete(s: State<'_, AppState>) -> R<()> {
    s.account.delete().await
}

#[tauri::command]
pub fn set_name(s: State<'_, AppState>, name: String, color: i32) -> Settings {
    s.settings.update(|c| {
        c.name = name.trim().to_string();
        c.color = color;
    })
}

// ---- bibliothèque ----

#[tauri::command]
pub fn favorites(s: State<'_, AppState>) -> R<Vec<Track>> {
    s.lib.favorites().map_err(e)
}

#[tauri::command]
pub fn favorite_ids(s: State<'_, AppState>) -> R<Vec<String>> {
    s.lib.favorite_ids().map_err(e)
}

#[tauri::command]
pub fn toggle_favorite(s: State<'_, AppState>, track: Track) -> R<bool> {
    s.lib.toggle_favorite(&track).map_err(e)
}

#[tauri::command]
pub fn add_favorites(s: State<'_, AppState>, tracks: Vec<Track>) -> R<()> {
    s.lib.add_favorites(&tracks).map_err(e)
}

#[tauri::command]
pub fn playlists(s: State<'_, AppState>) -> R<Vec<PlaylistSummary>> {
    s.lib.playlists().map_err(e)
}

#[tauri::command]
pub fn playlist_tracks(s: State<'_, AppState>, pid: i64) -> R<Vec<PlaylistTrack>> {
    s.lib.playlist_tracks(pid).map_err(e)
}

#[tauri::command]
pub fn create_playlist(s: State<'_, AppState>, name: String) -> R<i64> {
    s.lib.create_playlist(&name).map_err(e)
}

#[tauri::command]
pub fn rename_playlist(s: State<'_, AppState>, pid: i64, name: String) -> R<()> {
    s.lib.rename_playlist(pid, &name).map_err(e)
}

#[tauri::command]
pub fn delete_playlist(s: State<'_, AppState>, pid: i64) -> R<()> {
    s.lib.delete_playlist(pid).map_err(e)
}

#[tauri::command]
pub fn add_to_playlist(s: State<'_, AppState>, pid: i64, tracks: Vec<Track>) -> R<usize> {
    s.lib.append_to_playlist(pid, &tracks).map_err(e)
}

#[tauri::command]
pub fn remove_playlist_track(s: State<'_, AppState>, row_id: i64) -> R<()> {
    s.lib.remove_playlist_track(row_id).map_err(e)
}

#[tauri::command]
pub fn move_playlist_track(s: State<'_, AppState>, row_id: i64, to: usize) -> R<()> {
    s.lib.move_playlist_track(row_id, to).map_err(e)
}

#[tauri::command]
pub fn saved(s: State<'_, AppState>) -> R<Vec<Saved>> {
    s.lib.saved().map_err(e)
}

#[tauri::command]
pub fn save_item(s: State<'_, AppState>, item: Saved) -> R<()> {
    s.lib.save(&item).map_err(e)
}

#[tauri::command]
pub fn unsave_item(s: State<'_, AppState>, browse_id: String) -> R<()> {
    s.lib.unsave(&browse_id).map_err(e)
}

#[tauri::command]
pub fn subscriptions(s: State<'_, AppState>) -> R<Vec<Subscription>> {
    s.lib.subscriptions().map_err(e)
}

#[tauri::command]
pub fn subscribe(s: State<'_, AppState>, browse_id: String, name: String, thumbnail: String) -> R<()> {
    s.lib.subscribe(&browse_id, &name, &thumbnail).map_err(e)
}

#[tauri::command]
pub fn unsubscribe(s: State<'_, AppState>, browse_id: String) -> R<()> {
    s.lib.unsubscribe(&browse_id).map_err(e)
}

#[tauri::command]
pub fn history(s: State<'_, AppState>, limit: i64) -> R<Vec<HistoryEntry>> {
    s.lib.history(limit).map_err(e)
}

#[tauri::command]
pub fn most_played(s: State<'_, AppState>, limit: i64) -> R<Vec<Track>> {
    s.lib.most_played(limit).map_err(e)
}

#[tauri::command]
pub fn clear_history(s: State<'_, AppState>) -> R<()> {
    s.lib.clear_history().map_err(e)?;
    // Effacé ici, effacé du compte : tout de suite, ou à la prochaine synchro si l'on est hors ligne.
    let sync = s.sync.clone();
    tauri::async_runtime::spawn(async move {
        if let Err(err) = sync.forget_plays().await {
            eprintln!("synchro : {err}");
        }
    });
    Ok(())
}

#[tauri::command]
pub fn search_library(s: State<'_, AppState>, query: String) -> R<Vec<Track>> {
    s.lib.search_tracks(&query, 60).map_err(e)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Shortcuts {
    pub items: Vec<PlayContext>,
}

/// Raccourcis de l'accueil : ce qu'on écoute en ce moment, complété par les favoris et les playlists.
#[tauri::command]
pub fn home_shortcuts(s: State<'_, AppState>) -> R<Shortcuts> {
    let now = unison_core::session_logic::system_now();
    let rows = s.lib.contexts(60).map_err(e)?;
    let mut cold: Vec<PlayContext> = vec![];
    if !s.lib.favorites().map_err(e)?.is_empty() {
        cold.push(PlayContext { key: "fav".into(), kind: frecency::kind::FAVORITES.into(), title: "Favoris".into(), subtitle: String::new(), thumbnail: String::new() });
    }
    for p in s.lib.playlists().map_err(e)? {
        cold.push(PlayContext { key: format!("p:{}", p.pid), kind: frecency::kind::PLAYLIST.into(), title: p.name, subtitle: format!("{} titres", p.count), thumbnail: p.cover.unwrap_or_default() });
    }
    for sv in s.lib.saved().map_err(e)? {
        cold.push(PlayContext { key: format!("c:{}", sv.browse_id), kind: if sv.is_album { frecency::kind::ALBUM } else { frecency::kind::YT_PLAYLIST }.into(), title: sv.title, subtitle: sv.subtitle, thumbnail: sv.thumbnail });
    }
    let live_keys: std::collections::HashSet<String> = cold.iter().map(|c| c.key.clone()).collect();
    let rows: Vec<_> = rows
        .into_iter()
        .filter(|r| matches!(r.ctx.kind.as_str(), "album" | "ytplaylist" | "artist") || live_keys.contains(&r.ctx.key))
        .collect();
    Ok(Shortcuts { items: frecency::shortcuts(&rows, &cold, now, 7, 2) })
}

#[tauri::command]
pub async fn palette(s: State<'_, AppState>, url: String) -> R<crate::palette::Palette> {
    if let Some(p) = s.palettes.lock().unwrap().get(&url) {
        return Ok(p.clone());
    }
    if !url.starts_with("https://") {
        return Err("adresse invalide".into());
    }
    let bytes = s.ctl.yt.http().get(&url).send().await.map_err(e)?.error_for_status().map_err(e)?.bytes().await.map_err(e)?;
    if bytes.len() > 6 * 1024 * 1024 {
        return Err("image trop grande".into());
    }
    let p = crate::palette::from_bytes(&bytes).ok_or("image illisible")?;
    let mut c = s.palettes.lock().unwrap();
    if c.len() > 200 {
        c.clear();
    }
    c.insert(url, p.clone());
    Ok(p)
}

// ---- ensemble ----

#[tauri::command]
pub async fn together_host(s: State<'_, AppState>) -> R<String> {
    unison_session::host_start(&s.ctl).await.map(|i| i.to_uri())
}

#[tauri::command]
pub async fn together_join(s: State<'_, AppState>, uri: String) -> R<()> {
    unison_session::join(&s.ctl, &uri).await
}

#[tauri::command]
pub fn together_leave(s: State<'_, AppState>) {
    unison_session::leave(&s.ctl);
}

#[tauri::command]
pub fn together_status(s: State<'_, AppState>) -> unison_session::TogetherStatus {
    unison_session::together_status(&s.ctl)
}

// ---- wrapped ----

#[tauri::command]
pub fn wrapped_events(s: State<'_, AppState>) -> R<Vec<WrappedPlay>> {
    s.lib.play_events().map_err(e)
}

// ---- blind test ----

#[tauri::command]
pub fn blind_start(s: State<'_, AppState>) -> R<()> {
    s.ctl.blind_start()
}

#[tauri::command]
pub fn blind_clip(s: State<'_, AppState>, track: Track, offset_ms: i64) -> R<String> {
    s.ctl.blind_clip(track, offset_ms)
}

#[tauri::command]
pub fn blind_end(s: State<'_, AppState>) {
    s.ctl.blind_end();
}

// ---- téléchargements ----

#[tauri::command]
pub fn download_tracks(app: tauri::AppHandle, s: State<'_, AppState>, tracks: Vec<Track>) {
    // Un fichier de l'ordinateur est déjà disponible hors ligne.
    for t in tracks.into_iter().filter(|t| !t.id.starts_with(unison_library::local::PREFIX)) {
        s.downloads.enqueue(app.clone(), s.lib.clone(), s.ctl.resolver.clone(), (s.ctl.saavn.clone(), s.ctl.saavn_kbps()), s.ctl.yt.clone(), s.ctl.yt.http().clone(), t);
    }
}

#[tauri::command]
pub fn downloads(s: State<'_, AppState>) -> R<Vec<Download>> {
    s.lib.downloads().map_err(e)
}

#[tauri::command]
pub fn delete_download(s: State<'_, AppState>, id: String) -> R<()> {
    s.downloads.remove(&id);
    s.lib.delete_download(&id).map_err(e)
}

// ---- import ----

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ImportReport {
    pub total: usize,
    pub found: usize,
    pub missing: Vec<String>,
}

/// Importe un CSV : chaque ligne est cherchée sur YouTube Music, puis ajoutée aux favoris ou à une playlist.
#[tauri::command]
pub async fn import_csv(s: State<'_, AppState>, text: String, playlist: Option<String>) -> R<ImportReport> {
    use unison_core::csv_import::{parse, score};
    let entries = parse(&text);
    let total = entries.len();
    if total == 0 {
        return Err("Aucun titre trouvé dans ce fichier".into());
    }
    let sem = std::sync::Arc::new(tokio::sync::Semaphore::new(3));
    let mut jobs = vec![];
    for en in entries.iter().cloned() {
        let (yt, sem) = (s.ctl.yt.clone(), sem.clone());
        jobs.push(tokio::spawn(async move {
            let _p = sem.acquire().await;
            let hits = yt.search(&format!("{} {}", en.title, en.artist), SearchFilter::Songs).await.ok()?;
            hits.into_iter()
                .filter_map(|i| if let YtItem::Song(t) = i { Some(t) } else { None })
                .map(|t| (score(&en, &t.title, &t.artist), t))
                .filter(|(sc, _)| *sc >= 60)
                .max_by_key(|(sc, _)| *sc)
                .map(|(_, t)| t)
        }));
    }
    let mut found: Vec<Track> = vec![];
    let mut missing = vec![];
    for (job, en) in jobs.into_iter().zip(entries.iter()) {
        match job.await.ok().flatten() {
            Some(t) => found.push(t),
            None => missing.push(format!("{} — {}", en.title, en.artist)),
        }
    }
    match playlist.filter(|n| !n.trim().is_empty()) {
        Some(name) => {
            let pid = s.lib.create_playlist(&name).map_err(e)?;
            s.lib.append_to_playlist(pid, &found).map_err(e)?;
        }
        None => s.lib.add_favorites(&found).map_err(e)?,
    }
    Ok(ImportReport { total, found: found.len(), missing })
}

#[tauri::command]
pub fn set_discord(s: State<'_, AppState>, enabled: bool) -> Settings {
    let out = s.settings.update(|c| c.discord_enabled = enabled);
    s.presence.configure(out.discord_enabled);
    out
}

// ---- accueil personnalisé ----

#[derive(Serialize, Clone, Default)]
#[serde(rename_all = "camelCase")]
pub struct Personal {
    pub for_you: Vec<Track>,
    pub discover: Vec<Track>,
    pub similar_artists: Vec<YtItem>,
    pub most_played: Vec<Track>,
}

/// « Pour toi » et « À découvrir » : titres proches de ce qu'on écoute en ce moment (chaleur de l'historique),
/// sans ce qu'on connaît déjà. Mis en cache dix minutes.
#[tauri::command]
pub async fn home_personal(s: State<'_, AppState>) -> R<Personal> {
    if let Some((at, p)) = s.personal.lock().unwrap().as_ref() {
        if at.elapsed() < std::time::Duration::from_secs(600) {
            return Ok(p.clone());
        }
    }
    let now = unison_core::session_logic::system_now();
    let mut hist = s.lib.history(200).map_err(e)?;
    hist.sort_by(|a, b| frecency::at(b.heat, b.heat_at, now).partial_cmp(&frecency::at(a.heat, a.heat_at, now)).unwrap_or(std::cmp::Ordering::Equal));
    let hot: Vec<Track> = hist.iter().filter(|h| h.ctx.as_deref() != Some(frecency::RADIO)).map(|h| h.track.clone()).take(4).collect();
    let mut p = Personal { most_played: s.lib.most_played(20).map_err(e)?, ..Default::default() };
    if hot.is_empty() {
        return Ok(p);
    }
    let mut known: std::collections::HashSet<String> = hist.iter().map(|h| h.track.id.clone()).collect();
    known.extend(s.lib.favorite_ids().map_err(e)?);
    let yt = &s.ctl.yt;
    let (a, b, rel) = tokio::join!(
        yt.radio(&hot[0].id),
        async { match hot.get(1) { Some(t) => yt.radio(&t.id).await.ok(), None => None } },
        yt.related(&hot[0].id)
    );
    let mut seen = known.clone();
    for t in a.unwrap_or_default().into_iter().chain(b.unwrap_or_default()) {
        if seen.insert(t.id.clone()) && p.for_you.len() < 24 {
            p.for_you.push(t);
        }
    }
    for sec in rel.unwrap_or_default() {
        for it in sec.items {
            match it {
                YtItem::Song(t) => {
                    if seen.insert(t.id.clone()) && p.discover.len() < 24 {
                        p.discover.push(t);
                    }
                }
                YtItem::Artist { .. } if p.similar_artists.len() < 14 => p.similar_artists.push(it),
                _ => {}
            }
        }
    }
    *s.personal.lock().unwrap() = Some((std::time::Instant::now(), p.clone()));
    Ok(p)
}

#[tauri::command]
pub fn set_tray_and_cookies(s: State<'_, AppState>, tray: bool, browser: String) -> Settings {
    s.ctl.resolver.set_cookies_browser(Some(browser.clone()));
    s.settings.update(|c| {
        c.tray = tray;
        c.yt_cookies_browser = browser;
    })
}

// ---- sources importées ----

#[tauri::command]
pub fn set_prefer_saavn(s: State<'_, AppState>, enabled: bool) -> Settings {
    let out = s.settings.update(|c| c.prefer_saavn = enabled);
    s.ctl.set_saavn(out.prefer_saavn, out.data_saver);
    out
}

#[tauri::command]
pub fn sources(s: State<'_, AppState>) -> Vec<crate::settings::SourceCfg> {
    s.settings.get().sources
}

#[tauri::command]
pub async fn add_source(s: State<'_, AppState>, url: String) -> R<crate::settings::SourceCfg> {
    let base = unison_net::addon::check_base(&url)?;
    let m = unison_net::addon::AddonClient::new(s.ctl.yt.http().clone()).manifest(&base).await?;
    if m.id == saavn::ID {
        return Err("JioSaavn est déjà intégré à Unison".into());
    }
    let cfg = crate::settings::SourceCfg { id: m.id, name: m.name, base };
    s.settings.update(|c| {
        c.sources.retain(|x| x.id != cfg.id);
        c.sources.push(cfg.clone());
    });
    Ok(cfg)
}

#[tauri::command]
pub fn remove_source(s: State<'_, AppState>, id: String) {
    s.settings.update(|c| c.sources.retain(|x| x.id != id));
}

#[tauri::command]
pub async fn search_source(s: State<'_, AppState>, id: String, query: String) -> R<Vec<Track>> {
    if id == saavn::ID {
        return s.ctl.saavn.search(&query).await;
    }
    let cfg = s.settings.get().sources.into_iter().find(|c| c.id == id).ok_or("Source inconnue")?;
    unison_net::addon::AddonClient::new(s.ctl.yt.http().clone()).search(&cfg.base, &cfg.id, &query).await
}
