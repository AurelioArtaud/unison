use crate::model::*;
use crate::protocol::Cmd;
use rand::seq::SliceRandom;
use rand::Rng;
use std::collections::{HashMap, HashSet};

pub const MAX_HISTORY: usize = 50;
pub const MAX_BATCH: usize = 1_000;
pub const START_DELAY_MS: i64 = 1_500;

pub struct SessionLogic {
    now: Box<dyn Fn() -> i64 + Send + Sync>,
    new_uid: Box<dyn Fn() -> String + Send + Sync>,
    shuffler: Box<dyn Fn(Vec<QueueItem>) -> Vec<QueueItem> + Send + Sync>,
    random: Box<dyn Fn(usize) -> usize + Send + Sync>,
}

pub fn system_now() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

impl Default for SessionLogic {
    fn default() -> Self {
        Self {
            now: Box::new(system_now),
            new_uid: Box::new(|| {
                let mut rng = rand::rng();
                (0..12)
                    .map(|_| char::from(b"0123456789abcdef"[rng.random_range(0..16)]))
                    .collect()
            }),
            shuffler: Box::new(|mut v| {
                v.shuffle(&mut rand::rng());
                v
            }),
            random: Box::new(|n| rand::rng().random_range(0..n)),
        }
    }
}

impl SessionLogic {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_now(mut self, f: impl Fn() -> i64 + Send + Sync + 'static) -> Self {
        self.now = Box::new(f);
        self
    }
    pub fn with_uid(mut self, f: impl Fn() -> String + Send + Sync + 'static) -> Self {
        self.new_uid = Box::new(f);
        self
    }
    pub fn with_shuffler(mut self, f: impl Fn(Vec<QueueItem>) -> Vec<QueueItem> + Send + Sync + 'static) -> Self {
        self.shuffler = Box::new(f);
        self
    }
    pub fn with_random(mut self, f: impl Fn(usize) -> usize + Send + Sync + 'static) -> Self {
        self.random = Box::new(f);
        self
    }

    fn now(&self) -> i64 {
        (self.now)()
    }

    fn items(&self, tracks: &[Track], by: &str) -> Vec<QueueItem> {
        tracks
            .iter()
            .map(|t| QueueItem { uid: (self.new_uid)(), track: t.clone(), added_by: by.to_string() })
            .collect()
    }

