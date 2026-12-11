//! JioSaavn, source intégrée. La recherche passe par l'API publique Rhythmax ; chaque titre porte une adresse de
//! flux chiffrée (DES-ECB, clé publique du lecteur officiel) qui donne le fichier AAC chez saavncdn.com.
//! Même comportement et mêmes identifiants de titres (`src:saavn::jeton`) que l'app Android.
use crate::addon::{self, StreamInfo};
use crate::matcher;
use base64::Engine as _;
use des::Des;
use des::cipher::{BlockDecrypt, KeyInit, generic_array::GenericArray};
use serde_json::Value;
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use unison_core::model::Track;

/// Identifiant de la source, réservé : une source importée ne peut pas le prendre.
pub const ID: &str = "saavn";
pub const NAME: &str = "JioSaavn";
const API_BASE: &str = "https://rthmx.vercel.app/api";
const KEY: &[u8; 8] = b"38346591";
const MAX_QUERY: usize = 200;
const MAX_KNOWN: usize = 500;
const MAX_BYTES: usize = 2 * 1024 * 1024;

pub const BEST_KBPS: u32 = 320;
/// Plafond de l'économie de données.
pub const LOW_KBPS: u32 = 96;

#[derive(Debug, Clone)]
pub struct Row {
    pub token: String,
    pub track: Track,
    pub encrypted_url: String,
}

fn valid_token(t: &str) -> bool {
    !t.is_empty() && t.len() <= 64 && t.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_' || b == b'-')
}

fn clean(s: &str) -> String {
    s.chars().filter(|c| !c.is_control()).take(300).collect::<String>().trim().to_string()
}

fn row_of(o: &Value) -> Option<Row> {
    let text = |v: &Value, k: &str| v.get(k).and_then(Value::as_str).map(String::from);
    let token = text(o, "token")
        .or_else(|| text(o, "perma_url").and_then(|u| u.rsplit('/').next().map(String::from)))
        .filter(|t| valid_token(t))?;
    let title = clean(&text(o, "title")?);
    if title.is_empty() {
        return None;
    }
    let more = o.get("more_info")?;
    let encrypted_url = text(more, "encrypted_media_url").filter(|e| !e.trim().is_empty())?;
    let seconds: i64 = text(more, "duration").and_then(|d| d.parse().ok()).unwrap_or(0);
    let artists = more
        .pointer("/artists/primary")
        .and_then(Value::as_array)
        .map(|a| a.iter().take(4).filter_map(|x| text(x, "name")).map(|n| clean(&n)).filter(|n| !n.is_empty()).collect::<Vec<_>>().join(", "))
        .filter(|s| !s.is_empty())
        .unwrap_or_else(|| clean(text(o, "subtitle").unwrap_or_default().split(" - ").next().unwrap_or("")));
    let cover = text(o, "image")
        .filter(|u| u.starts_with("https://") && u.len() <= 2048)
        .map(|u| u.replace("150x150", "500x500"))
        .unwrap_or_default();
    let track = Track {
        id: addon::make_id(ID, &token),
        title,
        artist: artists,
        album: clean(&text(more, "album").unwrap_or_default()),
        cover,
        duration_ms: seconds.clamp(0, 24 * 3_600) * 1000,
        explicit: o.get("isExplicit").and_then(Value::as_bool).unwrap_or(false),
    };
    Some(Row { token, track, encrypted_url })
}

pub fn parse_search(text: &str) -> Result<Vec<Row>, String> {
    let o: Value = serde_json::from_str(text).map_err(|_| "Réponse de JioSaavn illisible".to_string())?;
    let results = o.get("results").and_then(Value::as_array).ok_or("Réponse de JioSaavn sans résultats")?;
    let mut seen = std::collections::HashSet::new();
    Ok(results.iter().filter_map(row_of).filter(|r| seen.insert(r.token.clone())).take(addon::MAX_TRACKS).collect())
}

/// Déchiffre l'adresse du flux ; `None` si la donnée est illisible.
pub fn decrypt(encrypted: &str) -> Option<String> {
    let mut data = base64::engine::general_purpose::STANDARD.decode(encrypted.trim()).ok()?;
    if data.is_empty() || data.len() % 8 != 0 {
        return None;
    }
    let des = Des::new(GenericArray::from_slice(KEY));
    for block in data.chunks_exact_mut(8) {
        des.decrypt_block(GenericArray::from_mut_slice(block));
    }
    // Bourrage PKCS5 : les n derniers octets valent n.
    let pad = *data.last()? as usize;
    if !(1..=8).contains(&pad) || !data[data.len() - pad..].iter().all(|&b| b as usize == pad) {
        return None;
    }
    data.truncate(data.len() - pad);
    String::from_utf8(data).ok().map(|s| s.trim().to_string())
}

