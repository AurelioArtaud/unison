//! Sources d'octets pour symphonia : HTTP par tranches bornées (YouTube bride les requêtes sans borne) et fichier.
use std::io::{self, Read, Seek, SeekFrom};
use std::thread::JoinHandle;
use symphonia::core::io::MediaSource;

const CHUNK: u64 = 2 * 1024 * 1024;

type Prefetch = (u64, JoinHandle<io::Result<(Vec<u8>, Option<u64>)>>);

pub struct HttpSource {
    client: reqwest::blocking::Client,
    url: String,
    headers: Vec<(String, String)>,
    len: Option<u64>,
    pos: u64,
    chunk: Vec<u8>,
    chunk_start: u64,
    prefetch: Option<Prefetch>,
}

fn fetch(client: &reqwest::blocking::Client, url: &str, headers: &[(String, String)], start: u64) -> io::Result<(Vec<u8>, Option<u64>)> {
    let mut req = client.get(url).header("Range", format!("bytes={}-{}", start, start + CHUNK - 1));
    for (k, v) in headers {
        if !k.eq_ignore_ascii_case("range") {
            req = req.header(k.as_str(), v.as_str());
        }
    }
    let resp = req.send().map_err(io::Error::other)?;
    let status = resp.status();
    if status.as_u16() == 416 {
        return Ok((vec![], None));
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

impl HttpSource {
    pub fn open(url: String, headers: Vec<(String, String)>, known_len: Option<u64>) -> io::Result<Self> {
        let client = reqwest::blocking::Client::builder()
            .timeout(std::time::Duration::from_secs(30))
            .build()
            .map_err(io::Error::other)?;
        let (first, total) = fetch(&client, &url, &headers, 0)?;
        let len = total.or(known_len);
        let mut s = Self { client, url, headers, len, pos: 0, chunk: first, chunk_start: 0, prefetch: None };
        s.start_prefetch();
        Ok(s)
    }

    fn start_prefetch(&mut self) {
        let next = self.chunk_start + self.chunk.len() as u64;
        if self.chunk.is_empty() || self.len.is_some_and(|l| next >= l) || self.prefetch.as_ref().is_some_and(|p| p.0 == next) {
            return;
        }
        let (c, u, h) = (self.client.clone(), self.url.clone(), self.headers.clone());
        self.prefetch = Some((next, std::thread::spawn(move || fetch(&c, &u, &h, next))));
    }

    fn load_at(&mut self, pos: u64) -> io::Result<()> {
        if let Some((start, handle)) = self.prefetch.take() {
            if start == pos {
                let (data, total) = handle.join().map_err(|_| io::Error::other("prefetch"))??;
                self.chunk = data;
                self.chunk_start = pos;
                self.len = self.len.or(total);
                self.start_prefetch();
                return Ok(());
            }
        }
        let (data, total) = fetch(&self.client, &self.url, &self.headers, pos)?;
        self.chunk = data;
        self.chunk_start = pos;
        self.len = self.len.or(total);
        self.start_prefetch();
        Ok(())
    }
}

impl Read for HttpSource {
    fn read(&mut self, buf: &mut [u8]) -> io::Result<usize> {
        if buf.is_empty() || self.len.is_some_and(|l| self.pos >= l) {
            return Ok(0);
        }
        let end = self.chunk_start + self.chunk.len() as u64;
        if self.pos < self.chunk_start || self.pos >= end {
            self.load_at(self.pos)?;
        }
        let off = (self.pos - self.chunk_start) as usize;
        if off >= self.chunk.len() {
            return Ok(0);
        }
        let n = buf.len().min(self.chunk.len() - off);
        buf[..n].copy_from_slice(&self.chunk[off..off + n]);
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
