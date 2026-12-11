//! Paroles : modèle, formats LRC/YRC, minutage mot à mot estimé, nettoyage des titres.
use crate::model::Track;
use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;
use unicode_normalization::UnicodeNormalization;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricWord {
    pub start_ms: i64,
    pub end_ms: i64,
    pub text: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LyricLine {
    pub time_ms: i64,
    pub text: String,
    #[serde(default)]
    pub words: Option<Vec<LyricWord>>,
}

impl LyricLine {
    pub fn plain(time_ms: i64, text: impl Into<String>) -> Self {
        Self { time_ms, text: text.into(), words: None }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Lyrics {
    pub lines: Vec<LyricLine>,
    pub synced: bool,
    pub source: String,
    #[serde(default)]
    pub word_synced: bool,
}

impl Lyrics {
    pub fn index_at(&self, position_ms: i64) -> i32 {
        if !self.synced || self.lines.is_empty() {
            return -1;
        }
        let (mut lo, mut hi, mut ans) = (0i64, self.lines.len() as i64 - 1, -1i32);
        while lo <= hi {
            let mid = (lo + hi) / 2;
            if self.lines[mid as usize].time_ms <= position_ms {
                ans = mid as i32;
                lo = mid + 1;
            } else {
                hi = mid - 1;
            }
        }
        ans
    }
}

fn is_han(c: char) -> bool {
    matches!(c as u32, 0x4E00..=0x9FFF | 0x3400..=0x4DBF | 0xF900..=0xFAFF | 0x20000..=0x2A6DF)
}
fn is_kana(c: char) -> bool {
    matches!(c as u32, 0x3040..=0x30FF)
}
fn is_hangul(c: char) -> bool {
    matches!(c as u32, 0xAC00..=0xD7AF | 0x1100..=0x11FF)
}
fn is_cjk(c: char) -> bool {
    is_han(c) || is_kana(c) || is_hangul(c)
}

static TIME_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\[(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?\]").unwrap());
static OFFSET_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\[offset:\s*([+-]?\d+)\]").unwrap());
static WORD_TAG: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"<(\d{1,3}):(\d{1,2})(?:[.:](\d{1,3}))?>").unwrap());
static YRC_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\[(\d+),(\d+)\]").unwrap());
static YRC_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\((\d+),(\d+),\d+\)").unwrap());
static SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());
static TOKEN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:[\p{Han}\p{Hiragana}\p{Katakana}]|[^\s\p{Han}\p{Hiragana}\p{Katakana}]+)\s*").unwrap());

fn tag_ms(min: &str, sec: &str, frac: &str) -> i64 {
    let f: i64 = match frac.len() {
        0 => 0,
        1 => frac.parse::<i64>().unwrap_or(0) * 100,
        2 => frac.parse::<i64>().unwrap_or(0) * 10,
        _ => frac[..3].parse::<i64>().unwrap_or(0),
    };
    min.parse::<i64>().unwrap_or(0) * 60_000 + sec.parse::<i64>().unwrap_or(0) * 1000 + f
}

fn cap<'a>(c: &'a regex::Captures, i: usize) -> &'a str {
    c.get(i).map(|m| m.as_str()).unwrap_or("")
}

pub mod lrc {
    use super::*;

    pub fn parse(text: &str) -> Vec<LyricLine> {
        let offset = OFFSET_TAG.captures(text).and_then(|c| cap(&c, 1).parse::<i64>().ok()).unwrap_or(0);
        let mut out = vec![];
        for raw in text.lines() {
            let stamps: Vec<_> = TIME_TAG.captures_iter(raw).collect();
            if stamps.is_empty() {
                continue;
            }
            let body = &raw[stamps.last().unwrap().get(0).unwrap().end()..];
            let content = WORD_TAG.replace_all(body, "").trim().to_string();
            let first = tag_ms(cap(&stamps[0], 1), cap(&stamps[0], 2), cap(&stamps[0], 3));
            for m in &stamps {
                let at = tag_ms(cap(m, 1), cap(m, 2), cap(m, 3));
                let start = (at - offset).max(0);
                let words = enhanced_words(body, start, offset - (at - first));
                let t = words.as_ref().map(|w| w.iter().map(|x| x.text.as_str()).collect::<String>()).unwrap_or_else(|| content.clone());
                out.push(LyricLine { time_ms: start, text: t, words });
            }
        }
        out.sort_by_key(|l| l.time_ms);
        out
    }

