use crate::resample::Resampler;
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use cpal::{FromSample, SizedSample};
use std::collections::VecDeque;
use std::io::{Read, Seek, SeekFrom};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use symphonia::core::audio::SampleBuffer;
use symphonia::core::codecs::{CODEC_TYPE_NULL, Decoder, DecoderOptions};
use symphonia::core::errors::Error as SymError;
use symphonia::core::formats::{FormatOptions, FormatReader, SeekMode, SeekTo};
use symphonia::core::io::{MediaSource, MediaSourceStream};
use symphonia::core::meta::MetadataOptions;
use symphonia::core::probe::Hint;
use symphonia::core::units::Time;
use unison_core::bass_boost::BassBoost;

pub type Opener = Arc<dyn Fn(&str) -> Result<Box<dyn MediaSource>, String> + Send + Sync>;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Loading { token: u64 },
    /// Le titre `token` est celui qu'on entend (début de lecture ou enchaînement sans coupure).
    Started { token: u64 },
    /// Le dernier titre est allé au bout, sans suivant préparé.
    Ended { token: u64 },
    Error { token: u64, message: String },
}

pub enum Sink {
    Device,
    /// Consomme en temps réel sans rien jouer (tests).
    Discard { rate: u32 },
}

const TARGET_MS: u64 = 300;

struct Point {
    abs: u64,
    token: u64,
    media_ms: f64,
    speed: f32,
}

#[derive(Default)]
struct Inner {
    buf: VecDeque<f32>,
    pushed: u64,
    played: u64,
    points: VecDeque<Point>,
}

struct Shared {
    inner: Mutex<Inner>,
    playing: AtomicBool,
    volume: AtomicU32,
    latency_us: AtomicU64,
    rate: AtomicU32,
}

impl Shared {
    fn flush(&self) {
        let mut i = self.inner.lock().unwrap();
        i.buf.clear();
        i.pushed = i.played;
        i.points.clear();
    }
}

/// Remplit `data` (entrelacé, `ch` canaux) depuis le tampon ; `gain` est le gain courant (rampe anti-clic).
fn fill(shared: &Shared, data: &mut [f32], ch: usize, gain: &mut f32) {
    data.iter_mut().for_each(|v| *v = 0.0);
    let Ok(mut inner) = shared.inner.try_lock() else { return };
    let playing = shared.playing.load(Ordering::Relaxed);
    let vol = f32::from_bits(shared.volume.load(Ordering::Relaxed));
    let target = if playing { vol } else { 0.0 };
    let step = 1.0 / (0.010 * shared.rate.load(Ordering::Relaxed).max(1) as f32);
    let frames = data.len() / ch;
    let mut n = 0;
    for f in 0..frames {
        if !playing && *gain <= 0.0 {
            break;
        }
        if inner.buf.len() < 2 {
            break;
        }
        *gain += (target - *gain).clamp(-step, step);
        let l = inner.buf.pop_front().unwrap() * *gain;
        let r = inner.buf.pop_front().unwrap() * *gain;
        if ch == 1 {
            data[f] = (l + r) * 0.5;
        } else {
            data[f * ch] = l;
            data[f * ch + 1] = r;
        }
        n += 1;
    }
    inner.played += n as u64;
}

fn build_stream<T: SizedSample + FromSample<f32> + Send + 'static>(
    device: &cpal::Device,
    config: &cpal::StreamConfig,
    shared: Arc<Shared>,
) -> Result<cpal::Stream, String> {
    let ch = config.channels as usize;
    let mut scratch: Vec<f32> = vec![];
    let mut gain = 0.0f32;
    device
        .build_output_stream(
            config,
            move |data: &mut [T], info: &cpal::OutputCallbackInfo| {
                scratch.resize(data.len(), 0.0);
                fill(&shared, &mut scratch, ch, &mut gain);
                for (o, s) in data.iter_mut().zip(scratch.iter()) {
                    *o = T::from_sample(*s);
                }
                let ts = info.timestamp();
                if let Some(d) = ts.playback.duration_since(&ts.callback) {
                    shared.latency_us.store(d.as_micros() as u64, Ordering::Relaxed);
                }
            },
            |e| eprintln!("[audio] {e}"),
            None,
        )
        .map_err(|e| e.to_string())
}

struct Prepared {
    token: u64,
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    time_base: Option<symphonia::core::units::TimeBase>,
}

