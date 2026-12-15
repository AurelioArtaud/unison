//! Musique présente sur l'ordinateur : les dossiers choisis sont parcourus, les fichiers lus là où ils sont.
//! Rien n'est copié, modifié ni supprimé. L'index est gardé dans un fichier JSON.
use lofty::file::{AudioFile, FileType, TaggedFileExt};
use lofty::picture::MimeType;
use lofty::tag::Accessor;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::{BTreeSet, HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::UNIX_EPOCH;
use unison_core::model::Track;

pub const PREFIX: &str = "local:";

/// Vrai si `id` ne désigne qu'un fichier de ce disque : il ne peut ni suivre sur un autre appareil, ni être
/// envoyé à un ami en session à plusieurs. Un seul endroit pour cette règle, pour éviter qu'elle se décale
/// entre les quelques endroits qui en ont besoin.
pub fn is_local(id: &str) -> bool {
    id.starts_with(PREFIX)
}
const EXTENSIONS: [&str; 5] = ["mp3", "m4a", "flac", "ogg", "wav"];
const HEAD_BYTES: u64 = 64 * 1024;
const MAX_DEPTH: usize = 16;
const MAX_FILES: usize = 20_000;
const MAX_COVER: usize = 8 * 1024 * 1024;

#[derive(Clone, Serialize, Deserialize)]
struct Entry {
    path: PathBuf,
    modified: u64,
    size: u64,
    track: Track,
}

#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Index {
    folders: BTreeSet<PathBuf>,
    /// Sous-dossiers décochés.
    excluded: BTreeSet<PathBuf>,
    /// Titres retirés de la liste ; ils restent lisibles depuis les playlists et les favoris.
    hidden: BTreeSet<String>,
    files: Vec<Entry>,
}

/// Ce qu'affiche la page « Mes fichiers ».
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct View {
    pub folders: Vec<String>,
    pub excluded: Vec<String>,
    pub tracks: Vec<Track>,
    pub hidden: usize,
}

pub struct LocalMusic {
    index_path: PathBuf,
    covers: PathBuf,
    index: Mutex<Index>,
    /// Un seul parcours à la fois.
    scanning: Mutex<()>,
}

impl LocalMusic {
    pub fn open(index_path: PathBuf, covers: PathBuf) -> Self {
        let index = std::fs::read_to_string(&index_path).ok().and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default();
        Self { index_path, covers, index: Mutex::new(index), scanning: Mutex::new(()) }
    }

    pub fn view(&self) -> View {
        let i = self.index.lock().unwrap();
        let mut seen = HashSet::new();
        let mut tracks: Vec<Track> = i.files.iter().filter(|e| !i.hidden.contains(&e.track.id) && seen.insert(&e.track.id)).map(|e| e.track.clone()).collect();
        tracks.sort_by_cached_key(|t| (t.artist.to_lowercase(), t.album.to_lowercase(), t.title.to_lowercase()));
        let hidden = i.files.iter().map(|e| &e.track.id).filter(|id| i.hidden.contains(*id)).collect::<HashSet<_>>().len();
        let text = |s: &BTreeSet<PathBuf>| s.iter().map(|p| p.display().to_string()).collect();
        View { folders: text(&i.folders), excluded: text(&i.excluded), tracks, hidden }
    }

    /// Fichier du titre `id`, s'il est encore là.
    pub fn path_of(&self, id: &str) -> Option<PathBuf> {
        self.index.lock().unwrap().files.iter().filter(|e| e.track.id == id).map(|e| e.path.clone()).find(|p| p.is_file())
    }

    pub fn add_folder(&self, path: PathBuf) -> Result<(), String> {
        let path = dunce::canonicalize(&path).map_err(|_| "Dossier introuvable".to_string())?;
        if !path.is_dir() {
            return Err("Ce n'est pas un dossier".into());
        }
        self.change(|i| {
            i.excluded.remove(&path);
            i.folders.insert(path);
        });
        Ok(())
    }

    pub fn remove_folder(&self, path: &Path) {
        // Les chemins sont gardés sans le préfixe `\\?\` de Windows (voir `add_folder`).
        let path = dunce::simplified(path);
        self.change(|i| {
            i.folders.remove(path);
            i.excluded.retain(|x| !x.starts_with(path));
        });
    }

    /// Ignore un sous-dossier d'un dossier choisi.
    pub fn exclude(&self, path: PathBuf) -> Result<(), String> {
        let path = dunce::canonicalize(&path).map_err(|_| "Dossier introuvable".to_string())?;
        if !self.index.lock().unwrap().folders.iter().any(|f| path != *f && path.starts_with(f)) {
            return Err("Choisis un sous-dossier d'un dossier déjà ajouté".into());
        }
        self.change(|i| {
            i.excluded.insert(path);
        });
        Ok(())
    }

    pub fn include(&self, path: &Path) {
        let path = dunce::simplified(path);
        self.change(|i| {
            i.excluded.remove(path);
        });
    }

    pub fn hide(&self, ids: Vec<String>) {
        self.change(|i| i.hidden.extend(ids));
    }

    pub fn restore_hidden(&self) {
        self.change(|i| i.hidden.clear());
    }

