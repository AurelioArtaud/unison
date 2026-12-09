//! Sources « addon » : un serveur HTTP qui répond en JSON à `manifest.json`, `search?q=` et `stream/{id}`.
//! Aucun code distant n'est exécuté ; tout ce qui arrive est borné et traité comme non fiable.
use serde_json::Value;
use std::net::IpAddr;
use unison_core::model::Track;

pub const MAX_TRACKS: usize = 50;
const ALLOWED_HEADERS: [&str; 5] = ["user-agent", "referer", "origin", "accept", "accept-language"];
pub const PREFIX: &str = "src:";

pub fn make_id(config_id: &str, track_id: &str) -> String {
    format!("{PREFIX}{config_id}::{track_id}")
}

pub fn split_id(id: &str) -> Option<(&str, &str)> {
    id.strip_prefix(PREFIX)?.split_once("::")
}

#[derive(Debug, Clone)]
pub struct Manifest {
    pub id: String,
    pub name: String,
    pub version: String,
    pub allow_downloads: bool,
}

fn clean(s: &str, max: usize) -> String {
    s.chars().filter(|c| !c.is_control()).take(max).collect::<String>().trim().to_string()
}

fn str_of<'a>(o: &'a Value, k: &str) -> Option<&'a str> {
    o.get(k).and_then(Value::as_str)
}

fn private_ip(ip: IpAddr) -> bool {
    match ip {
        IpAddr::V4(v) => v.is_private() || v.is_loopback() || v.is_link_local() || v.is_unspecified() || v.is_broadcast() || v.octets()[0] == 100 && (64..128).contains(&v.octets()[1]),
        IpAddr::V6(v) => v.is_loopback() || v.is_unspecified() || (v.segments()[0] & 0xfe00) == 0xfc00 || (v.segments()[0] & 0xffc0) == 0xfe80,
    }
}

fn private_host(host: &str) -> bool {
    let h = host.trim_matches(['[', ']']);
    if let Ok(ip) = h.parse::<IpAddr>() {
        return private_ip(ip);
    }
    let l = h.to_lowercase();
    l == "localhost" || l.ends_with(".localhost") || l.ends_with(".local") || l.ends_with(".internal")
}

/// Valide l'adresse saisie et la ramène à l'adresse de base (sans `/manifest.json`, requête ni `/` final).
pub fn check_base(input: &str) -> Result<String, String> {
    let mut t = input.trim().to_string();
    if t.is_empty() {
        return Err("Adresse vide".into());
    }
    if t.len() > 300 {
        return Err("Adresse trop longue".into());
    }
    if !t.contains("://") {
        t = format!("https://{t}");
    }
    let u = url::Url::parse(&t).map_err(|_| "Adresse invalide".to_string())?;
    if !u.username().is_empty() || u.password().is_some() {
        return Err("Identifiants interdits dans l'adresse".into());
    }
    if u.scheme() != "https" {
        return Err("La source doit être en HTTPS".into());
    }
    let host = u.host_str().ok_or("Adresse invalide")?;
    if private_host(host) {
        return Err("Adresse locale refusée".into());
    }
    let mut path = u.path().trim_end_matches('/').to_string();
    if let Some(p) = path.strip_suffix("/manifest.json") {
        path = p.to_string();
    }
    let port = u.port().map(|p| format!(":{p}")).unwrap_or_default();
    Ok(format!("https://{host}{port}{path}"))
}

/// Une adresse de flux est acceptable : HTTPS, sans identifiants, hôte public.
pub fn check_stream_url(raw: &str) -> Option<url::Url> {
    if raw.len() > 4096 {
        return None;
    }
    let u = url::Url::parse(raw.trim()).ok()?;
    if u.scheme() != "https" || !u.username().is_empty() || u.password().is_some() || private_host(u.host_str()?) {
        return None;
    }
    Some(u)
}

