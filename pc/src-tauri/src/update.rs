//! Commandes de mise à jour. L'AppImage se remplace elle-même, et sous Windows l'installateur de la nouvelle version
//! s'exécute puis relance Unison ; un paquet (deb, rpm, Arch) est géré par le système, on renvoie alors vers la page
//! de la release.
use serde::Serialize;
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
#[cfg(not(windows))]
fn appimage() -> Option<std::path::PathBuf> {
    std::env::var_os("APPIMAGE").map(std::path::PathBuf::from).filter(|p| p.is_file())
}

/// Vrai si Unison peut se mettre à jour tout seul : lancé depuis une AppImage, ou sous Windows installé par
/// l'installateur (qui laisse `uninstall.exe` à côté du programme ; une copie isolée de l'exécutable ne l'a pas).
fn self_updating() -> bool {
    #[cfg(windows)]
    return std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("uninstall.exe").is_file())).unwrap_or(false);
    #[cfg(not(windows))]
    appimage().is_some()
}

/// Version plus récente que celle-ci, ou `None` si Unison est à jour.
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Result<Option<Available>, String> {
    let current = app.package_info().version.to_string();
    Ok(update::latest().await?.filter(|r| update::is_newer(&r.version, &current)).map(|r| Available {
        installable: r.installer().is_some() && self_updating(),
        version: r.version,
        notes: r.notes,
        page: r.page,
    }))
}

static INSTALLING: AtomicBool = AtomicBool::new(false);

/// Télécharge la dernière version, remplace l'AppImage (ou lance l'installateur Windows) et relance Unison.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    if INSTALLING.swap(true, Ordering::SeqCst) {
        return Err("Mise à jour déjà en cours".into());
    }
    let result = async {
        if !self_updating() {
            return Err("Cette installation ne peut pas se mettre à jour toute seule".to_string());
        }
        let current = app.package_info().version.to_string();
        let release = update::latest().await?.filter(|r| update::is_newer(&r.version, &current)).ok_or("Unison est déjà à jour")?;
        let asset = release.installer().ok_or("Cette version n'a pas de paquet pour cet ordinateur")?;
        #[cfg(windows)]
        let target = {
            let dir = std::env::temp_dir().join("unison-update");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Écriture impossible : {e}"))?;
            dir.join(format!("Unison_{}_x64-setup.exe", release.version))
        };
        #[cfg(not(windows))]
        let target = appimage().ok_or("Cette installation ne peut pas se mettre à jour toute seule")?;
        let events = app.clone();
        update::replace_with(asset, &target, move |p| {
            let _ = events.emit("update-progress", p);
        })
        .await?;
        Ok::<_, String>(target)
    }
    .await;
    INSTALLING.store(false, Ordering::SeqCst);
    let target = result?;
    #[cfg(windows)]
    {
        // Mode passif (/P : une barre de progression, aucune question), mise à jour de l'installation existante
        // (/UPDATE), puis l'installateur relance Unison (/R). Unison se ferme tout de suite pour que ses fichiers
        // puissent être remplacés.
        std::process::Command::new(&target).args(["/P", "/R", "/UPDATE"]).spawn().map_err(|e| format!("Installateur impossible à lancer : {e}"))?;
        app.exit(0);
        Ok(())
    }
    #[cfg(not(windows))]
    {
        let _ = target;
        app.restart()
    }
}
