//! yt-dlp géré par l'application : s'il n'est pas installé sur l'ordinateur, la dernière version est téléchargée
//! (et vérifiée par son empreinte SHA-256) dans le dossier de données, puis rafraîchie de temps en temps, car YouTube
//! casse régulièrement les anciennes versions.
use crate::update::{Asset, replace_with};
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

const RELEASE: &str = "https://api.github.com/repos/yt-dlp/yt-dlp/releases/latest";
const DOWNLOADS: &str = "https://github.com/yt-dlp/yt-dlp/releases/download/";
/// Au-delà, la copie téléchargée est remplacée par la dernière version.
const REFRESH_AFTER: Duration = Duration::from_secs(7 * 24 * 3600);

/// Nom du fichier à télécharger pour cet ordinateur (version autonome, sans Python), si yt-dlp en publie un.
pub fn asset_name() -> Option<&'static str> {
    match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => Some("yt-dlp.exe"),
        ("linux", "x86_64") => Some("yt-dlp_linux"),
        ("linux", "aarch64") => Some("yt-dlp_linux_aarch64"),
        ("macos", _) => Some("yt-dlp_macos"),
        _ => None,
    }
}

/// Où la copie gérée par l'application est rangée.
pub fn managed_path(dir: &Path) -> PathBuf {
    dir.join(if cfg!(windows) { "yt-dlp.exe" } else { "yt-dlp" })
}

/// Le fichier `asset` dans la réponse de GitHub, seulement s'il vient du dépôt de yt-dlp et donne son empreinte.
pub fn pick_asset(release: &str, name: &str) -> Option<Asset> {
    let o: Value = serde_json::from_str(release).ok()?;
    o.get("assets")?.as_array()?.iter().find_map(|a| {
        if a.get("name")?.as_str()? != name {
            return None;
        }
        let url = a.get("browser_download_url")?.as_str().filter(|u| u.starts_with(DOWNLOADS))?.to_string();
        let sha256 = a.get("digest")?.as_str()?.strip_prefix("sha256:").filter(|h| h.len() == 64)?.to_lowercase();
        Some(Asset { url, sha256, size: a.get("size").and_then(Value::as_u64).unwrap_or(0) })
    })
}

/// `name` se lance-t-il tel quel (installé et dans le PATH) ?
pub async fn runs(name: &str) -> bool {
    let mut cmd = tokio::process::Command::new(name);
    cmd.arg("--version").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    #[cfg(windows)]
    cmd.creation_flags(0x0800_0000);
    matches!(tokio::time::timeout(Duration::from_secs(15), cmd.status()).await, Ok(Ok(s)) if s.success())
}

fn is_fresh(path: &Path) -> bool {
    std::fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age < REFRESH_AFTER)
}

/// Le yt-dlp à utiliser : `configured` s'il se lance, sinon la copie gérée (téléchargée ou rafraîchie au besoin).
pub async fn ensure(configured: &str, dir: &Path) -> Result<String, String> {
    // Un chemin choisi par l'utilisateur, ou un yt-dlp déjà installé, passe avant.
    if configured != "yt-dlp" || runs(configured).await {
        return Ok(configured.into());
    }
    let path = managed_path(dir);
    if path.is_file() && is_fresh(&path) {
        return Ok(path.to_string_lossy().into());
    }
    let name = asset_name().ok_or("yt-dlp n'est pas fourni pour ce système : installe-le à la main")?;
    let download = async {
        let release = reqwest::Client::builder()
            .user_agent("Unison")
            .connect_timeout(Duration::from_secs(15))
            .build()
            .map_err(|e| e.to_string())?
            .get(RELEASE)
            .header("Accept", "application/vnd.github+json")
            .timeout(Duration::from_secs(20))
            .send()
            .await
            .map_err(|_| "GitHub injoignable".to_string())?
            .text()
            .await
            .map_err(|e| e.to_string())?;
        let asset = pick_asset(&release, name).ok_or("yt-dlp : fichier introuvable ou sans empreinte")?;
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        replace_with(&asset, &path, |_| {}).await
    }
    .await;
    match download {
        Ok(()) => Ok(path.to_string_lossy().into()),
        // Hors ligne : une copie plus ancienne vaut mieux que rien.
        Err(_) if path.is_file() => Ok(path.to_string_lossy().into()),
        Err(e) => Err(e),
    }
}
