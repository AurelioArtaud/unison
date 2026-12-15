use crate::direct::Direct;
use crate::innertube::{NetError, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::Arc;
use tokio::sync::Mutex;

/// Navigateurs dont yt-dlp sait lire les cookies, essayés dans cet ordre pour un titre réservé aux adultes.
const BROWSERS: [&str; 7] = ["firefox", "chrome", "chromium", "brave", "edge", "vivaldi", "opera"];
/// Message rendu quand un navigateur est lu mais que son compte n'a pas vérifié son âge.
pub const AGE_NOT_VERIFIED: &str = "titre réservé aux adultes : le compte YouTube du navigateur n'a pas vérifié son âge";

/// L'erreur de yt-dlp dit-elle que le titre demande un compte connecté dont l'âge est vérifié ?
pub fn is_age_gated(message: &str) -> bool {
    let m = message.to_lowercase();
    m.contains("confirm your age") || m.contains("age-restricted") || m.contains("age restricted") || m.contains(AGE_NOT_VERIFIED)
}

const EXPIRY_MARGIN_MS: i64 = 10 * 60 * 1000;
const DEFAULT_LIFETIME_MS: i64 = 5 * 60 * 60 * 1000;

#[derive(Debug, Clone)]
pub struct ResolvedStream {
    pub video_id: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub itag: String,
    pub codec: String,
    pub ext: String,
    pub expires_at_ms: i64,
    pub content_length: Option<u64>,
    pub loudness_db: Option<f64>,
}

#[derive(Deserialize)]
struct YtDlpOut {
    url: String,
    #[serde(default)]
    format_id: String,
    #[serde(default)]
    acodec: String,
    #[serde(default)]
    ext: String,
    #[serde(default)]
    filesize: Option<u64>,
    #[serde(default)]
    filesize_approx: Option<f64>,
    #[serde(default)]
    http_headers: HashMap<String, String>,
}

fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis() as i64).unwrap_or(0)
}

pub(crate) fn expiry_of(url: &str) -> i64 {
    url.split(['?', '&'])
        .find_map(|p| p.strip_prefix("expire="))
        .and_then(|v| v.parse::<i64>().ok())
        .map(|s| s * 1000)
        .unwrap_or_else(|| now_ms() + DEFAULT_LIFETIME_MS)
}

#[derive(Clone)]
pub struct Resolver {
    bin: Arc<std::sync::Mutex<String>>,
    /// Tenu pendant que yt-dlp se télécharge : une résolution attend la fin plutôt que d'échouer.
    installing: Arc<Mutex<()>>,
    cookies: Option<String>,
    browser: Arc<std::sync::Mutex<Option<String>>>,
    cache: Arc<Mutex<HashMap<String, ResolvedStream>>>,
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    direct: Arc<Direct>,
    /// Titres dont l'adresse n'a pas pu être lue : pour eux, on laisse faire yt-dlp. Une seconde demande directe
    /// est refusée de la même façon.
    distrusted: Arc<Mutex<HashSet<String>>>,
    /// Navigateur dont les cookies ont déjà ouvert un titre réservé aux adultes.
    working_browser: Arc<std::sync::Mutex<Option<String>>>,
    /// Aucun navigateur installé ne donne accès à ces titres : inutile de réessayer à chaque fois.
    no_browser: Arc<std::sync::Mutex<bool>>,
}

impl Resolver {
    pub fn new(bin: impl Into<String>) -> Self {
        Self {
            bin: Arc::new(std::sync::Mutex::new(bin.into())),
            installing: Default::default(),
            cookies: None,
            browser: Default::default(),
            cache: Default::default(),
            locks: Default::default(),
            direct: Arc::new(Direct::new(None)),
            distrusted: Default::default(),
            working_browser: Default::default(),
            no_browser: Default::default(),
        }
    }

    /// Un autre serveur que YouTube pour la recherche directe (tests).
    pub fn with_player_server(mut self, base: &str) -> Self {
        self.direct = Arc::new(Direct::new(Some(base)));
        self
    }

    /// Utilise ce yt-dlp à partir de maintenant.
    pub fn set_bin(&self, bin: impl Into<String>) {
        *self.bin.lock().unwrap() = bin.into();
    }

    /// À tenir pendant qu'on prépare yt-dlp : les résolutions en cours l'attendent.
    pub fn installing(&self) -> Arc<Mutex<()>> {
        self.installing.clone()
    }

    pub fn with_cookies_file(mut self, path: Option<String>) -> Self {
        self.cookies = path;
        self
    }

    /// Navigateur dont yt-dlp peut lire les cookies, utilisé seulement pour les titres réservés aux adultes.
    pub fn set_cookies_browser(&self, name: Option<String>) {
        *self.browser.lock().unwrap() = name.filter(|n| !n.trim().is_empty());
        *self.no_browser.lock().unwrap() = false;
    }

    /// L'adresse directe s'est révélée refusée (ex. 403) : on ne la retentera plus pour ce titre.
    pub async fn invalidate(&self, video_id: &str) {
        self.cache.lock().await.remove(video_id);
        self.distrusted.lock().await.insert(video_id.to_string());
    }