    fn enhanced_words(body: &str, line_start: i64, offset: i64) -> Option<Vec<LyricWord>> {
        let tags: Vec<_> = WORD_TAG.captures_iter(body).collect();
        if tags.is_empty() {
            return None;
        }
        let mut segments: Vec<(i64, String)> = vec![];
        let head = &body[..tags[0].get(0).unwrap().start()];
        if !head.trim().is_empty() {
            segments.push((line_start, head.to_string()));
        }
        for (i, m) in tags.iter().enumerate() {
            let whole = m.get(0).unwrap();
            let t = (tag_ms(cap(m, 1), cap(m, 2), cap(m, 3)) - offset).max(0);
            let end = tags.get(i + 1).map(|n| n.get(0).unwrap().start()).unwrap_or(body.len());
            segments.push((t, body[whole.end()..end].to_string()));
        }
        let mut words = vec![];
        for (i, (start, raw)) in segments.iter().enumerate() {
            if raw.is_empty() {
                continue;
            }
            let end = segments.get(i + 1).map(|s| s.0).unwrap_or(-1);
            words.push(LyricWord { start_ms: *start, end_ms: end, text: raw.clone() });
        }
        karaoke::trimmed(words)
    }

    pub fn is_credit(text: &str) -> bool {
        let head: String = text.chars().take(16).collect();
        (head.contains(':') || head.contains('：')) && head.chars().any(is_han)
    }

    pub fn parse_yrc(text: &str) -> Vec<LyricLine> {
        let mut out = vec![];
        for raw in text.lines() {
            let Some(head) = YRC_LINE.captures(raw) else { continue };
            let line_start: i64 = cap(&head, 1).parse().unwrap_or(0);
            let line_end = line_start + cap(&head, 2).parse::<i64>().unwrap_or(0);
            let body = &raw[head.get(0).unwrap().end()..];
            let tags: Vec<_> = YRC_WORD.captures_iter(body).collect();
            let mut words = vec![];
            for (i, m) in tags.iter().enumerate() {
                let start: i64 = cap(m, 1).parse().unwrap_or(0);
                let dur: i64 = cap(m, 2).parse().unwrap_or(0);
                let end = (start + dur).min(line_end.max(start + 1));
                let until = tags.get(i + 1).map(|n| n.get(0).unwrap().start()).unwrap_or(body.len());
                let word = &body[m.get(0).unwrap().end()..until];
                if !word.is_empty() {
                    words.push(LyricWord { start_ms: start, end_ms: end.max(start + 1), text: word.to_string() });
                }
            }
            let Some(trimmed) = karaoke::trimmed(words) else { continue };
            let t: String = trimmed.iter().map(|w| w.text.as_str()).collect();
            out.push(LyricLine { time_ms: line_start, text: t, words: Some(trimmed) });
        }
        out.sort_by_key(|l| l.time_ms);
        out
    }

    pub fn plain(text: &str) -> Vec<LyricLine> {
        let lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).collect();
        let start = lines.iter().position(|l| !l.is_empty()).unwrap_or(lines.len());
        let end = lines.iter().rposition(|l| !l.is_empty()).map(|p| p + 1).unwrap_or(start);
        lines[start..end].iter().map(|l| LyricLine::plain(0, l.clone())).collect()
    }
}

static NORM_PAREN: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"\s*[(\[].*?(feat|ft\.|with|remaster|radio|edit|version|live|mono|stereo).*?[)\]]").unwrap());
static NORM_DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s+-\s+.*(remaster|radio|edit|version|live).*$").unwrap());

pub fn norm_title(s: &str) -> String {
    let stripped: String = s.nfd().filter(|c| !('\u{0300}'..='\u{036f}').contains(c)).collect::<String>().to_lowercase();
    let a = NORM_PAREN.replace_all(&stripped, "");
    let b = NORM_DASH.replace_all(&a, "");
    b.chars().filter(|c| c.is_ascii_lowercase() || c.is_ascii_digit()).collect()
}

pub mod karaoke {
    use super::*;

    pub const INTERLUDE_MS: i64 = 4_500;

    fn half_width(t: &str) -> String {
        t.chars()
            .map(|c| match c {
                '\u{FF01}'..='\u{FF5E}' => char::from_u32(c as u32 - 0xFEE0).unwrap_or(c),
                '\u{3000}' => ' ',
                c => c,
            })
            .collect()
    }