struct Active {
    token: u64,
    reader: Box<dyn FormatReader>,
    decoder: Box<dyn Decoder>,
    track_id: u32,
    rate: u32,
    resampler: Resampler,
    media_ms: f64,
    time_base: Option<symphonia::core::units::TimeBase>,
    sample_buf: Option<SampleBuffer<f32>>,
}

enum Msg {
    Play { token: u64, track_id: String, start_ms: u64 },
    Preload { token: u64, track_id: String },
    CancelPreload,
    Seek(u64),
    Speed(f32),
    Bass(usize),
    Stop,
    Prepared(Box<Prepared>),
    OpenFailed { token: u64, message: String },
}

/// La source, telle que le décodeur la voit pendant l'ouverture : « sans déplacement ».
///
/// Sinon son lecteur MP4 parcourt tout le fichier avant de rendre la main, donc le télécharge en entier avant la
/// première note. Une fois ouvert, on rend le déplacement, pour le curseur.
struct Opening {
    inner: Box<dyn MediaSource>,
    seekable: Arc<AtomicBool>,
}

impl Read for Opening {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.inner.read(buf)
    }
}

impl Seek for Opening {
    fn seek(&mut self, from: SeekFrom) -> std::io::Result<u64> {
        self.inner.seek(from)
    }
}

impl MediaSource for Opening {
    fn is_seekable(&self) -> bool {
        self.seekable.load(Ordering::Relaxed) && self.inner.is_seekable()
    }
    fn byte_len(&self) -> Option<u64> {
        self.inner.byte_len()
    }
}

/// Vrai pour un MP4 dont l'index (`moov`) précède le son : lui seul se lit sans revenir en arrière.
fn index_first(src: &mut dyn MediaSource) -> std::io::Result<bool> {
    let mut head = Vec::new();
    Read::take(&mut *src, 64 * 1024).read_to_end(&mut head)?;
    src.seek(SeekFrom::Start(0))?;
    let mut at = 0;
    while let Some(atom) = head.get(at..at + 8) {
        let size = u32::from_be_bytes([atom[0], atom[1], atom[2], atom[3]]) as usize;
        match &atom[4..] {
            b"moov" => return Ok(head.get(4..8) == Some(b"ftyp")),
            b"mdat" | b"moof" => break,
            _ if size < 8 => break,
            _ => at += size,
        }
    }
    Ok(false)
}

fn open_track(opener: &Opener, token: u64, id: &str) -> Result<Prepared, String> {
    let mut src = opener(id)?;
    let streamed = src.is_seekable() && index_first(src.as_mut()).map_err(|e| format!("lecture impossible : {e}"))?;
    let seekable = Arc::new(AtomicBool::new(!streamed));
    let src = Box::new(Opening { inner: src, seekable: seekable.clone() });
    let mss = MediaSourceStream::new(src, Default::default());
    let probed = symphonia::default::get_probe()
        .format(&Hint::new(), mss, &FormatOptions { enable_gapless: true, ..Default::default() }, &MetadataOptions::default())
        .map_err(|e| format!("format non reconnu : {e}"))?;
    let reader = probed.format;
    seekable.store(true, Ordering::Relaxed);
    let track = reader
        .tracks()
        .iter()
        .find(|t| t.codec_params.codec != CODEC_TYPE_NULL)
        .ok_or("aucune piste audio")?;
    let decoder = symphonia::default::get_codecs()
        .make(&track.codec_params, &DecoderOptions::default())
        .map_err(|e| format!("codec non supporté : {e}"))?;
    let rate = track.codec_params.sample_rate.ok_or("fréquence inconnue")?;
    Ok(Prepared { token, track_id: track.id, rate, time_base: track.codec_params.time_base, reader, decoder })
}

struct Worker {
    shared: Arc<Shared>,
    events: Sender<Event>,
    opener: Opener,
    tx: Sender<Msg>,
    rate: u32,
    speed: f64,
    bass: BassBoost,
    active: Option<Active>,
    next: Option<Prepared>,
    want_play: Option<(u64, u64)>,
    next_token: Option<u64>,
    finished: Option<u64>,
    last_reported: Option<u64>,
}

impl Worker {
    fn spawn_open(&self, token: u64, id: String) {
        let (opener, tx) = (self.opener.clone(), self.tx.clone());
        std::thread::spawn(move || {
            let msg = match open_track(&opener, token, &id) {
                Ok(p) => Msg::Prepared(Box::new(p)),
                Err(message) => Msg::OpenFailed { token, message },
            };
            let _ = tx.send(msg);
        });
    }

