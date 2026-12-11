//! Interprète les réponses de l'API interne de YouTube Music. On cherche les blocs connus où qu'ils
//! soient plutôt que de suivre des chemins figés : ça résiste aux remaniements de la page.
use regex::Regex;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::sync::LazyLock;
use unison_core::model::Track;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "lowercase")]
pub enum YtItem {
    Song(Track),
    #[serde(rename_all = "camelCase")]
    Album { browse_id: String, title: String, subtitle: String, thumbnail: String },
    #[serde(rename_all = "camelCase")]
    Artist { browse_id: String, title: String, subtitle: String, thumbnail: String },
    #[serde(rename_all = "camelCase")]
    Playlist { browse_id: String, title: String, subtitle: String, thumbnail: String },
}

impl YtItem {
    pub fn key(&self) -> String {
        match self {
            YtItem::Song(t) => format!("s:{}", t.id),
            YtItem::Album { browse_id, .. } => format!("a:{browse_id}"),
            YtItem::Artist { browse_id, .. } => format!("r:{browse_id}"),
            YtItem::Playlist { browse_id, .. } => format!("p:{browse_id}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct BrowseRef {
    pub browse_id: String,
    pub params: Option<String>,
    pub page_type: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Section {
    pub title: String,
    pub items: Vec<YtItem>,
    pub more: Option<BrowseRef>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CollectionPage {
    pub title: String,
    pub subtitle: String,
    pub info: String,
    pub thumbnail: String,
    pub artist: String,
    pub artist_id: Option<String>,
    pub is_album: bool,
    pub tracks: Vec<Track>,
    pub related: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct ArtistPage {
    pub name: String,
    pub thumbnail: String,
    pub listeners: String,
    pub description: String,
    pub sections: Vec<Section>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct SectionsPage {
    pub sections: Vec<Section>,
    pub continuation: Option<String>,
}

const SEPARATOR: &str = " • ";
const SECTION_KINDS: [&str; 4] = ["musicShelfRenderer", "musicCarouselShelfRenderer", "musicPlaylistShelfRenderer", "gridRenderer"];

static TIME_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^\d{1,2}(:\d{2}){1,2}$").unwrap());
static SIZE_RE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"=w\d+-h\d+[^/]*$").unwrap());
static COUNT_RE: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^[\d.,\s  ]+(k|m|md|mrd|b|mio|millions?|milliards?)?\.?[\s  ]*(de[\s  ]+)?(lectures?|plays?|vues?|views?|écoutes?|streams?|auditeurs?|listeners?|abonnés?|subscribers?)$").unwrap()
});

static NULL: Value = Value::Null;

// ---------- outils JSON ----------

fn g<'a>(v: &'a Value, k: &str) -> &'a Value {
    v.get(k).unwrap_or(&NULL)
}

fn s<'a>(v: &'a Value, k: &str) -> Option<&'a str> {
    v.get(k).and_then(Value::as_str)
}

fn arr(v: &Value) -> &[Value] {
    v.as_array().map(Vec::as_slice).unwrap_or(&[])
}

fn first_value(v: &Value) -> &Value {
    v.as_object().and_then(|o| o.values().next()).unwrap_or(&NULL)
}

fn runs(v: &Value) -> Vec<&Value> {
    arr(g(v, "runs")).iter().filter(|r| r.is_object()).collect()
}

fn text(v: &Value) -> String {
    if let Some(t) = s(v, "simpleText") {
        return t.to_string();
    }
    runs(v).iter().map(|r| s(r, "text").unwrap_or("")).collect()
}

fn walk<'a>(v: &'a Value, visit: &mut dyn FnMut(&'a str, &'a Value) -> bool) {
    match v {
        Value::Object(o) => {
            for (k, c) in o {
                if visit(k, c) {
                    walk(c, visit);
                }
            }
        }
        Value::Array(a) => {
            for c in a {
                walk(c, visit);
            }
        }
        _ => {}
    }
}

fn find_all<'a>(v: &'a Value, key: &str) -> Vec<&'a Value> {
    let mut out = vec![];
    walk(v, &mut |k, c| {
        if k == key && c.is_object() {
            out.push(c);
        }
        true
    });
    out
}

type Run = Value;

fn separator_run() -> Run {
    let mut m = Map::new();
    m.insert("text".into(), Value::String(SEPARATOR.into()));
    Value::Object(m)
}

