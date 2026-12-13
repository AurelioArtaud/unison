//! Sources d'octets pour symphonia : HTTP par tranches bornées (YouTube bride les requêtes sans borne) et fichier.
//!
//! Un titre distant commence par une petite tranche, pour qu'on l'entende vite, puis le reste se télécharge en
//! arrière-plan et reste en mémoire : le décodeur avance en lisant tout ce qui précède, un saut vers l'avant doit
//! donc trouver les octets déjà là.
use std::io::{self, Read, Seek, SeekFrom};
use std::sync::{Arc, Condvar, Mutex};
use symphonia::core::io::MediaSource;

const CHUNK: u64 = 2 * 1024 * 1024;
/// La tranche qu'on attend avant le premier son.
const FIRST: u64 = 256 * 1024;
/// Ce qu'on garde au plus en mémoire par titre ; au-delà, on lit à la demande.
const KEPT: u64 = 64 * 1024 * 1024;
/// Jusqu'à cette distance devant le téléchargement, on l'attend ; plus loin, on va chercher directement.
const WAIT_WITHIN: u64 = 4 * 1024 * 1024;

/// Le début du titre, tel que téléchargé jusqu'ici.
#[derive(Default)]
struct Head {
    data: Vec<u8>,
    /// Plus rien ne viendra : fin du titre, plafond atteint ou erreur.
    done: bool,
    /// La source a été abandonnée : on arrête de télécharger.
    dropped: bool,
}

#[derive(Default)]
struct Shared {
    head: Mutex<Head>,
    more: Condvar,
}

/// Où lire un titre.
#[derive(Clone)]
pub struct Link {
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub len: Option<u64>,
}

/// Redemande une adresse pour le même titre, quand la précédente est refusée.
pub type Renew = Arc<dyn Fn() -> Option<Link> + Send + Sync>;

#[derive(Clone)]
struct Remote {
    client: reqwest::blocking::Client,
    /// Partagée entre le téléchargement et la lecture : une nouvelle adresse sert aux deux.
    link: Arc<Mutex<Link>>,
    renew: Option<Renew>,
}

impl Remote {
    /// La tranche de `size` octets à partir de `start`, et la taille totale si le serveur la dit. YouTube refuse
    /// parfois la suite d'un titre à une adresse qui en a donné le début : on en demande alors une autre, une fois.
    fn fetch(&self, start: u64, size: u64) -> io::Result<(Vec<u8>, Option<u64>)> {
        let used = self.link.lock().unwrap().clone();
        let refused = match self.fetch_from(&used, start, size) {
            Err(e) if e.kind() == io::ErrorKind::PermissionDenied => e,
            other => return other,
        };
        let Some(renew) = &self.renew else { return Err(refused) };
        let mut link = self.link.lock().unwrap();
        // L'autre fil a pu la renouveler entre-temps.
        if link.url == used.url {
            // Une autre taille serait un autre fichier : les octets ne se raccorderaient pas.
            let fresh = renew().filter(|f| f.len.is_none() || used.len.is_none() || f.len == used.len);
            let Some(fresh) = fresh else { return Err(refused) };
            *link = Link { len: fresh.len.or(used.len), ..fresh };
        }
        let fresh = link.clone();
        drop(link);
        self.fetch_from(&fresh, start, size)
    }

    fn fetch_from(&self, link: &Link, start: u64, size: u64) -> io::Result<(Vec<u8>, Option<u64>)> {
        let mut req = self.client.get(&link.url).header("Range", format!("bytes={}-{}", start, start + size - 1));
        for (k, v) in &link.headers {
            if !k.eq_ignore_ascii_case("range") {
                req = req.header(k.as_str(), v.as_str());
            }
        }
        let resp = req.send().map_err(io::Error::other)?;
        let status = resp.status();
        if status.as_u16() == 416 {
            return Ok((vec![], None));
        }
        if status.as_u16() == 403 {
            return Err(io::Error::new(io::ErrorKind::PermissionDenied, format!("HTTP {status}")));
        }
        if !(status.as_u16() == 206 || (status.as_u16() == 200 && start == 0)) {
            return Err(io::Error::other(format!("HTTP {status}")));
        }
        let total = resp
            .headers()
            .get("content-range")
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.rsplit('/').next())
            .and_then(|v| v.parse::<u64>().ok())
            .or_else(|| (status.as_u16() == 200).then(|| resp.content_length()).flatten());
        let bytes = resp.bytes().map_err(io::Error::other)?;
        Ok((bytes.to_vec(), total))
    }
}