    pub fn trimmed(words: Vec<LyricWord>) -> Option<Vec<LyricWord>> {
        let latin = !words.iter().any(|w| w.text.chars().any(is_cjk));
        let mut list: Vec<LyricWord> = vec![];
        for source in words {
            let raw = if latin { LyricWord { text: half_width(&source.text), ..source } } else { source };
            let w = if raw.text.chars().count() > 1 {
                LyricWord { text: SPACES.replace_all(&raw.text, " ").into_owned(), ..raw }
            } else {
                raw
            };
            let after_space = list.last().and_then(|l| l.text.chars().last()).is_some_and(char::is_whitespace);
            let blank = w.text.trim().is_empty();
            if blank && (after_space || list.is_empty()) {
                continue;
            } else if blank {
                list.push(LyricWord { text: " ".into(), ..w });
            } else if after_space && w.text.chars().next().is_some_and(char::is_whitespace) {
                list.push(LyricWord { text: w.text.trim_start().to_string(), ..w });
            } else {
                list.push(w);
            }
        }
        while list.first().is_some_and(|w| w.text.trim().is_empty()) {
            list.remove(0);
        }
        while list.last().is_some_and(|w| w.text.trim().is_empty()) {
            list.pop();
        }
        if list.is_empty() {
            return None;
        }
        list[0].text = list[0].text.trim_start().to_string();
        let n = list.len() - 1;
        list[n].text = list[n].text.trim_end().to_string();
        Some(list)
    }

    pub fn cleaned(mut l: Lyrics) -> Lyrics {
        for line in &mut l.lines {
            if let Some(words) = line.words.take() {
                match trimmed(words) {
                    Some(clean) => {
                        line.text = clean.iter().map(|w| w.text.as_str()).collect();
                        line.words = Some(clean);
                    }
                    None => line.text = String::new(),
                }
            }
        }
        l
    }

    pub fn weight(text: &str) -> f32 {
        let w: f64 = text
            .chars()
            .map(|c| {
                if is_han(c) || is_kana(c) {
                    2.5
                } else if c.is_alphanumeric() {
                    1.0
                } else if c.is_whitespace() {
                    0.0
                } else {
                    0.3
                }
            })
            .sum();
        (w as f32).max(0.5)
    }

    fn line_end(line: &LyricLine, next: Option<i64>, from: i64) -> i64 {
        let guess = from + 600 + (weight(&line.text) * 90.0) as i64;
        let v = match next {
            Some(n) => n.min(guess.max(from + 300)),
            None => guess,
        };
        v.max(from + 1)
    }

    fn estimate(line: &LyricLine, next: Option<i64>) -> Vec<LyricWord> {
        let mut parts: Vec<String> = TOKEN.find_iter(&line.text).map(|m| m.as_str().to_string()).collect();
        if parts.is_empty() {
            parts = vec![line.text.clone()];
        }
        let weights: Vec<f32> = parts.iter().map(|p| weight(p)).collect();
        let total: f32 = weights.iter().sum();
        let singing = 600 + (total * 110.0) as i64;
        let gap = next.map(|n| n - line.time_ms).unwrap_or(singing);
        let duration = gap.min((singing as f64 * 1.6) as i64).max(gap.min(400)).max(1);
        let mut t = line.time_ms as f64;
        let mut words = vec![];
        for (i, p) in parts.iter().enumerate() {
            let d = duration as f64 * (weights[i] / total) as f64;
            let start = t as i64;
            words.push(LyricWord { start_ms: start, end_ms: ((t + d) as i64).max(start + 1), text: p.clone() });
            t += d;
        }
        let joined: String = words.iter().map(|w| w.text.as_str()).collect();
        if joined == line.text {
            words
        } else {
            vec![LyricWord { start_ms: line.time_ms, end_ms: line.time_ms + duration, text: line.text.clone() }]
        }
    }

    pub fn complete(mut l: Lyrics) -> Lyrics {
        if !l.synced {
            return l;
        }
        let snapshot = l.lines.clone();
        for (i, line) in l.lines.iter_mut().enumerate() {
            let next = snapshot[i + 1..].iter().find(|x| x.time_ms > line.time_ms).map(|x| x.time_ms);
            if let Some(words) = line.words.clone() {
                let fixed = words
                    .iter()
                    .enumerate()
                    .map(|(j, w)| {
                        if w.end_ms > w.start_ms {
                            w.clone()
                        } else {
                            let end = words
                                .get(j + 1)
                                .map(|n| n.start_ms)
                                .filter(|s| *s > w.start_ms)
                                .unwrap_or_else(|| line_end(line, next, w.start_ms));
                            LyricWord { end_ms: end, ..w.clone() }
                        }
                    })
                    .collect();
                line.words = Some(fixed);
            } else if !line.text.trim().is_empty() {
                line.words = Some(estimate(line, next));
            }
        }
        l
    }

    pub fn with_interludes(l: Lyrics) -> Lyrics {
        if !l.synced || l.lines.is_empty() {
            return l;
        }
        let mut out: Vec<LyricLine> = vec![];
        let first = &l.lines[0];
        if !first.text.trim().is_empty() && first.time_ms >= INTERLUDE_MS {
            out.push(LyricLine::plain(0, ""));
        }
        for (i, line) in l.lines.iter().enumerate() {
            out.push(line.clone());
            let Some(next) = l.lines.get(i + 1) else { continue };
            if line.text.trim().is_empty() || next.text.trim().is_empty() {
                continue;
            }
            let Some(end) = line.words.as_ref().and_then(|w| w.last()).map(|w| w.end_ms) else { continue };
            if next.time_ms - end >= INTERLUDE_MS {
                out.push(LyricLine::plain(end + 250, ""));
            }
        }
        if out.len() == l.lines.len() { l } else { Lyrics { lines: out, ..l } }
    }