pub fn parse_manifest(text: &str) -> Result<Manifest, String> {
    let o: Value = serde_json::from_str(text).map_err(|_| "Ce n'est pas un manifest de source (JSON attendu)".to_string())?;
    if o.get("modules").is_some() || o.as_object().is_some_and(|m| m.keys().any(|k| k.starts_with("category:"))) {
        return Err("Index de modules à exécuter : non pris en charge (Unison n'exécute aucun code distant)".into());
    }
    let id = str_of(&o, "id").map(|s| clean(s, 256)).filter(|s| !s.is_empty()).ok_or("Manifest sans identifiant (« id »)")?;
    let resources: Vec<String> = o.get("resources").and_then(Value::as_array).map(|a| a.iter().filter_map(|v| v.as_str().map(str::to_lowercase)).take(16).collect()).unwrap_or_default();
    if !resources.is_empty() && !resources.iter().any(|r| r == "search") {
        return Err("La source ne propose pas la recherche (« search »)".into());
    }
    Ok(Manifest {
        name: clean(str_of(&o, "name").unwrap_or(&id), 80),
        version: clean(str_of(&o, "version").unwrap_or(""), 32),
        allow_downloads: o.get("allowDownloads").and_then(Value::as_bool).unwrap_or(true),
        id,
    })
}

fn valid_track_id(id: &str) -> bool {
    !id.is_empty() && id.len() <= 256 && !id.chars().any(char::is_control) && id != "." && id != ".."
}

pub fn parse_search(text: &str, config_id: &str) -> Result<Vec<Track>, String> {
    let root: Value = serde_json::from_str(text).map_err(|_| "Réponse de recherche illisible".to_string())?;
    let items = root.get("tracks").or_else(|| root.get("results")).and_then(Value::as_array).or_else(|| root.as_array()).ok_or("Réponse de recherche sans liste de titres (« tracks »)")?;
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for o in items {
        let Some(tid) = str_of(o, "id").filter(|i| valid_track_id(i)) else { continue };
        let Some(title) = str_of(o, "title").map(|t| clean(t, 300)).filter(|t| !t.is_empty()) else { continue };
        if !seen.insert(tid.to_string()) {
            continue;
        }
        let artist = match o.get("artist").or_else(|| o.get("artists")) {
            Some(Value::String(s)) => s.clone(),
            Some(Value::Array(a)) => a.iter().take(6).filter_map(|x| x.as_str().map(String::from).or_else(|| str_of(x, "name").map(String::from))).collect::<Vec<_>>().join(", "),
            Some(v @ Value::Object(_)) => str_of(v, "name").unwrap_or("").to_string(),
            _ => String::new(),
        };
        let album = match o.get("album") {
            Some(Value::String(s)) => s.clone(),
            Some(v @ Value::Object(_)) => str_of(v, "title").or_else(|| str_of(v, "name")).unwrap_or("").to_string(),
            _ => String::new(),
        };
        let dur = o.get("durationMs").and_then(Value::as_f64).or_else(|| o.get("duration").and_then(Value::as_f64).map(|d| d * 1000.0)).unwrap_or(0.0) as i64;
        let cover = ["artworkURL", "albumArtworkURL", "artwork", "cover", "thumbnail"]
            .iter()
            .find_map(|k| str_of(o, k).filter(|u| u.starts_with("https://") && u.len() <= 2048))
            .unwrap_or("")
            .to_string();
        out.push(Track {
            id: make_id(config_id, tid),
            title,
            artist: clean(&artist, 300),
            album: clean(&album, 300),
            cover,
            duration_ms: dur.clamp(0, 24 * 3_600_000),
            explicit: o.get("explicit").and_then(Value::as_bool).unwrap_or(false),
        });
        if out.len() >= MAX_TRACKS {
            break;
        }
    }
    Ok(out)
}

#[derive(Debug, Clone)]
pub struct StreamInfo {
    pub url: url::Url,
    pub headers: Vec<(String, String)>,
    pub codec: String,
}