    fn change(&self, f: impl FnOnce(&mut Index)) {
        let mut i = self.index.lock().unwrap();
        f(&mut i);
        if let Some(parent) = self.index_path.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        let tmp = self.index_path.with_extension("tmp");
        if let Ok(text) = serde_json::to_string(&*i) {
            if std::fs::write(&tmp, text).is_ok() {
                let _ = std::fs::rename(tmp, &self.index_path);
            }
        }
    }

    /// Parcourt les dossiers : ajoute les nouveaux fichiers, oublie ceux qui ont disparu.
    /// Un fichier inchangé n'est pas relu.
    pub fn scan(&self) {
        let _one = self.scanning.lock().unwrap();
        let (folders, excluded, old) = {
            let i = self.index.lock().unwrap();
            let old: HashMap<PathBuf, Entry> = i.files.iter().map(|e| (e.path.clone(), e.clone())).collect();
            (i.folders.clone(), i.excluded.clone(), old)
        };
        let mut paths = BTreeSet::new();
        for folder in &folders {
            walk(folder, &excluded, 0, &mut paths);
        }
        let files: Vec<Entry> = paths
            .into_iter()
            .filter_map(|path| {
                let meta = std::fs::metadata(&path).ok()?;
                let modified = meta.modified().ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
                match old.get(&path) {
                    Some(e) if e.modified == modified && e.size == meta.len() => Some(e.clone()),
                    _ => self.read(&path, meta.len()).map(|track| Entry { path, modified, size: meta.len(), track }),
                }
            })
            .collect();
        // Les dossiers ont pu changer pendant le parcours : on ne garde que ce qui en fait toujours partie.
        self.change(|i| {
            i.files = files.into_iter().filter(|e| i.folders.iter().any(|f| e.path.starts_with(f)) && !i.excluded.iter().any(|x| e.path.starts_with(x))).collect();
        });
    }

    /// Titre d'un fichier, d'après ses tags ou, à défaut, son nom « Artiste - Titre ».
    fn read(&self, path: &Path, size: u64) -> Option<Track> {
        let id = identify(path, size)?;
        let file = lofty::read_from_path(path).ok()?;
        // Le moteur audio ne sait pas décoder l'Opus.
        if file.file_type() == FileType::Opus {
            return None;
        }
        let tag = file.primary_tag().or_else(|| file.first_tag());
        let text = |v: Option<std::borrow::Cow<'_, str>>| v.map(|s| s.trim().to_string()).filter(|s| !s.is_empty());
        let stem = path.file_stem()?.to_string_lossy().into_owned();
        let (name_artist, name_title) = match stem.split_once(" - ") {
            Some((a, t)) => (a.trim().to_string(), t.trim().to_string()),
            None => (String::new(), stem.trim().to_string()),
        };
        let cover = tag.and_then(|t| t.pictures().first()).and_then(|p| {
            let ext = match p.mime_type() {
                Some(MimeType::Jpeg) => "jpg",
                Some(MimeType::Png) => "png",
                _ => return None,
            };
            self.save_cover(&id, ext, p.data())
        });
        Some(Track {
            title: tag.and_then(|t| text(t.title())).unwrap_or(name_title),
            artist: tag.and_then(|t| text(t.artist())).unwrap_or(name_artist),
            album: tag.and_then(|t| text(t.album())).unwrap_or_default(),
            cover: cover.unwrap_or_default(),
            duration_ms: file.properties().duration().as_millis() as i64,
            explicit: false,
            id,
        })
    }

    /// Enregistre la pochette et renvoie son adresse pour l'interface (protocole « asset » de Tauri).
    fn save_cover(&self, id: &str, ext: &str, data: &[u8]) -> Option<String> {
        if data.is_empty() || data.len() > MAX_COVER {
            return None;
        }
        std::fs::create_dir_all(&self.covers).ok()?;
        let path = self.covers.join(format!("{}.{ext}", id.trim_start_matches(PREFIX)));
        std::fs::write(&path, data).ok()?;
        Some(format!("asset://localhost/{}", urlencoding::encode(path.to_str()?)))
    }
}

/// Identifiant tiré de la taille et du début du fichier : le déplacer ou le renommer ne le change pas.
fn identify(path: &Path, size: u64) -> Option<String> {
    let mut head = Vec::new();
    std::fs::File::open(path).ok()?.take(HEAD_BYTES).read_to_end(&mut head).ok()?;
    let mut h = Sha256::new();
    h.update(size.to_le_bytes());
    h.update(&head);
    let hex: String = h.finalize().iter().take(12).map(|b| format!("{b:02x}")).collect();
    Some(format!("{PREFIX}{hex}"))
}

/// Les fichiers et dossiers cachés sont ignorés, et les liens vers des dossiers ne sont pas suivis (boucles).
fn walk(dir: &Path, excluded: &BTreeSet<PathBuf>, depth: usize, out: &mut BTreeSet<PathBuf>) {
    if depth > MAX_DEPTH || excluded.contains(dir) {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if out.len() >= MAX_FILES {
            return;
        }
        if e.file_name().to_string_lossy().starts_with('.') {
            continue;
        }
        let path = e.path();
        let Ok(kind) = e.file_type() else { continue };
        if kind.is_dir() {
            walk(&path, excluded, depth + 1, out);
        } else if path.is_file() && path.extension().and_then(|x| x.to_str()).is_some_and(|x| EXTENSIONS.contains(&x.to_lowercase().as_str())) {
            out.insert(path);
        }
    }
}