fn groups(list: &[Run]) -> Vec<Vec<&Run>> {
    let mut out = vec![];
    let mut cur: Vec<&Run> = vec![];
    for r in list {
        if s(r, "text") == Some(SEPARATOR) {
            if !cur.is_empty() {
                out.push(std::mem::take(&mut cur));
            }
        } else {
            cur.push(r);
        }
    }
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

fn group_text(g: &[&Run]) -> String {
    g.iter().map(|r| s(r, "text").unwrap_or("")).collect()
}

// ---------- API publique ----------

pub fn search_items(root: &Value) -> Vec<YtItem> {
    sections(root).into_iter().flat_map(|s| s.items).collect()
}

pub fn suggestions(root: &Value) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for r in find_all(root, "searchSuggestionRenderer") {
        let t = text(g(r, "suggestion"));
        if !t.trim().is_empty() && !out.contains(&t) {
            out.push(t);
        }
    }
    out
}

pub fn sections_page(root: &Value) -> SectionsPage {
    SectionsPage {
        sections: sections(root).into_iter().filter(|s| !s.items.is_empty()).collect(),
        continuation: find_all(root, "nextContinuationData").iter().find_map(|c| s(c, "continuation").map(String::from)),
    }
}

pub fn sections(root: &Value) -> Vec<Section> {
    let mut out = vec![];
    walk(root, &mut |k, v| {
        if SECTION_KINDS.contains(&k) && v.is_object() {
            out.push(section(v));
            false
        } else {
            true
        }
    });
    out
}

fn section(sec: &Value) -> Section {
    let header = first_value(g(sec, "header"));
    let title_node = if g(sec, "title").is_null() { g(header, "title") } else { g(sec, "title") };
    let contents = if g(sec, "contents").is_null() { g(sec, "items") } else { g(sec, "contents") };
    let items = arr(contents)
        .iter()
        .filter_map(|c| {
            if !c.is_object() {
                return None;
            }
            if let Some(r) = c.get("musicResponsiveListItemRenderer") {
                row(r)
            } else {
                c.get("musicTwoRowItemRenderer").and_then(two_row)
            }
        })
        .collect();
    let more = runs(title_node).iter().find_map(|r| browse_ref(g(r, "navigationEndpoint")));
    Section { title: text(title_node), items, more }
}

pub fn radio(root: &Value, seed_id: &str) -> Vec<Track> {
    let mut seen = std::collections::HashSet::new();
    find_all(root, "playlistPanelVideoRenderer")
        .into_iter()
        .filter_map(panel_track)
        .filter(|t| t.id != seed_id && seen.insert(t.id.clone()))
        .collect()
}

pub fn related_id(root: &Value) -> Option<String> {
    find_all(root, "tabRenderer").iter().find_map(|tab| {
        s(g(g(tab, "endpoint"), "browseEndpoint"), "browseId").filter(|id| id.starts_with("MPTR")).map(String::from)
    })
}

pub fn seed(root: &Value, video_id: &str) -> Option<Track> {
    find_all(root, "playlistPanelVideoRenderer").into_iter().filter_map(panel_track).find(|t| t.id == video_id)
}

fn panel_track(r: &Value) -> Option<Track> {
    let id = s(r, "videoId")?.to_string();
    let title = text(g(r, "title"));
    if title.is_empty() {
        return None;
    }
    let owned: Vec<Run> = runs(g(r, "longBylineText")).into_iter().cloned().collect();
    let gr = groups(&owned);
    let mut artist = artist_of(&gr);
    if artist.is_empty() {
        artist = text(g(r, "shortBylineText"));
    }
    Some(Track {
        id,
        title,
        artist,
        album: album_of(&gr),
        cover: thumbnail(g(r, "thumbnail"), 544),
        duration_ms: parse_duration(&text(g(r, "lengthText"))),
        explicit: explicit(r),
    })
}