    pub fn apply(&self, s: &SessionSnapshot, cmd: &Cmd, by: &str) -> SessionSnapshot {
        match cmd {
            Cmd::Add { track, play_next } => self.add(s, std::slice::from_ref(track), *play_next, by),
            Cmd::AddMany { tracks, play_next, auto } => {
                let n = tracks.len().min(MAX_BATCH);
                self.add(s, &tracks[..n], *play_next, if *auto { AUTO } else { by })
            }
            Cmd::PlayAll { tracks, index, shuffle } => {
                let len = tracks.len() as i64;
                let from = (*index as i64).min(len - MAX_BATCH as i64).max(0) as usize;
                let window: Vec<Track> = tracks.iter().skip(from).take(MAX_BATCH).cloned().collect();
                let items = self.items(&window, by);
                if items.is_empty() {
                    return s.clone();
                }
                let sh = *shuffle || s.shuffle;
                let i = if *shuffle {
                    (self.random)(items.len())
                } else {
                    ((*index as i64 - from as i64).clamp(0, items.len() as i64 - 1)) as usize
                };
                let queue = if sh {
                    let rest: Vec<QueueItem> =
                        items.iter().enumerate().filter(|(j, _)| *j != i).map(|(_, v)| v.clone()).collect();
                    (self.shuffler)(rest)
                } else {
                    items[i + 1..].to_vec()
                };
                let mut n = s.clone();
                n.history = push_history(&s.history, s.anchor.item.as_ref());
                n.anchor = self.start(s, &items[i]);
                n.queue = queue;
                n.shuffle = sh;
                n.queue_order = if sh { items.iter().map(|x| x.uid.clone()).collect() } else { vec![] };
                bump(n)
            }
            Cmd::Remove { uid } => {
                if !s.queue.iter().any(|q| &q.uid == uid) {
                    return s.clone();
                }
                let mut n = s.clone();
                n.queue.retain(|q| &q.uid != uid);
                bump(n)
            }
            Cmd::Move { uid, to_index } => {
                let Some(from) = s.queue.iter().position(|q| &q.uid == uid) else {
                    return s.clone();
                };
                let mut list = s.queue.clone();
                let item = list.remove(from);
                let at = (*to_index).clamp(0, list.len() as i32) as usize;
                list.insert(at, item);
                let mut n = s.clone();
                n.queue = list;
                bump(n)
            }
            Cmd::PlayNow { uid } => {
                let Some(i) = s.queue.iter().position(|q| &q.uid == uid) else {
                    return s.clone();
                };
                let mut n = s.clone();
                n.queue = s.queue[i + 1..].iter().chain(s.queue[..i].iter()).cloned().collect();
                n.history = push_history(&s.history, s.anchor.item.as_ref());
                n.anchor = self.start(s, &s.queue[i]);
                bump(n)
            }
            Cmd::Skip => self.advance(s, true),
            Cmd::Previous => {
                let t = self.now();
                let prev = s.history.last();
                let mut n = s.clone();
                if s.anchor.position_at(t) > 5_000 || prev.is_none() {
                    n.anchor.position_ms = 0;
                    n.anchor.host_time_ms = t;
                } else {
                    let prev = prev.unwrap().clone();
                    n.history.pop();
                    let mut q: Vec<QueueItem> = s.anchor.item.iter().cloned().collect();
                    q.extend(s.queue.iter().cloned());
                    n.queue = q;
                    n.anchor = self.start(s, &prev);
                }
                bump(n)
            }
            Cmd::Pause => {
                if !s.anchor.playing {
                    return s.clone();
                }
                let t = self.now();
                let mut n = s.clone();
                n.anchor.position_ms = s.anchor.position_at(t);
                n.anchor.host_time_ms = t;
                n.anchor.playing = false;
                bump(n)
            }
            Cmd::Resume => {
                if s.anchor.playing {
                    s.clone()
                } else if s.anchor.item.is_none() {
                    self.advance(s, true)
                } else {
                    let mut n = s.clone();
                    n.anchor.host_time_ms = self.now() + self.start_delay(s);
                    n.anchor.playing = true;
                    bump(n)
                }
            }
            Cmd::Seek { position_ms } => {
                if s.anchor.item.is_none() {
                    return s.clone();
                }
                let mut n = s.clone();
                n.anchor.position_ms = (*position_ms).max(0);
                n.anchor.host_time_ms = self.now();
                bump(n)
            }
            Cmd::Shuffle { on } => {
                if s.shuffle == *on {
                    return s.clone();
                }
                let mut n = s.clone();
                if *on {
                    n.shuffle = true;
                    n.queue_order = s
                        .anchor
                        .item
                        .iter()
                        .map(|i| i.uid.clone())
                        .chain(s.queue.iter().map(|q| q.uid.clone()))
                        .collect();
                    n.queue = (self.shuffler)(s.queue.clone());
                } else {
                    n.shuffle = false;
                    n.queue = original_order(s);
                    n.queue_order = vec![];
                }
                bump(n)
            }
            Cmd::Clear => {
                if s.queue.is_empty() {
                    return s.clone();
                }
                let mut n = s.clone();
                n.queue.clear();
                bump(n)
            }
            Cmd::Repeat { mode } => {
                if s.repeat == *mode {
                    return s.clone();
                }
                let mut n = s.clone();
                n.repeat = *mode;
                bump(n)
            }
            Cmd::Autoplay { on } => {
                if s.autoplay == *on {
                    return s.clone();
                }
                let mut n = s.clone();
                n.autoplay = *on;
                bump(n)
            }
        }
    }

    fn add(&self, s: &SessionSnapshot, tracks: &[Track], play_next: bool, by: &str) -> SessionSnapshot {
        let items = self.items(tracks, by);
        if items.is_empty() {
            return s.clone();
        }
        if s.anchor.item.is_none() {
            let first = &items[0];
            let mut started = s.clone();
            started.anchor = self.start(s, first);
            if s.shuffle {
                started.queue_order.push(first.uid.clone());
            }
            return bump(self.insert(&started, &items[1..], play_next));
        }
        bump(self.insert(s, &items, play_next))
    }

    fn insert(&self, s: &SessionSnapshot, items: &[QueueItem], play_next: bool) -> SessionSnapshot {
        if items.is_empty() {
            return s.clone();
        }
        let mut n = s.clone();
        if !s.shuffle {
            n.queue = if play_next {
                items.iter().chain(s.queue.iter()).cloned().collect()
            } else {
                s.queue.iter().chain(items.iter()).cloned().collect()
            };
            return n;
        }
        let uids: Vec<String> = items.iter().map(|i| i.uid.clone()).collect();
        if play_next {
            let cur = s.anchor.item.as_ref().and_then(|a| s.queue_order.iter().position(|u| u == &a.uid));
            let at = cur.map(|p| p + 1).unwrap_or(0);
            n.queue = items.iter().chain(s.queue.iter()).cloned().collect();
            let mut order: Vec<String> = s.queue_order[..at.min(s.queue_order.len())].to_vec();
            order.extend(uids);
            order.extend(s.queue_order[at.min(s.queue_order.len())..].iter().cloned());
            n.queue_order = order;
            return n;
        }
        let mut queue = s.queue.clone();
        for item in items {
            let at = (self.random)(queue.len() + 1);
            queue.insert(at, item.clone());
        }
        n.queue = queue;
        n.queue_order.extend(uids);
        n
    }

