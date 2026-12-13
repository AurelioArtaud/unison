use serde::{Deserialize, Serialize};
use std::path::PathBuf;
use std::sync::Mutex;

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub device_id: String,
    pub name: String,
    pub color: i32,
    pub bass: usize,
    pub volume: f32,
    pub yt_dlp: String,
    pub data_saver: bool,
    /// Lire les titres depuis JioSaavn quand il les a.
    pub prefer_saavn: bool,
    pub accent: Option<String>,
    pub discord_enabled: bool,
    pub tray: bool,
    pub sources: Vec<SourceCfg>,
    pub yt_cookies_browser: String,
}

impl Default for Settings {
    fn default() -> Self {
        use rand::Rng;
        let mut r = rand::rng();
        let id: String = (0..16).map(|_| char::from(b"0123456789abcdef"[r.random_range(0..16)])).collect();
        let name = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "Moi".into());
        Self { device_id: id, name, color: 0xFF8B5CF6u32 as i32, bass: 0, volume: 1.0, yt_dlp: "yt-dlp".into(), data_saver: false, prefer_saavn: false, accent: None, discord_enabled: false, tray: true, sources: vec![], yt_cookies_browser: String::new() }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct SourceCfg {
    pub id: String,
    pub name: String,
    pub base: String,
}

pub struct Store {
    path: PathBuf,
    cur: Mutex<Settings>,
}

impl Store {
    pub fn load(path: PathBuf) -> Self {
        let cur = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        let s = Self { path, cur: Mutex::new(cur) };
        s.save();
        s
    }

    pub fn get(&self) -> Settings {
        self.cur.lock().unwrap().clone()
    }

    pub fn update(&self, f: impl FnOnce(&mut Settings)) -> Settings {
        let mut g = self.cur.lock().unwrap();
        f(&mut g);
        let out = g.clone();
        drop(g);
        self.save();
        out
    }

    fn save(&self) {
        if let Some(p) = self.path.parent() {
            let _ = std::fs::create_dir_all(p);
        }
        let tmp = self.path.with_extension("tmp");
        if let Ok(t) = serde_json::to_string_pretty(&*self.cur.lock().unwrap()) {
            if std::fs::write(&tmp, t).is_ok() {
                let _ = std::fs::rename(tmp, &self.path);
            }
        }
    }
}
