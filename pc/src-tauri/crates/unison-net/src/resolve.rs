use crate::direct::Direct;
use crate::innertube::{NetError, Result};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
#[cfg(windows)]
use std::os::windows::process::CommandExt;
use std::sync::Arc;
use tokio::sync::Mutex;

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
    bin: String,
    cookies: Option<String>,
    browser: Arc<std::sync::Mutex<Option<String>>>,
    cache: Arc<Mutex<HashMap<String, ResolvedStream>>>,
    locks: Arc<Mutex<HashMap<String, Arc<Mutex<()>>>>>,
    direct: Arc<Direct>,
    /// Titres dont l'adresse n'a pas pu être lue : pour eux, on laisse faire yt-dlp. Une seconde demande directe
    /// est refusée de la même façon.
    distrusted: Arc<Mutex<HashSet<String>>>,
}

impl Resolver {
    pub fn new(bin: impl Into<String>) -> Self {
        Self {
            bin: bin.into(),
            cookies: None,
            browser: Default::default(),
            cache: Default::default(),
            locks: Default::default(),
            direct: Arc::new(Direct::new(None)),
            distrusted: Default::default(),
        }
    }

    /// Un autre serveur que YouTube pour la recherche directe (tests).
    pub fn with_player_server(mut self, base: &str) -> Self {
        self.direct = Arc::new(Direct::new(Some(base)));
        self
    }

    pub fn with_cookies_file(mut self, path: Option<String>) -> Self {
        self.cookies = path;
        self
    }

    /// Navigateur dont yt-dlp peut lire les cookies, utilisé seulement pour les titres réservés aux adultes.
    pub fn set_cookies_browser(&self, name: Option<String>) {
        *self.browser.lock().unwrap() = name.filter(|n| !n.trim().is_empty());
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
            Err(e) => {
                let browser = self.browser.lock().unwrap().clone();
                let gated = {
                    let m = e.to_string().to_lowercase();
                    m.contains("age") || m.contains("sign in") || m.contains("confirm your age")
                };
                match (browser, gated) {
                    (Some(b), true) => self.extract(video_id, Some(b)).await?,
                    _ => return Err(e),
                }
            }
        };
        let mut c = self.cache.lock().await;
        c.insert(video_id.to_string(), s.clone());
        if c.len() > 64 {
            let t = now_ms();
            c.retain(|_, v| v.expires_at_ms > t);
        }
        Ok(s)
    }

    async fn cached(&self, id: &str) -> Option<ResolvedStream> {
        self.cache.lock().await.get(id).filter(|s| s.expires_at_ms - now_ms() > EXPIRY_MARGIN_MS).cloned()
    }

    async fn extract(&self, video_id: &str, browser: Option<String>) -> Result<ResolvedStream> {
        let mut cmd = tokio::process::Command::new(&self.bin);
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