pub fn collection(root: &Value, browse_id: &str) -> CollectionPage {
    let header = find_all(root, "musicResponsiveHeaderRenderer")
        .into_iter()
        .next()
        .or_else(|| find_all(root, "musicDetailHeaderRenderer").into_iter().next());
    let h = header.unwrap_or(&NULL);
    let cover = thumbnail(g(h, "thumbnail"), 544);
    let title = text(g(h, "title"));
    let strap = g(h, "straplineTextOne");
    let artist = text(strap);
    let artist_id = runs(strap).iter().find_map(|r| browse_ref(g(r, "navigationEndpoint")).map(|b| b.browse_id));
    let is_album = !browse_id.starts_with("VL");
    let all = sections(root);
    let main_idx = all.iter().position(|s| s.items.iter().any(|i| matches!(i, YtItem::Song(_))));
    let tracks: Vec<Track> = main_idx
        .map(|i| &all[i])
        .map(|m| {
            m.items
                .iter()
                .filter_map(|i| if let YtItem::Song(t) = i { Some(t.clone()) } else { None })
                .map(|mut t| {
                    if t.artist.is_empty() {
                        t.artist = artist.clone();
                    }
                    if t.album.is_empty() && is_album {
                        t.album = title.clone();
                    }
                    if t.cover.is_empty() {
                        t.cover = cover.clone();
                    }
                    t
                })
                .collect()
        })
        .unwrap_or_default();
    let related = all
        .into_iter()
        .enumerate()
        .filter(|(i, s)| Some(*i) != main_idx && !s.items.is_empty() && !s.title.trim().is_empty())
        .map(|(_, s)| s)
        .collect();
    CollectionPage {
        title,
        subtitle: text(g(h, "subtitle")),
        info: text(g(h, "secondSubtitle")),
        thumbnail: cover,
        artist,
        artist_id,
        is_album,
        tracks,
        related,
    }
}

pub fn artist(root: &Value) -> ArtistPage {
    let header = ["musicImmersiveHeaderRenderer", "musicVisualHeaderRenderer", "musicResponsiveHeaderRenderer"]
        .iter()
        .find_map(|k| find_all(root, k).into_iter().next())
        .unwrap_or(&NULL);
    let thumb_node = if g(header, "thumbnail").is_null() { g(header, "foregroundThumbnail") } else { g(header, "thumbnail") };
    ArtistPage {
        name: text(g(header, "title")),
        thumbnail: thumbnail(thumb_node, 1080),
        listeners: text(g(header, "monthlyListenerCount")),
        description: text(g(header, "description")),
        sections: sections(root).into_iter().filter(|s| !s.items.is_empty()).collect(),
    }
}

// ---------- éléments ----------

fn ref_item(r: &BrowseRef, title: &str, subtitle: &str, thumb: &str) -> Option<YtItem> {
    let (browse_id, title, subtitle, thumbnail) =
        (r.browse_id.clone(), title.to_string(), subtitle.to_string(), thumb.to_string());
    if r.is_album() {
        Some(YtItem::Album { browse_id, title, subtitle, thumbnail })
    } else if r.is_artist() {
        Some(YtItem::Artist { browse_id, title, subtitle, thumbnail })
    } else if r.is_playlist() {
        Some(YtItem::Playlist { browse_id, title, subtitle, thumbnail })
    } else {
        None
    }
}

fn row(r: &Value) -> Option<YtItem> {
    if s(r, "musicItemRendererDisplayPolicy").is_some_and(|p| p.contains("GREY_OUT")) {
        return None;
    }
    let columns: Vec<&Value> = arr(g(r, "flexColumns")).iter().map(|c| g(first_value(c), "text")).collect();
    let title = text(columns.first().copied().unwrap_or(&NULL));
    if title.is_empty() {
        return None;
    }
    let mut detail: Vec<Run> = vec![];
    for c in columns.iter().skip(1) {
        detail.extend(runs(c).into_iter().cloned());
        detail.push(separator_run());
    }
    let gr = groups(&detail);
    let thumb = thumbnail(g(r, "thumbnail"), 544);

    if let Some(b) = browse_ref(g(r, "navigationEndpoint")) {
        let subtitle = gr.iter().map(|x| group_text(x)).collect::<Vec<_>>().join(SEPARATOR);
        return ref_item(&b, &title, &subtitle, &thumb);
    }

    let video_id = s(g(r, "playlistItemData"), "videoId")
        .map(String::from)
        .or_else(|| {
            runs(columns.first().copied().unwrap_or(&NULL)).iter().find_map(|x| video_id_of(g(x, "navigationEndpoint")))
        })
        .or_else(|| find_all(g(r, "overlay"), "watchEndpoint").iter().find_map(|w| s(w, "videoId").map(String::from)))?;
    let fixed: Vec<String> = arr(g(r, "fixedColumns")).iter().map(|c| text(g(first_value(c), "text"))).collect();
    let duration = fixed
        .into_iter()
        .chain(gr.iter().map(|x| group_text(x)))
        .find(|t| TIME_RE.is_match(t.trim()));
    Some(YtItem::Song(Track {
        id: video_id,
        title,
        artist: artist_of(&gr),
        album: album_of(&gr),
        cover: thumb,
        duration_ms: parse_duration(&duration.unwrap_or_default()),
        explicit: explicit(r),
    }))
}

