//! Retrouve le même enregistrement d'une source à l'autre, d'après le titre, l'artiste et la durée.
//! Les règles sont strictes (mêmes que sur Android) : mieux vaut lire YouTube Music qu'une autre version.
use regex::Regex;
use std::collections::BTreeSet;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};
use unison_core::model::Track;

const UNKNOWN_GAP_MS: i64 = 3_000;

static BRACKETS: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[(\[{][^)\]}]*[)\]}]").unwrap());
// « feat. X » jamais en tête de titre ; « avec X » seulement après un tiret ou une virgule,
// sinon « Avec le temps » serait vidé et « Dis-moi avec qui » tronqué.
static FEAT: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s(feat\.?|ft\.?|featuring)\s.*$").unwrap());
static FEAT_FR: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)(\s[-–]|,)\s*avec\s.*$").unwrap());
static ARTIST_SEP: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)\s*(,|&|;|/|\bx\b|\bfeat\.?|\bft\.?|\bfeaturing\b|\band\b|\bet\b)\s*").unwrap());
static NON_WORD: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"[^\p{L}\p{N}]+").unwrap());

pub fn normalize(s: &str) -> String {
    let plain: String = s.to_lowercase().nfkd().filter(|c| !is_combining_mark(*c)).collect();
    NON_WORD.replace_all(&plain, " ").trim().to_string()
}

/// Titre sans parenthèses, crochets, « feat. » ni suffixe « - … » ; casse et accents gardés.
pub fn base_title(title: &str) -> String {
    let t = BRACKETS.replace_all(title, " ");
    let t = FEAT.replace_all(&t, " ");
    let t = FEAT_FR.replace_all(&t, " ");
    let head = t.split(" - ").next().unwrap_or("");
    let kept = if head.trim().is_empty() { &t } else { head };
    kept.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// Premier artiste d'une liste (« Jul, SCH & Naps » → « Jul »).
pub fn main_artist(raw: &str) -> &str {
    ARTIST_SEP.split(raw).find(|a| !a.trim().is_empty()).unwrap_or("").trim()
}

/// Mots qui désignent une autre version du morceau, où qu'ils soient dans le titre.
fn version_words(title: &str) -> BTreeSet<&'static str> {
    let n = normalize(title);
    let words: Vec<&str> = n.split(' ').collect();
    let mut out = BTreeSet::new();
    for (i, w) in words.iter().enumerate() {
        let canonical = match *w {
            "remix" | "rmx" | "rework" | "bootleg" | "mashup" => "remix",
            "mix" => "mix",
            "live" | "concert" | "unplugged" => "live",
            "acoustic" | "acoustique" | "acustico" => "acoustic",
            "instrumental" => "instrumental",
            "karaoke" => "karaoke",
            "acapella" | "cappella" => "acapella",
            "cover" => "cover",
            "demo" => "demo",
            "edit" => "edit",
            "slowed" | "reverb" => "slowed",
            "nightcore" => "nightcore",
            "sped" => "sped up",
            "orchestral" => "orchestral",
            "piano" => "piano",
            _ => continue,
        };
        // « Radio edit » et « Original mix » ne changent pas l'enregistrement de référence.
        let before = i.checked_sub(1).map(|j| words[j]).unwrap_or("");
        if (canonical == "edit" && before == "radio") || (canonical == "mix" && matches!(before, "original" | "album" | "main")) {
            continue;
        }
        out.insert(canonical);
    }
    out
}

fn artists(raw: &str) -> Vec<String> {
    ARTIST_SEP.split(raw).map(normalize).filter(|a| !a.is_empty()).collect()
}

fn same_artist(a: &str, b: &str) -> bool {
    a == b || (a.chars().count().min(b.chars().count()) >= 4 && (a.contains(b) || b.contains(a)))
}

/// Écart (plus petit = meilleur) entre deux titres, ou `None` s'ils ne sont pas le même enregistrement.
pub fn score(a: &Track, b: &Track) -> Option<i64> {
    let clean = |t: &str| normalize(&base_title(t));
    let title = clean(&a.title);
    if title.is_empty() || title != clean(&b.title) || version_words(&a.title) != version_words(&b.title) {
        return None;
    }
    let (x, y) = (artists(&a.artist), artists(&b.artist));
    if !x.is_empty() && !y.is_empty() && !x.iter().any(|i| y.iter().any(|j| same_artist(i, j))) {
        return None;
    }
    let gap = if a.duration_ms > 0 && b.duration_ms > 0 {
        let gap = (a.duration_ms - b.duration_ms).abs();
        // 4 s d'écart acceptées, ou 2 % pour les titres longs.
        if gap > (a.duration_ms.max(b.duration_ms) / 50).max(4_000) {
            return None;
        }
        gap
    } else {
        UNKNOWN_GAP_MS
    };
    // Départage : durée la plus proche, puis titre complet identique.
    Some(gap + if normalize(&a.title) == normalize(&b.title) { 0 } else { 500 })
}

/// Le meilleur candidat pour `target`, ou `None` si aucun n'est assez sûr.
pub fn best(target: &Track, candidates: Vec<Track>) -> Option<Track> {
    candidates.into_iter().filter_map(|c| score(target, &c).map(|s| (s, c))).min_by_key(|(s, _)| *s).map(|(_, c)| c)
}

/// Requêtes à essayer : certains moteurs ne trouvent un titre qu'avec l'artiste principal et le titre court.
pub fn queries(t: &Track) -> Vec<String> {
    let full = format!("{} {}", t.title, t.artist).trim().to_string();
    let short = format!("{} {}", main_artist(&t.artist), base_title(&t.title)).trim().to_string();
    if full.to_lowercase() == short.to_lowercase() { vec![full] } else { vec![full, short] }
}