    /// Caractères de la ligne déjà chantés à `position_ms`, avec une fraction pour le caractère en cours.
    pub fn progress(line: &LyricLine, position_ms: i64) -> f32 {
        let Some(words) = &line.words else {
            return if position_ms >= line.time_ms { line.text.chars().count() as f32 } else { 0.0 };
        };
        let mut chars = 0f32;
        for w in words {
            let len = w.text.chars().count() as f32;
            if position_ms >= w.end_ms {
                chars += len;
            } else if position_ms > w.start_ms {
                return chars + len * ((position_ms - w.start_ms) as f32 / (w.end_ms - w.start_ms) as f32);
            } else {
                return chars;
            }
        }
        chars
    }
}

static Q_NOISE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)\s*[(\[【]\s*(official|offizielles|clip|lyrics?|paroles|audio|visuali[sz]er|mv|m/v|music video|video|vid[ée]o|hd|4k|explicit|radio edit|single version|remaster(ed)?[^)\]】]*|\d{4} remaster[^)\]】]*|feat\.?[^)\]】]*|ft\.?[^)\]】]*|with [^)\]】]*)[^)\]】]*[)\]】]").unwrap()
});
static Q_TRAILING: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?i)\s+(official\s+)?(music\s+)?(m/?v|video|audio|lyric video|visualizer)\s*$").unwrap());
static Q_QUOTED: LazyLock<Regex> = LazyLock::new(|| Regex::new("[\"“”«»'‘’]\\s*([^\"“”«»]{1,80}?)\\s*[\"“”«»'‘’]").unwrap());
static Q_DASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(.+?)\s+[-–—]\s+(.+)$").unwrap());
static Q_COUNT: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[\d.,\s  ]+\p{L}{0,4}\.?[\s  ]*(de[\s  ]+)?(lectures?|plays?|vues?|views?|écoutes?|streams?)$").unwrap()
});
static Q_PAREN: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*\([^)]*\)").unwrap());
static Q_TAILDASH: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s*[-–—]\s*$").unwrap());
static Q_SPACES: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"\s{2,}").unwrap());

pub mod query {
    use super::*;

    pub fn artist(t: &Track) -> String {
        let a = if Q_COUNT.is_match(t.artist.trim()) { "" } else { t.artist.as_str() };
        Q_PAREN.replace_all(a, "").trim().to_string()
    }

    pub fn title(track: &Track) -> String {
        let mut t = track.title.trim().to_string();
        let artist = norm_title(&artist(track));
        if let Some(m) = Q_QUOTED.captures(&t) {
            let whole = m.get(0).unwrap();
            let rest = format!("{}{}", &t[..whole.start()], &t[whole.end()..]);
            if (!artist.is_empty() && norm_title(&rest).contains(&artist)) || Q_TRAILING.is_match(&rest) || Q_NOISE.is_match(&rest) {
                t = cap(&m, 1).to_string();
            }
        }
        if let Some(m) = Q_DASH.captures(&t) {
            let left = norm_title(cap(&m, 1));
            if !artist.is_empty() && !left.is_empty() && (artist.contains(&left) || left.contains(&artist)) {
                t = cap(&m, 2).to_string();
            }
        }
        for _ in 0..3 {
            t = Q_NOISE.replace_all(&t, "").into_owned();
        }
        t = Q_TRAILING.replace(&t, "").into_owned();
        t = Q_TAILDASH.replace(&t, "").into_owned();
        t = Q_SPACES.replace_all(&t, " ").trim().to_string();
        if t.is_empty() { track.title.clone() } else { t }
    }

    pub fn clean(track: &Track) -> Track {
        Track { title: title(track), artist: artist(track), ..track.clone() }
    }
}

/// Opacité de fin de ligne du bandeau de paroles.
pub fn fade_alpha(lyrics: &Lyrics, index: usize, position_ms: i64) -> f32 {
    const MAX_ALPHA: f32 = 0.78;
    let Some(line) = lyrics.lines.get(index) else { return MAX_ALPHA };
    let end = lyrics.lines.get(index + 1).map(|l| l.time_ms).unwrap_or(line.time_ms + 5_000);
    let duration = (end - line.time_ms).max(1);
    let fade = ((duration as f64 * 0.28) as i64).clamp(160, 700);
    MAX_ALPHA * ((end - position_ms) as f32 / fade as f32).clamp(0.0, 1.0)
}