    /// La lecture a échoué pour une raison quelconque (coupure réseau, décodage, etc.) : on redemandera une
    /// adresse, mais sans se priver de la voie directe pour autant, elle n'y est pour rien.
    pub async fn forget(&self, video_id: &str) {
        self.cache.lock().await.remove(video_id);
    }

    pub async fn resolve(&self, video_id: &str) -> Result<ResolvedStream> {
        if let Some(s) = self.cached(video_id).await {
            return Ok(s);
        }
        let lock = self.locks.lock().await.entry(video_id.to_string()).or_default().clone();
        let _g = lock.lock().await;
        if let Some(s) = self.cached(video_id).await {
            return Ok(s);
        }
        let direct = if self.distrusted.lock().await.contains(video_id) { None } else { self.direct.lookup(video_id).await };
        let s = match match direct {
            Some(s) => Ok(s),
            None => self.extract(video_id, None).await,
        } {
            Ok(s) => s,
            Err(e) if is_age_gated(&e.to_string()) => self.extract_signed_in(video_id, e).await?,
            Err(e) => return Err(e),
        };
        let mut c = self.cache.lock().await;
        c.insert(video_id.to_string(), s.clone());
        if c.len() > 64 {
            let t = now_ms();
            c.retain(|_, v| v.expires_at_ms > t);
        }
        Ok(s)
    }

    /// Titre réservé aux adultes : YouTube ne le donne qu'à un compte connecté dont l'âge est vérifié. On lit donc les
    /// cookies du navigateur choisi dans les réglages, ou à défaut ceux du premier navigateur installé qui marche
    /// (retenu pour les titres suivants). `first` est l'erreur d'origine, rendue si rien ne marche.
    async fn extract_signed_in(&self, video_id: &str, first: NetError) -> Result<ResolvedStream> {
        let chosen = self.browser.lock().unwrap().clone();
        let known = self.working_browser.lock().unwrap().clone();
        let mut tried = vec![];
        let candidates: Vec<String> = match (chosen, known) {
            (Some(b), _) => vec![b],
            (None, Some(b)) => vec![b],
            (None, None) if *self.no_browser.lock().unwrap() => vec![],
            (None, None) => BROWSERS.iter().map(|b| b.to_string()).collect(),
        };
        for b in candidates {
            match self.extract(video_id, Some(b.clone())).await {
                Ok(s) => {
                    *self.working_browser.lock().unwrap() = Some(b);
                    return Ok(s);
                }
                Err(e) => tried.push(e),
            }
        }
        // Un navigateur lu mais pas d'accès au titre : le compte n'a pas vérifié son âge.
        let signed_in = tried.iter().any(|e| e.to_string().contains("age-restricted"));
        if self.browser.lock().unwrap().is_none() && self.working_browser.lock().unwrap().is_none() {
            *self.no_browser.lock().unwrap() = true;
        }
        Err(if signed_in { NetError::Other(AGE_NOT_VERIFIED.into()) } else { first })
    }

    async fn cached(&self, id: &str) -> Option<ResolvedStream> {
        self.cache.lock().await.get(id).filter(|s| s.expires_at_ms - now_ms() > EXPIRY_MARGIN_MS).cloned()
    }

    async fn extract(&self, video_id: &str, browser: Option<String>) -> Result<ResolvedStream> {
        let _ready = self.installing.lock().await;
        let bin = self.bin.lock().unwrap().clone();
        let mut cmd = tokio::process::Command::new(bin);
        cmd.args(["-J", "--no-playlist", "--no-warnings", "--no-cache-dir", "-f", "140/bestaudio[ext=m4a]/bestaudio[acodec^=mp4a]"]);
        if let Some(b) = &browser {
            cmd.args(["--cookies-from-browser", b]);
        }
        if let Some(c) = &self.cookies {
            cmd.args(["--cookies", c]);
        }
        cmd.arg(format!("https://music.youtube.com/watch?v={video_id}"));
        cmd.kill_on_drop(true);
        // Sans ça, Windows ouvre une fenêtre de console à chaque titre (CREATE_NO_WINDOW).
        #[cfg(windows)]
        cmd.creation_flags(0x0800_0000);
        let out = tokio::time::timeout(std::time::Duration::from_secs(45), cmd.output())
            .await
            .map_err(|_| NetError::Other("yt-dlp : délai dépassé".into()))?
            .map_err(|e| NetError::Other(format!("yt-dlp introuvable ({e})")))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr);
            let line = err.lines().rev().find(|l| l.contains("ERROR")).unwrap_or("échec");
            return Err(NetError::Other(format!("yt-dlp : {line}")));
        }
        let o: YtDlpOut = serde_json::from_slice(&out.stdout)?;
        Ok(ResolvedStream {
            video_id: video_id.into(),
            expires_at_ms: expiry_of(&o.url),
            content_length: o.filesize.or(o.filesize_approx.map(|f| f as u64)),
            headers: o.http_headers.into_iter().collect(),
            url: o.url,
            itag: o.format_id,
            codec: o.acodec,
            ext: o.ext,
            loudness_db: None,
        })
    }
}
