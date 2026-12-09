//! Import de listes de titres au format CSV : délimiteur et colonnes détectés.
use crate::lyrics::norm_title;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    pub title: String,
    pub artist: String,
}

pub fn parse_rows(text: &str, delim: char) -> Vec<Vec<String>> {
    let mut rows = vec![];
    let mut row: Vec<String> = vec![];
    let mut field = String::new();
    let mut quoted = false;
    let mut chars = text.trim_start_matches('\u{feff}').chars().peekable();
    while let Some(c) = chars.next() {
        if quoted {
            if c == '"' {
                if chars.peek() == Some(&'"') {
                    field.push('"');
                    chars.next();
                } else {
                    quoted = false;
                }
            } else {
                field.push(c);
            }
        } else if c == '"' && field.is_empty() {
            quoted = true;
        } else if c == delim {
            row.push(std::mem::take(&mut field));
        } else if c == '\n' || c == '\r' {
            if c == '\r' && chars.peek() == Some(&'\n') {
                chars.next();
            }
            row.push(std::mem::take(&mut field));
            if row.iter().any(|f| !f.trim().is_empty()) {
                rows.push(std::mem::take(&mut row));
            } else {
                row.clear();
            }
        } else {
            field.push(c);
        }
    }
    row.push(field);
    if row.iter().any(|f| !f.trim().is_empty()) {
        rows.push(row);
    }
    rows
}

fn detect_delim(text: &str) -> char {
    let head: String = text.lines().take(5).collect::<Vec<_>>().join("\n");
    [',', ';', '\t'].into_iter().max_by_key(|d| head.matches(*d).count()).unwrap_or(',')
}

const TITLE: &[&str] = &["track name", "track", "title", "titre", "name", "nom", "song", "chanson", "track_name"];
const ARTIST: &[&str] = &["artist name(s)", "artist name", "artist", "artiste", "artistes", "artists", "artist_name"];

pub fn parse(text: &str) -> Vec<Entry> {
    let rows = parse_rows(text, detect_delim(text));
    let Some(first) = rows.first() else { return vec![] };
    let low: Vec<String> = first.iter().map(|h| h.trim().to_lowercase()).collect();
    let find = |names: &[&str]| names.iter().find_map(|n| low.iter().position(|h| h == n));
    let (ti, ai, skip) = match (find(TITLE), find(ARTIST)) {
        (Some(t), a) => (t, a, 1),
        _ => (0, if first.len() > 1 { Some(1) } else { None }, 0),
    };
    rows.iter()
        .skip(skip)
        .filter_map(|r| {
            let title = r.get(ti)?.trim().to_string();
            if title.is_empty() {
                return None;
            }
            let artist = ai.and_then(|i| r.get(i)).map(|a| a.split([';', ',']).next().unwrap_or("").trim().to_string()).unwrap_or_default();
            Some(Entry { title, artist })
        })
        .collect()
}

/// Note de ressemblance entre un titre demandé et un résultat (0 à 100).
pub fn score(want: &Entry, title: &str, artist: &str) -> u32 {
    let (wt, wa) = (norm_title(&want.title), norm_title(&want.artist));
    let (t, a) = (norm_title(title), norm_title(artist));
    let mut s = 0;
    if !wt.is_empty() && t == wt {
        s += 60;
    } else if !wt.is_empty() && (t.contains(&wt) || wt.contains(&t)) && !t.is_empty() {
        s += 35;
    }
    if wa.is_empty() {
        s += 20;
    } else if !a.is_empty() && (a.contains(&wa) || wa.contains(&a)) {
        s += 40;
    }
    s
}
