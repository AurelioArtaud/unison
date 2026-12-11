//! Téléchargements hors ligne : le flux audio est enregistré tel quel (m4a), lu en priorité par le lecteur.
use serde::Serialize;
use std::path::PathBuf;
use std::sync::Arc;
use tauri::{AppHandle, Emitter};
use tokio::io::AsyncWriteExt;
use tokio::sync::Semaphore;
use unison_core::model::Track;
use unison_library::{download_state as ds, Library};
use unison_net::resolve::Resolver;
use unison_net::innertube::InnerTube;
use unison_net::saavn::{self, Saavn};

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Progress {
    pub id: String,
    pub state: i64,
    pub bytes: i64,
    pub total: i64,
}

pub struct Manager {
    pub dir: PathBuf,
    sem: Arc<Semaphore>,
}

impl Manager {
    pub fn new(dir: PathBuf) -> Self {
        let _ = std::fs::create_dir_all(&dir);
        Self { dir, sem: Arc::new(Semaphore::new(2)) }
    }

    pub fn path(&self, id: &str) -> PathBuf {
        self.dir.join(format!("{id}.m4a"))
    }

    pub fn remove(&self, id: &str) {
        let _ = std::fs::remove_file(self.path(id));
        let _ = std::fs::remove_file(self.dir.join(format!("{id}.part")));
    }

    pub fn enqueue(&self, app: AppHandle, lib: Arc<Library>, resolver: Resolver, (saavn, kbps): (Saavn, u32), yt: InnerTube, http: reqwest::Client, track: Track) {
        if self.path(&track.id).exists() {
            let _ = lib.upsert_download(&track, ds::DONE, 0, 0, 140);
            return;
        }
        let _ = lib.upsert_download(&track, ds::QUEUED, 0, 0, 0);
        let (sem, dir) = (self.sem.clone(), self.dir.clone());
        tauri::async_runtime::spawn(async move {
            let _permit = sem.acquire().await;
            let emit = |state: i64, bytes: i64, total: i64| {
                let _ = app.emit("downloads", Progress { id: track.id.clone(), state, bytes, total });
            };
            emit(ds::DOWNLOADING, 0, 0);
            let _ = lib.upsert_download(&track, ds::DOWNLOADING, 0, 0, 140);
            let res: Result<(), String> = async {
                let (url, headers, length) = match unison_net::addon::split_id(&track.id) {
                    Some((saavn::ID, token)) => match saavn.stream(token, kbps).await {
                        Ok(s) => (s.url.to_string(), s.headers, None),
                        // Fichier retiré de JioSaavn : on télécharge le même titre depuis YouTube Music, comme à la lecture.
                        Err(_) => {
                            let yt_id = unison_session::youtube_match(&yt, &track).await?;
                            let s = resolver.resolve(&yt_id).await.map_err(|e| e.to_string())?;
                            (s.url, s.headers.into_iter().collect(), s.content_length)
                        }
                    },
                    _ => {
                        let s = resolver.resolve(&track.id).await.map_err(|e| e.to_string())?;
                        (s.url, s.headers.into_iter().collect(), s.content_length)
                    }
                };
                let total = length.unwrap_or(0) as i64;
                let part = dir.join(format!("{}.part", track.id));
                let mut file = tokio::fs::File::create(&part).await.map_err(|e| e.to_string())?;
                let mut pos: u64 = 0;
                const CHUNK: u64 = 2 * 1024 * 1024;
                loop {
                    let mut req = http.get(&url).header("Range", format!("bytes={}-{}", pos, pos + CHUNK - 1));
                    for (k, v) in &headers {
                        req = req.header(k.as_str(), v.as_str());
                    }
                    let resp = req.send().await.map_err(|e| e.to_string())?;
                    if resp.status().as_u16() == 416 {
                        break;
                    }
                    if !resp.status().is_success() {
                        return Err(format!("HTTP {}", resp.status()));
                    }
                    let all = resp.content_length_total();
                    let bytes = resp.bytes().await.map_err(|e| e.to_string())?;
                    if bytes.is_empty() {
                        break;
                    }
                    file.write_all(&bytes).await.map_err(|e| e.to_string())?;
                    pos += bytes.len() as u64;
                    emit(ds::DOWNLOADING, pos as i64, total.max(all.unwrap_or(0) as i64));
                    if (total > 0 && pos as i64 >= total) || (bytes.len() as u64) < CHUNK {
                        break;
                    }
                }
                file.flush().await.map_err(|e| e.to_string())?;
                drop(file);
                tokio::fs::rename(&part, dir.join(format!("{}.m4a", track.id))).await.map_err(|e| e.to_string())?;
                Ok(())
            }
            .await;
            match res {
                Ok(()) => {
                    let size = std::fs::metadata(dir.join(format!("{}.m4a", track.id))).map(|m| m.len() as i64).unwrap_or(0);
                    let _ = lib.upsert_download(&track, ds::DONE, size, size, 140);
                    emit(ds::DONE, size, size);
                }
                Err(_) => {
                    let _ = std::fs::remove_file(dir.join(format!("{}.part", track.id)));
                    let _ = lib.upsert_download(&track, ds::FAILED, 0, 0, 140);
                    emit(ds::FAILED, 0, 0);
                }
            }
        });
    }
}

trait TotalLen {
    fn content_length_total(&self) -> Option<u64>;
}

impl TotalLen for reqwest::Response {
    fn content_length_total(&self) -> Option<u64> {
        self.headers().get("content-range").and_then(|v| v.to_str().ok()).and_then(|v| v.rsplit('/').next()).and_then(|v| v.parse().ok())
    }
}