fn two_row(r: &Value) -> Option<YtItem> {
    let title = text(g(r, "title"));
    if title.is_empty() {
        return None;
    }
    let owned: Vec<Run> = runs(g(r, "subtitle")).into_iter().cloned().collect();
    let gr = groups(&owned);
    let subtitle = text(g(r, "subtitle"));
    let thumb = thumbnail(g(r, "thumbnailRenderer"), 544);
    let nav = g(r, "navigationEndpoint");
    if let Some(b) = browse_ref(nav) {
        return ref_item(&b, &title, &subtitle, &thumb);
    }
    let id = video_id_of(nav)?;
    Some(YtItem::Song(Track { id, title, artist: artist_of(&gr), cover: thumb, explicit: explicit(r), ..Default::default() }))
}

pub fn is_count(t: &str) -> bool {
    COUNT_RE.is_match(t.trim())
}

fn artist_of(gr: &[Vec<&Run>]) -> String {
    let pick = gr
        .iter()
        .find(|x| x.iter().any(|r| browse_ref(g(r, "navigationEndpoint")).is_some_and(|b| b.is_artist())))
        .or_else(|| {
            gr.iter().find(|x| {
                let t = group_text(x);
                let t = t.trim();
                !t.is_empty()
                    && !TIME_RE.is_match(t)
                    && !is_count(t)
                    && !x.iter().any(|r| browse_ref(g(r, "navigationEndpoint")).is_some_and(|b| b.is_album()))
            })
        });
    pick.map(|x| group_text(x).trim().to_string()).unwrap_or_default()
}

fn album_of(gr: &[Vec<&Run>]) -> String {
    gr.iter()
        .flatten()
        .find(|r| browse_ref(g(r, "navigationEndpoint")).is_some_and(|b| b.is_album()))
        .and_then(|r| s(r, "text"))
        .unwrap_or("")
        .to_string()
}

fn explicit(r: &Value) -> bool {
    find_all(g(r, "badges"), "icon").iter().any(|i| s(i, "iconType") == Some("MUSIC_EXPLICIT_BADGE"))
        || {
            let mut found = false;
            walk(g(r, "badges"), &mut |k, v| {
                if k == "iconType" && v.as_str() == Some("MUSIC_EXPLICIT_BADGE") {
                    found = true;
                }
                true
            });
            found
        }
}

impl BrowseRef {
    fn is_album(&self) -> bool {
        self.page_type == "MUSIC_PAGE_TYPE_ALBUM" || self.page_type == "MUSIC_PAGE_TYPE_AUDIOBOOK"
    }
    fn is_artist(&self) -> bool {
        self.page_type == "MUSIC_PAGE_TYPE_ARTIST" || self.page_type == "MUSIC_PAGE_TYPE_USER_CHANNEL"
    }
    fn is_playlist(&self) -> bool {
        self.page_type == "MUSIC_PAGE_TYPE_PLAYLIST"
    }
}

fn browse_ref(nav: &Value) -> Option<BrowseRef> {
    let b = nav.get("browseEndpoint")?.as_object().map(|_| nav.get("browseEndpoint").unwrap())?;
    let id = s(b, "browseId")?;
    let page_type = s(g(g(b, "browseEndpointContextSupportedConfigs"), "browseEndpointContextMusicConfig"), "pageType").unwrap_or("");
    Some(BrowseRef { browse_id: id.into(), params: s(b, "params").map(String::from), page_type: page_type.into() })
}

fn video_id_of(nav: &Value) -> Option<String> {
    s(g(nav, "watchEndpoint"), "videoId").map(String::from)
}

pub fn thumbnail(node: &Value, size: u32) -> String {
    let mut best: Option<String> = None;
    walk(node, &mut |k, v| {
        if k == "thumbnails" && v.is_array() {
            if let Some(u) = arr(v).last().and_then(|t| s(t, "url")) {
                best = Some(u.to_string());
            }
            false
        } else {
            true
        }
    });
    best.map(|u| resize(&u, size)).unwrap_or_default()
}

pub fn resize(url: &str, size: u32) -> String {
    if (url.contains("googleusercontent.com") || url.contains("ggpht.com")) && SIZE_RE.is_match(url) {
        SIZE_RE.replace(url, format!("=w{size}-h{size}-l90-rj")).into_owned()
    } else {
        url.to_string()
    }
}

pub fn parse_duration(t: &str) -> i64 {
    let t = t.trim();
    if !TIME_RE.is_match(t) {
        return 0;
    }
    t.split(':').fold(0i64, |acc, p| acc * 60 + p.parse::<i64>().unwrap_or(0)) * 1000
}