/// Le débit se choisit par le suffixe du nom de fichier : « …_96.mp4 » → « …_320.mp4 ».
pub fn with_quality(url: &str, kbps: u32) -> String {
    for q in [12, 48, 96, 160, 320] {
        let suffix = format!("_{q}.mp4");
        if url.contains(&suffix) {
            return url.replace(&suffix, &format!("_{kbps}.mp4"));
        }
    }
    url.to_string()
}

#[derive(Clone)]
pub struct Saavn {
    http: reqwest::Client,
    /// Adresses chiffrées déjà vues, par jeton : évite un aller-retour quand on lit juste après la recherche.
    known: Arc<Mutex<HashMap<String, String>>>,
}

impl Saavn {
    pub fn new(http: reqwest::Client) -> Self {
        Self { http, known: Default::default() }
    }

    async fn get(&self, url: String) -> Result<String, String> {
        let r = self.http.get(url).timeout(std::time::Duration::from_secs(12)).send().await.map_err(|e| e.to_string())?;
        if !r.status().is_success() {
            return Err(format!("JioSaavn a répondu {}", r.status()));
        }
        if r.content_length().is_some_and(|l| l > MAX_BYTES as u64) {
            return Err("Réponse trop volumineuse".into());
        }
        // Lu morceau par morceau : une réponse sans Content-Length ne peut pas dépasser la limite en mémoire.
        let mut r = r;
        let mut b = Vec::new();
        while let Some(chunk) = r.chunk().await.map_err(|e| e.to_string())? {
            if b.len() + chunk.len() > MAX_BYTES {
                return Err("Réponse trop volumineuse".into());
            }
            b.extend_from_slice(&chunk);
        }
        String::from_utf8(b).map_err(|_| "Réponse illisible".into())
    }

    fn remember(&self, token: &str, encrypted: &str) {
        let mut k = self.known.lock().unwrap();
        if k.len() >= MAX_KNOWN {
            k.clear();
        }
        k.insert(token.to_string(), encrypted.to_string());
    }

    pub async fn search(&self, query: &str) -> Result<Vec<Track>, String> {
        let q: String = query.trim().chars().take(MAX_QUERY).collect();
        if q.is_empty() {
            return Ok(vec![]);
        }
        let rows = parse_search(&self.get(format!("{API_BASE}/songs?q={}", urlencoding::encode(&q))).await?)?;
        Ok(rows
            .into_iter()
            .map(|r| {
                self.remember(&r.token, &r.encrypted_url);
                r.track
            })
            .collect())
    }

    /// Flux du même enregistrement que `t` (un titre d'une autre source), si JioSaavn l'a.
    pub async fn find(&self, t: &Track, kbps: u32) -> Option<StreamInfo> {
        for q in matcher::queries(t) {
            if let Some(hit) = matcher::best(t, self.search(&q).await.ok()?) {
                return self.stream(addon::split_id(&hit.id)?.1, kbps).await.ok();
            }
        }
        None
    }

    pub async fn stream(&self, token: &str, kbps: u32) -> Result<StreamInfo, String> {
        if !valid_token(token) {
            return Err("Titre JioSaavn invalide".into());
        }
        let known = self.known.lock().unwrap().get(token).cloned();
        let encrypted = match known {
            Some(e) => e,
            None => {
                let text = self.get(format!("{API_BASE}/song?token={token}")).await?;
                let row = serde_json::from_str::<Value>(&text).ok().as_ref().and_then(row_of).ok_or("Titre absent de JioSaavn")?;
                self.remember(token, &row.encrypted_url);
                row.encrypted_url
            }
        };
        let url = decrypt(&encrypted).ok_or("Flux JioSaavn illisible")?;
        let url = addon::check_stream_url(&with_quality(&url, kbps)).ok_or("Adresse de flux refusée")?;
        Ok(StreamInfo { url, headers: vec![], codec: "aac".into() })
    }
}