    fn handle(&mut self, m: Msg) {
        match m {
            Msg::Play { token, track_id, start_ms } => {
                self.shared.flush();
                self.active = None;
                self.next = None;
                self.next_token = None;
                self.finished = None;
                self.last_reported = None;
                self.want_play = Some((token, start_ms));
                let _ = self.events.send(Event::Loading { token });
                self.spawn_open(token, track_id);
            }
            Msg::Preload { token, track_id } => {
                self.next = None;
                self.next_token = Some(token);
                self.spawn_open(token, track_id);
            }
            Msg::CancelPreload => {
                self.next = None;
                self.next_token = None;
            }
            Msg::Prepared(p) => {
                if let Some((t, start)) = self.want_play.filter(|(t, _)| *t == p.token) {
                    self.want_play = None;
                    let _ = t;
                    self.activate(*p, start);
                } else if Some(p.token) == self.next_token {
                    if self.active.is_none() && self.finished.is_some() {
                        self.next_token = None;
                        self.finished = None;
                        self.activate(*p, 0);
                    } else {
                        self.next = Some(*p);
                    }
                }
            }
            Msg::OpenFailed { token, message } => {
                if self.want_play.is_some_and(|(t, _)| t == token) {
                    self.want_play = None;
                    let _ = self.events.send(Event::Error { token, message });
                } else if self.next_token == Some(token) {
                    self.next_token = None;
                    let _ = self.events.send(Event::Error { token, message });
                }
            }
            Msg::Seek(ms) => {
                if let Some(mut a) = self.active.take() {
                    self.shared.flush();
                    match seek_active(&mut a, ms) {
                        Ok(()) => self.push_point(&a),
                        Err(e) => {
                            let _ = self.events.send(Event::Error { token: a.token, message: e });
                        }
                    }
                    self.active = Some(a);
                }
            }
            Msg::Speed(s) => self.speed = s as f64,
            Msg::Bass(l) => self.bass.set_level(l),
            Msg::Stop => {
                self.shared.flush();
                self.active = None;
                self.next = None;
                self.next_token = None;
                self.want_play = None;
                self.finished = None;
                self.last_reported = None;
            }
        }
    }

    fn push_point(&self, a: &Active) {
        let mut i = self.shared.inner.lock().unwrap();
        let abs = i.pushed;
        i.points.push_back(Point { abs, token: a.token, media_ms: a.media_ms, speed: self.speed as f32 });
    }

    fn activate(&mut self, p: Prepared, start_ms: u64) {
        let mut a = Active {
            token: p.token,
            reader: p.reader,
            decoder: p.decoder,
            track_id: p.track_id,
            rate: p.rate,
            resampler: Resampler::new(p.rate, self.rate),
            media_ms: 0.0,
            time_base: p.time_base,
            sample_buf: None,
        };
        if start_ms > 0 {
            if let Err(e) = seek_active(&mut a, start_ms) {
                let _ = self.events.send(Event::Error { token: a.token, message: e });
            }
        }
        self.push_point(&a);
        self.active = Some(a);
    }

    fn buffered_frames(&self) -> u64 {
        (self.shared.inner.lock().unwrap().buf.len() / 2) as u64
    }

