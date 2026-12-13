//! Mises à jour depuis les releases GitHub : recherche de la dernière version et téléchargement vérifié.
use serde_json::Value;
use sha2::{Digest, Sha256};
use std::path::Path;
use tokio::io::AsyncWriteExt;

/// Dépôt commun Android + PC. Une release `vX.Y.Z` contient l'APK et les paquets PC (AppImage, deb, rpm, installateur
/// Windows), avec le même
/// numéro de version des deux côtés.
const REPO: &str = "LuckyTheCookie/unison";
const TAG_PREFIX: &str = "v";
const MAX_BYTES: u64 = 500 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq)]
pub struct Asset {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Release {
    pub version: String,
    pub notes: String,
    /// Page de la release, pour les installations qui ne se remplacent pas toutes seules.
    pub page: String,
    /// AppImage de cette version, seulement si GitHub en donne l'empreinte.
    pub appimage: Option<Asset>,
    /// Installateur Windows (NSIS, `…_x64-setup.exe`) de cette version, seulement si GitHub en donne l'empreinte.
    pub windows: Option<Asset>,
}

impl Release {
    /// Paquet qui met à jour ce système : l'installateur sous Windows, l'AppImage ailleurs.
    pub fn installer(&self) -> Option<&Asset> {
        if cfg!(windows) { self.windows.as_ref() } else { self.appimage.as_ref() }
    }
}

/// « v1.2.3-beta » → [1, 2, 3].
fn numbers(v: &str) -> Vec<u64> {
    v.trim()
        .trim_start_matches(['v', 'V'])
        .split(['-', '+'])
        .next()
        .unwrap_or("")
        .split('.')
        .map(|p| p.chars().take_while(char::is_ascii_digit).collect::<String>().parse().unwrap_or(0))
        .collect()
}

/// Vrai si `candidate` est strictement plus récente que `current`.
pub fn is_newer(candidate: &str, current: &str) -> bool {
    let (a, b) = (numbers(candidate), numbers(current));
    let at = |v: &[u64], i: usize| v.get(i).copied().unwrap_or(0);
    (0..a.len().max(b.len())).map(|i| (at(&a, i), at(&b, i))).find(|(x, y)| x != y).is_some_and(|(x, y)| x > y)
}

/// Release la plus récente qui contient le paquet de ce système (voir [`Release::installer`]), dans la liste renvoyée
/// par GitHub (déjà triée du plus récent au plus ancien). Une release sans paquet PC (correctif Android seul, ou
/// construction PC ratée) est sautée.
pub fn pick_release(text: &str) -> Option<Release> {
    let list: Value = serde_json::from_str(text).ok()?;
    list.as_array()?.iter().filter_map(release_of).find(|r| r.installer().is_some())
}

/// Lit une release ; `None` pour un brouillon, une préversion, un autre tag que `vX.Y.Z` ou une réponse incomplète.
/// Seules les adresses du dépôt officiel sont acceptées.
pub fn parse_release(text: &str) -> Option<Release> {
    release_of(&serde_json::from_str(text).ok()?)
}

fn release_of(o: &Value) -> Option<Release> {
    let flag = |k: &str| o.get(k).and_then(Value::as_bool).unwrap_or(false);
    if flag("draft") || flag("prerelease") {
        return None;
    }
    let str_of = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).unwrap_or("").to_string();
    let version = str_of(o, "tag_name").strip_prefix(TAG_PREFIX)?.to_string();
    if version.is_empty() {
        return None;
    }
    let repo = format!("https://github.com/{REPO}/releases/");
    let page = Some(str_of(o, "html_url")).filter(|u| u.starts_with(&repo))?;
    let asset = |wanted: fn(&str) -> bool| {
        o.get("assets").and_then(Value::as_array).and_then(|assets| {
            assets.iter().find_map(|a| {
                if !wanted(&str_of(a, "name")) {
                    return None;
                }
                let url = Some(str_of(a, "browser_download_url")).filter(|u| u.starts_with(&format!("{repo}download/")))?;
                let digest = str_of(a, "digest");
                let sha256 = digest.strip_prefix("sha256:").filter(|h| h.len() == 64)?.to_lowercase();
                Some(Asset { url, sha256, size: a.get("size").and_then(Value::as_u64).unwrap_or(0) })
            })
        })
    };
    let appimage = asset(|name| name.ends_with(".AppImage") && (name.contains("amd64") || name.contains("x86_64")));
    let windows = asset(|name| name.ends_with("_x64-setup.exe"));
    Some(Release { version, notes: str_of(o, "body").trim().chars().take(4_000).collect(), page, appimage, windows })
}

fn client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().user_agent("Unison-Linux").connect_timeout(std::time::Duration::from_secs(15)).build().map_err(|e| e.to_string())
}

/// Dernière release publiée, ou `None` s'il n'y en a pas encore.
pub async fn latest() -> Result<Option<Release>, String> {
    let r = client()?
        .get(format!("https://api.github.com/repos/{REPO}/releases?per_page=30"))
        .header("Accept", "application/vnd.github+json")
        .timeout(std::time::Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Impossible de joindre GitHub. Vérifie ta connexion.".to_string())?;
    if r.status().as_u16() == 404 {
        return Ok(None);
    }
    if !r.status().is_success() {
        return Err(format!("GitHub a répondu {}", r.status()));
    }
    Ok(pick_release(&r.text().await.map_err(|e| e.to_string())?))
}

/// Télécharge `asset` et remplace `target` par ce fichier, rendu exécutable. `target` n'est touché
/// que si le téléchargement est complet et son empreinte correcte.
pub async fn replace_with(asset: &Asset, target: &Path, progress: impl Fn(f32)) -> Result<(), String> {
    let mut part = target.as_os_str().to_owned();
    part.push(".new");
    let part = std::path::PathBuf::from(part);
    let result = async {
        let mut r = client()?.get(&asset.url).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("Téléchargement refusé ({})", r.status()));
        }
        let total = r.content_length().unwrap_or(asset.size);
        let mut file = tokio::fs::File::create(&part).await.map_err(|e| format!("Écriture impossible : {e}"))?;
        let mut hash = Sha256::new();
        let (mut done, mut shown) = (0u64, 0u64);
        while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
            done += chunk.len() as u64;
            if done > MAX_BYTES {
                return Err("Fichier trop volumineux".into());
            }
            hash.update(&chunk);
            file.write_all(&chunk).await.map_err(|e| format!("Écriture impossible : {e}"))?;
            if total > 0 && done * 100 / total != shown {
                shown = done * 100 / total;
                progress((done as f32 / total as f32).min(1.0));
            }
        }
        file.flush().await.map_err(|e| e.to_string())?;
        drop(file);
        install(&part, target, hash, &asset.sha256).await
    }
    .await;
    if result.is_err() {
        let _ = tokio::fs::remove_file(&part).await;
    }
    result
}

async fn install(part: &Path, target: &Path, hash: Sha256, expected: &str) -> Result<(), String> {
    let actual: String = hash.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if actual != expected {
        return Err("Fichier corrompu (empreinte différente)".into());
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        tokio::fs::set_permissions(part, std::fs::Permissions::from_mode(0o755)).await.map_err(|e| e.to_string())?;
    }
    // Renommer est atomique : l'ancienne version reste intacte tant que la nouvelle n'est pas en place.
    tokio::fs::rename(part, target).await.map_err(|e| format!("Remplacement impossible : {e}"))
}
