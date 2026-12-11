//! Commandes de mise à jour. Seule l'AppImage se remplace elle-même ; un paquet (deb, rpm, Arch) est géré par le
//! système, on renvoie alors vers la page de la release.
use serde::Serialize;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use tauri::{AppHandle, Emitter};
use unison_net::update;

#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Available {
    pub version: String,
    pub notes: String,
    pub page: String,
    /// Peut s'installer depuis l'application.
    pub installable: bool,
}

/// Fichier AppImage en cours d'exécution, si c'est ainsi qu'Unison a été lancé.
fn appimage() -> Option<PathBuf> {
    std::env::var_os("APPIMAGE").map(PathBuf::from).filter(|p| p.is_file())
}

/// Version plus récente que celle-ci, ou `None` si Unison est à jour.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    let current = app.package_info().version.to_string();
    Ok(update::latest().await?.filter(|r| update::is_newer(&r.version, &current)).map(|r| Available {
        installable: r.appimage.is_some() && appimage().is_some(),
        version: r.version,
        notes: r.notes,
        page: r.page,
    }))
}

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Télécharge la dernière version, remplace l'AppImage et relance Unison.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("Mise à jour déjà en cours".into());
    }
    let result = async {
        let target = appimage().ok_or("Cette installation ne peut pas se mettre à jour toute seule")?;
        let current = app.package_info().version.to_string();
        let release = update::latest().await?.filter(|r| update::is_newer(&r.version, &current)).ok_or("Unison est déjà à jour")?;
        let asset = release.appimage.ok_or("Cette version n'a pas d'AppImage")?;
        let events = app.clone();
        update::replace_with(&asset, &target, move |p| {
            let _ = events.emit("update-progress", p);
        })
        .await
    }
    .await;
    INSTALLING.store(false, Ordering::SeqCst);
    result?;
    app.restart()
}