    fn pump(&mut self) {
        let target = self.rate as u64 * TARGET_MS / 1000;
        while self.active.is_some() && self.buffered_frames() < target {
            let a = self.active.as_mut().unwrap();
            let packet = match a.reader.next_packet() {
                Ok(p) => p,
                Err(SymError::IoError(e)) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                    self.finish_active();
                    return;
                }
                Err(SymError::ResetRequired) => {
                    self.finish_active();
                    return;
                }
                Err(e) => {
                    let token = a.token;
                    self.active = None;
                    let _ = self.events.send(Event::Error { token, message: e.to_string() });
                    self.finished = Some(token);
                    return;
                }
            };
            if packet.track_id() != a.track_id {
                continue;
            }
            let decoded = match a.decoder.decode(&packet) {
                Ok(d) => d,
                Err(SymError::DecodeError(_)) => continue,
                Err(e) => {
                    let token = a.token;
                    self.active = None;
                    let _ = self.events.send(Event::Error { token, message: e.to_string() });
                    self.finished = Some(token);
                    return;
                }
            };
            let spec = *decoded.spec();
            let ch = spec.channels.count().max(1);
            if a.sample_buf.as_ref().is_none_or(|b| b.capacity() < decoded.capacity() * ch) {
                a.sample_buf = Some(SampleBuffer::<f32>::new(decoded.capacity() as u64, spec));
            }
            let sb = a.sample_buf.as_mut().unwrap();
            sb.copy_interleaved_ref(decoded);
            let frames: Vec<[f32; 2]> = sb
                .samples()
                .chunks_exact(ch)
                .map(|c| if ch == 1 { [c[0], c[0]] } else { [c[0], c[1]] })
                .collect();
            let media_before = a.media_ms;
            a.media_ms += frames.len() as f64 * 1000.0 / a.rate as f64;
            let mut out: Vec<f32> = Vec::with_capacity(frames.len() * 2 + 16);
            a.resampler.process(&frames, self.speed, &mut out);
            self.bass.process(&mut out);
            let mut i = self.shared.inner.lock().unwrap();
            let abs = i.pushed;
            i.points.push_back(Point { abs, token: a.token, media_ms: media_before, speed: self.speed as f32 });
            i.pushed += (out.len() / 2) as u64;
            i.buf.extend(out);
        }
    }

    fn finish_active(&mut self) {
        let Some(a) = self.active.take() else { return };
        if let Some(next) = self.next.take() {
            self.next_token = None;
            self.activate(next, 0);
        } else {
            self.finished = Some(a.token);
        }
    }

    fn report(&mut self) {
        let mut i = self.shared.inner.lock().unwrap();
        let played = i.played;
        let cur = i.points.iter().rev().find(|p| p.abs <= played).map(|p| p.token);
        // On ne garde que le dernier point passé et les suivants.
        while i.points.len() > 1 && i.points.get(1).is_some_and(|p| p.abs <= played) {
            i.points.pop_front();
        }
        let drained = i.played >= i.pushed;
        drop(i);
        if let Some(t) = cur {
            if self.last_reported != Some(t) {
                self.last_reported = Some(t);
                let _ = self.events.send(Event::Started { token: t });
            }
        }
        if let Some(t) = self.finished {
            if drained && self.active.is_none() && self.last_reported == Some(t) {
                self.finished = None;
                self.last_reported = None;
                let _ = self.events.send(Event::Ended { token: t });
            }
        }
    }
}

fn seek_active(a: &mut Active, ms: u64) -> Result<(), String> {
    let t = Time::from(ms as f64 / 1000.0);
    let seeked = a
        .reader
        .seek(SeekMode::Accurate, SeekTo::Time { time: t, track_id: Some(a.track_id) })
        .map_err(|e| format!("saut impossible : {e}"))?;
    a.decoder.reset();
    a.resampler.reset();
    a.media_ms = match a.time_base {
        Some(tb) => {
            let t = tb.calc_time(seeked.actual_ts);
            (t.seconds as f64 + t.frac) * 1000.0
        }
        None => ms as f64,
    };
    Ok(())
}

pub struct Engine {
    tx: Sender<Msg>,
    shared: Arc<Shared>,
}