pub fn parse_stream(text: &str) -> Result<StreamInfo, String> {
    let o: Value = serde_json::from_str(text).map_err(|_| "Réponse de flux illisible".to_string())?;
    if let Some(e) = str_of(&o, "error") {
        return Err(clean(e, 120));
    }
    let drm = ["drm", "license", "licenseUrl", "keySystem", "widevine", "encrypted"].iter().any(|k| o.get(*k).is_some_and(|v| v.as_bool().unwrap_or(!v.is_null() && v != &Value::from(0) && v != &Value::from(""))));
    if drm {
        return Err("Flux protégé (DRM) : non pris en charge".into());
    }
    let raw = str_of(&o, "url").or_else(|| str_of(&o, "streamURL")).ok_or("Flux sans adresse")?;
    let kind = str_of(&o, "manifest").or_else(|| str_of(&o, "mediaType")).unwrap_or("").to_lowercase();
    let path = raw.split('?').next().unwrap_or("").to_lowercase();
    if ["hls", "m3u8", "dash", "mpd"].contains(&kind.as_str()) || path.ends_with(".m3u8") || path.ends_with(".mpd") {
        return Err("Flux HLS/DASH : non pris en charge sur Linux".into());
    }
    let url = check_stream_url(raw).ok_or("Adresse de flux refusée")?;
    let headers = o
        .get("headers")
        .and_then(Value::as_object)
        .map(|m| {
            m.iter()
                .take(8)
                .filter_map(|(k, v)| {
                    let v = v.as_str()?;
                    (ALLOWED_HEADERS.contains(&k.to_lowercase().as_str()) && v.len() <= 512 && !v.contains(['\r', '\n'])).then(|| (k.clone(), v.to_string()))
                })
                .collect()
        })
        .unwrap_or_default();
    let codec = ["codec", "fileCodec", "audioCodec", "format"].iter().find_map(|k| str_of(&o, k)).unwrap_or("").to_lowercase();
    Ok(StreamInfo { url, headers, codec })
}

#[derive(Clone)]
pub struct AddonClient {
    http: reqwest::Client,
}

impl AddonClient {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http }
    }

    async fn get(&self, url: &str) -> Result<String, String> {
        let u = url::Url::parse(url).map_err(|e| e.to_string())?;
        // Le nom d'hôte ne doit pas viser le réseau local.
        let host = u.host_str().ok_or("Adresse invalide")?.to_string();
        let port = u.port_or_known_default().unwrap_or(443);
        if host.parse::<IpAddr>().is_err() {
            let addrs = tokio::net::lookup_host((host.as_str(), port)).await.map_err(|e| format!("Hôte introuvable : {e}"))?;
            if addrs.into_iter().any(|a| private_ip(a.ip())) {
                return Err("L'hôte pointe vers une adresse locale : refusé".into());
            }
        }
        let r = self.http.get(url).timeout(std::time::Duration::from_secs(12)).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("La source a répondu {}", r.status()));
        }
        if r.content_length().is_some_and(|l| l > 2 * 1024 * 1024) {
            return Err("Réponse trop volumineuse".into());
        }
        let b = r.bytes().await.map_err(|e| e.to_string())?;
        if b.len() > 2 * 1024 * 1024 {
            return Err("Réponse trop volumineuse".into());
        }
        String::from_utf8(b.to_vec()).map_err(|_| "Réponse illisible".into())
    }

    pub async fn manifest(&self, base: &str) -> Result<Manifest, String> {
        parse_manifest(&self.get(&format!("{base}/manifest.json")).await?)
    }

    pub async fn search(&self, base: &str, config_id: &str, q: &str) -> Result<Vec<Track>, String> {
        parse_search(&self.get(&format!("{base}/search?q={}", urlencoding::encode(q))).await?, config_id)
    }

    pub async fn stream(&self, base: &str, track_id: &str) -> Result<StreamInfo, String> {
        let info = parse_stream(&self.get(&format!("{base}/stream/{}", urlencoding::encode(track_id))).await?)?;
        let host = info.url.host_str().unwrap_or("").to_string();
        if host.parse::<IpAddr>().is_err() {
            let port = info.url.port_or_known_default().unwrap_or(443);
            let addrs = tokio::net::lookup_host((host.as_str(), port)).await.map_err(|e| e.to_string())?;
            if addrs.into_iter().any(|a| private_ip(a.ip())) {
                return Err("Adresse de flux locale : refusé".into());
            }
        }
        Ok(info)
    }
}