/// Télécharge la suite du début, tranche après tranche.
fn download(remote: Remote, shared: Arc<Shared>, len: Option<u64>) {
    loop {
        let next = {
            let head = shared.head.lock().unwrap();
            if head.dropped {
                return;
            }
            head.data.len() as u64
        };
        // Une erreur n'est pas perdue : la lecture ira chercher ces octets elle-même et la verra.
        let part = if len.is_some_and(|l| next >= l) || next >= KEPT { None } else { remote.fetch(next, CHUNK).ok() };
        let mut head = shared.head.lock().unwrap();
        match part.filter(|(data, _)| !data.is_empty()) {
            Some((data, _)) => head.data.extend_from_slice(&data),
            None => head.done = true,
        }
        shared.more.notify_all();
        if head.done {
            return;
        }
    }
}

pub struct HttpSource {
    remote: Remote,
    len: Option<u64>,
    pos: u64,
    shared: Arc<Shared>,
    /// Tranche lue à la demande, pour ce qui est loin devant le téléchargement ou au-delà du plafond.
    window: Vec<u8>,
    window_start: u64,
}

impl HttpSource {
    pub fn open(url: String, headers: Vec<(String, String)>, known_len: Option<u64>) -> io::Result<Self> {
        Self::open_renewable(Link { url, headers, len: known_len }, None)
    }

    /// Comme [`Self::open`], avec de quoi obtenir une autre adresse si celle-ci est refusée.
    pub fn open_renewable(link: Link, renew: Option<Renew>) -> io::Result<Self> {
        let known_len = link.len;
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(io::Error::other)?;
        let remote = Remote { client, link: Arc::new(Mutex::new(link)), renew };
        let (first, total) = remote.fetch(0, FIRST)?;
        let len = total.or(known_len);
        remote.link.lock().unwrap().len = len;
        let shared = Arc::new(Shared::default());
        shared.head.lock().unwrap().data = first;
        let (r, s) = (remote.clone(), shared.clone());
        std::thread::spawn(move || download(r, s, len));
        Ok(Self { remote, len, pos: 0, shared, window: vec![], window_start: 0 })
    }

    /// Copie depuis le début téléchargé, en l'attendant s'il arrive bientôt. `None` si ces octets n'y seront pas.
    fn read_head(&self, buf: &mut [u8]) -> Option<usize> {
        let mut head = self.shared.head.lock().unwrap();
        loop {
            let have = head.data.len() as u64;
            if self.pos < have {
                let off = self.pos as usize;
                let n = buf.len().min(head.data.len() - off);
                buf[..n].copy_from_slice(&head.data[off..off + n]);
                return Some(n);
            }
            if head.done || self.pos - have > WAIT_WITHIN {
                return None;
            }
            head = self.shared.more.wait(head).unwrap();
        }
    }
}

impl Drop for HttpSource {
    fn drop(&mut self) {
        self.shared.head.lock().unwrap().dropped = true;
    }
}

impl Read for HttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.len.is_some_and(|l| self.pos >= l) {
            return Ok(0);
        }
        let n = match self.read_head(buf) {
            Some(n) => n,
            None => {
                let end = self.window_start + self.window.len() as u64;
                if self.pos < self.window_start || self.pos >= end {
                    self.window = self.remote.fetch(self.pos, CHUNK)?.0;
                    self.window_start = self.pos;
                }
                let off = (self.pos - self.window_start) as usize;
                if off >= self.window.len() {
                    return Ok(0);
                }
                let n = buf.len().min(self.window.len() - off);
                buf[..n].copy_from_slice(&self.window[off..off + n]);
                n
            }
        };
        self.pos += n as u64;
        Ok(n)
    }
}

impl Seek for HttpSource {
    fn seek(&mut self, from: SeekFrom) -> io::Result<u64> {
        let new = match from {
            SeekFrom::Start(n) => n as i64,
            SeekFrom::Current(d) => self.pos as i64 + d,
            SeekFrom::End(d) => self.len.ok_or_else(|| io::Error::other("longueur inconnue"))? as i64 + d,
        };
        if new < 0 {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "seek négatif"));
        }
        self.pos = new as u64;
        Ok(self.pos)
    }
}

impl MediaSource for HttpSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.len
    }
}

pub struct FileSource(pub std::fs::File);

impl Read for FileSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        self.0.read(buf)
    }
}
impl Seek for FileSource {
    fn seek(&mut self, pos: SeekFrom) -> io::Result<u64> {
        self.0.seek(pos)
    }
}
impl MediaSource for FileSource {
    fn is_seekable(&self) -> bool {
        true
    }
    fn byte_len(&self) -> Option<u64> {
        self.0.metadata().ok().map(|m| m.len())
    }
}