impl Engine {
    pub fn start(opener: Opener, events: Sender<Event>, sink: Sink) -> Result<Engine, String> {
        let shared = Arc::new(Shared {
            inner: Mutex::new(Inner::default()),
            playing: AtomicBool::new(false),
            volume: AtomicU32::new(1.0f32.to_bits()),
            latency_us: AtomicU64::new(0),
            rate: AtomicU32::new(48_000),
        });
        let (tx, rx) = mpsc::channel::<Msg>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<u32, String>>();
        let (sh, txc) = (shared.clone(), tx.clone());
        std::thread::Builder::new()
            .name("unison-audio".into())
            .spawn(move || {
                let rate;
                let _stream;
                match sink {
                    Sink::Device => match open_device(sh.clone()) {
                        Ok((s, r)) => {
                            rate = r;
                            _stream = Some(s);
                        }
                        Err(e) => {
                            let _ = ready_tx.send(Err(e));
                            return;
                        }
                    },
                    Sink::Discard { rate: r } => {
                        rate = r;
                        _stream = None;
                        sh.rate.store(r, Ordering::Relaxed);
                        let s2 = sh.clone();
                        std::thread::spawn(move || {
                            let mut gain = 0.0;
                            let mut scratch = vec![0.0f32; (r as usize / 100) * 2];
                            loop {
                                std::thread::sleep(Duration::from_millis(10));
                                fill(&s2, &mut scratch, 2, &mut gain);
                            }
                        });
                    }
                }
                let _ = ready_tx.send(Ok(rate));
                let mut w = Worker {
                    shared: sh,
                    events,
                    opener,
                    tx: txc,
                    rate,
                    speed: 1.0,
                    bass: BassBoost::new(rate, 2),
                    active: None,
                    next: None,
                    want_play: None,
                    next_token: None,
                    finished: None,
                    last_reported: None,
                };
                run(&mut w, rx);
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv().map_err(|_| "moteur audio arrêté".to_string())??;
        Ok(Engine { tx, shared })
    }

    pub fn play(&self, token: u64, track_id: &str, start_ms: u64) {
        let _ = self.tx.send(Msg::Play { token, track_id: track_id.into(), start_ms });
    }
    pub fn preload(&self, token: u64, track_id: &str) {
        let _ = self.tx.send(Msg::Preload { token, track_id: track_id.into() });
    }
    /// Oublie le titre préparé : le titre en cours se terminera sans enchaîner.
    pub fn cancel_preload(&self) {
        let _ = self.tx.send(Msg::CancelPreload);
    }
    pub fn seek(&self, ms: u64) {
        let _ = self.tx.send(Msg::Seek(ms));
    }
    pub fn stop(&self) {
        let _ = self.tx.send(Msg::Stop);
        self.shared.playing.store(false, Ordering::Relaxed);
    }
    pub fn set_playing(&self, on: bool) {
        self.shared.playing.store(on, Ordering::Relaxed);
    }
    pub fn is_playing(&self) -> bool {
        self.shared.playing.load(Ordering::Relaxed)
    }
    pub fn set_volume(&self, v: f32) {
        self.shared.volume.store(v.clamp(0.0, 1.5).to_bits(), Ordering::Relaxed);
    }
    pub fn set_speed(&self, s: f32) {
        let _ = self.tx.send(Msg::Speed(s.clamp(0.5, 2.0)));
    }
    pub fn set_bass(&self, level: usize) {
        let _ = self.tx.send(Msg::Bass(level));
    }

    /// Titre entendu et position (ms), latence de sortie déduite.
    pub fn position(&self) -> Option<(u64, i64)> {
        let i = self.shared.inner.lock().unwrap();
        let rate = self.shared.rate.load(Ordering::Relaxed) as u64;
        let lat = self.shared.latency_us.load(Ordering::Relaxed) * rate / 1_000_000;
        let heard = i.played.saturating_sub(lat);
        let p = i.points.iter().rev().find(|p| p.abs <= heard).or_else(|| i.points.front())?;
        let adv = heard.saturating_sub(p.abs) as f64 * 1000.0 / rate as f64 * p.speed as f64;
        Some((p.token, (p.media_ms + adv) as i64))
    }
}

fn run(w: &mut Worker, rx: Receiver<Msg>) {
    loop {
        match rx.recv_timeout(Duration::from_millis(8)) {
            Ok(m) => {
                w.handle(m);
                while let Ok(m) = rx.try_recv() {
                    w.handle(m);
                }
            }
            Err(RecvTimeoutError::Timeout) => {}
            Err(RecvTimeoutError::Disconnected) => return,
        }
        w.pump();
        w.report();
    }
}

fn open_device(shared: Arc<Shared>) -> Result<(cpal::Stream, u32), String> {
    let host = cpal::default_host();
    let device = host.default_output_device().ok_or("aucune sortie audio")?;
    let supported = device.default_output_config().map_err(|e| e.to_string())?;
    let rate = supported.sample_rate().0;
    let config: cpal::StreamConfig = supported.config();
    shared.rate.store(rate, Ordering::Relaxed);
    let stream = match supported.sample_format() {
        cpal::SampleFormat::F32 => build_stream::<f32>(&device, &config, shared)?,
        cpal::SampleFormat::I16 => build_stream::<i16>(&device, &config, shared)?,
        cpal::SampleFormat::U16 => build_stream::<u16>(&device, &config, shared)?,
        f => return Err(format!("format de sortie non géré : {f:?}")),
    };
    stream.play().map_err(|e| e.to_string())?;
    Ok((stream, rate))
}