    pub fn advance(&self, s: &SessionSnapshot, manual: bool) -> SessionSnapshot {
        let current = s.anchor.item.as_ref();
        if !manual && s.repeat == RepeatMode::One {
            if let Some(c) = current {
                let mut n = s.clone();
                n.anchor = self.start(s, c);
                return bump(n);
            }
        }
        if let Some(next) = s.queue.first() {
            let mut n = s.clone();
            n.queue = s.queue[1..].to_vec();
            n.history = push_history(&s.history, current);
            n.anchor = self.start(s, next);
            return bump(n);
        }
        if s.repeat == RepeatMode::All {
            if let Some(c) = current {
                let mut all = s.history.clone();
                all.push(c.clone());
                let mut n = s.clone();
                n.history = vec![];
                if s.shuffle && all.len() > 1 {
                    let mut mixed = (self.shuffler)(all);
                    if mixed[0].uid == c.uid {
                        let f = mixed.remove(0);
                        mixed.push(f);
                    }
                    n.anchor = self.start(s, &mixed[0]);
                    n.queue = mixed[1..].to_vec();
                } else {
                    n.anchor = self.start(s, &all[0]);
                    n.queue = all[1..].to_vec();
                }
                return bump(n);
            }
        }
        let mut n = s.clone();
        n.history = push_history(&s.history, current);
        n.anchor = PlayAnchor::default();
        bump(n)
    }

    pub fn ended(&self, s: &SessionSnapshot, uid: &str) -> SessionSnapshot {
        if s.anchor.item.as_ref().map(|i| i.uid.as_str()) == Some(uid) && s.anchor.playing {
            self.advance(s, false)
        } else {
            s.clone()
        }
    }

    pub fn is_overdue(&self, s: &SessionSnapshot, margin_ms: i64) -> bool {
        let Some(item) = &s.anchor.item else { return false };
        let d = item.track.duration_ms;
        s.anchor.playing && d > 0 && s.anchor.position_at(self.now()) >= d + margin_ms
    }

    pub fn reanchor(&self, s: &SessionSnapshot, uid: &str, position_ms: i64) -> SessionSnapshot {
        if s.anchor.item.as_ref().map(|i| i.uid.as_str()) != Some(uid) || s.shared() {
            return s.clone();
        }
        let mut n = s.clone();
        n.anchor.position_ms = position_ms.max(0);
        n.anchor.host_time_ms = self.now();
        bump(n)
    }

    fn start_delay(&self, s: &SessionSnapshot) -> i64 {
        if s.shared() { START_DELAY_MS } else { 0 }
    }

    fn start(&self, s: &SessionSnapshot, item: &QueueItem) -> PlayAnchor {
        PlayAnchor { item: Some(item.clone()), position_ms: 0, host_time_ms: self.now() + self.start_delay(s), playing: true }
    }
}

fn push_history(h: &[QueueItem], item: Option<&QueueItem>) -> Vec<QueueItem> {
    let mut v = h.to_vec();
    if let Some(i) = item {
        v.push(i.clone());
    }
    let skip = v.len().saturating_sub(MAX_HISTORY);
    v.split_off(skip)
}

fn original_order(s: &SessionSnapshot) -> Vec<QueueItem> {
    let mut rank: HashMap<&str, i64> = HashMap::new();
    for (i, uid) in s.queue_order.iter().enumerate() {
        rank.entry(uid.as_str()).or_insert(i as i64);
    }
    let n = s.queue_order.len() as i64;
    let current = s.anchor.item.as_ref().and_then(|a| rank.get(a.uid.as_str()).copied()).unwrap_or(-1);
    let mut v: Vec<(usize, &QueueItem)> = s.queue.iter().enumerate().collect();
    v.sort_by_key(|(pos, item)| match rank.get(item.uid.as_str()) {
        None => 2 * n + *pos as i64,
        Some(&r) if r > current => r,
        Some(&r) => r + n,
    });
    v.into_iter().map(|(_, i)| i.clone()).collect()
}

fn bump(mut s: SessionSnapshot) -> SessionSnapshot {
    s.version += 1;
    s.queue_order = if !s.shuffle {
        vec![]
    } else if s.queue_order.is_empty() {
        s.queue_order
    } else {
        let mut present: HashSet<&str> = HashSet::new();
        for q in s.queue.iter().chain(s.history.iter()) {
            present.insert(&q.uid);
        }
        if let Some(a) = &s.anchor.item {
            present.insert(&a.uid);
        }
        s.queue_order.iter().filter(|u| present.contains(u.as_str())).cloned().collect()
    };
    s
}
