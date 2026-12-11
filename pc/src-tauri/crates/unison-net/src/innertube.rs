use crate::parser::{self, ArtistPage, CollectionPage, Section, SectionsPage, YtItem};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use unison_core::model::Track;

const BASE: &str = "https://music.youtube.com/youtubei/v1";
const KEY: &str = "AIzaSyC9XL3ZjWddXya6X74dJoCTL-WEYFDNX30";
const CLIENT_VERSION: &str = "1.20250310.01.00";
const UA: &str = "Mozilla/5.0 (X11; Linux x86_64; rv:128.0) Gecko/20100101 Firefox/128.0";
const MAX_BODY: usize = 4 * 1024 * 1024;

#[derive(Debug, thiserror::Error)]
pub enum NetError {
    #[error("réseau : {0}")]
    Http(#[from] reqwest::Error),
    #[error("réponse trop volumineuse")]
    TooLarge,
    #[error("réponse illisible : {0}")]
    Json(#[from] serde_json::Error),
    #[error("{0}")]
    Other(String),
}

pub type Result<T> = std::result::Result<T, NetError>;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum SearchFilter {
    Songs,
    Albums,
    Artists,
    Playlists,
}

impl SearchFilter {
    pub fn params(self) -> &'static str {
        match self {
            SearchFilter::Songs => "EgWKAQIIAWoKEAkQBRAKEAMQBA%3D%3D",
            SearchFilter::Albums => "EgWKAQIYAWoKEAkQChAFEAMQBA%3D%3D",
            SearchFilter::Artists => "EgWKAQIgAWoKEAkQChAFEAMQBA%3D%3D",
            SearchFilter::Playlists => "EgeKAQQoAEABagoQAxAEEAoQCRAF",
        }
    }
}

#[derive(Clone)]
pub struct InnerTube {
    http: reqwest::Client,
    gl: String,
    hl: String,
}

impl InnerTube {
    pub fn new(gl: &str, hl: &str) -> Result<Self> {
        let http = reqwest::Client::builder()
            .user_agent(UA)
            .timeout(std::time::Duration::from_secs(20))
            .build()?;
        Ok(Self { http, gl: gl.into(), hl: hl.into() })
    }

    pub fn http(&self) -> &reqwest::Client {
        &self.http
    }

    fn context(&self) -> Value {
        json!({"client": {"clientName": "WEB_REMIX", "clientVersion": CLIENT_VERSION, "hl": self.hl, "gl": self.gl}})
    }

    async fn post(&self, endpoint: &str, mut body: Value, query: &str) -> Result<Value> {
        body["context"] = self.context();
        let url = format!("{BASE}/{endpoint}?prettyPrint=false&key={KEY}{query}");
        let resp = self
            .http
            .post(url)
            .header("Origin", "https://music.youtube.com")
            .header("Referer", "https://music.youtube.com/")
            .header("X-Goog-Visitor-Id", "")
            .json(&body)
            .send()
            .await?
            .error_for_status()?;
        let bytes = resp.bytes().await?;
        if bytes.len() > MAX_BODY {
            return Err(NetError::TooLarge);
        }
        Ok(serde_json::from_slice(&bytes)?)
    }

    pub async fn search_raw(&self, q: &str, params: Option<&str>) -> Result<Value> {
        let mut b = json!({"query": q});
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        self.post("search", b, "").await
    }

    pub async fn suggestions_raw(&self, input: &str) -> Result<Value> {
        self.post("music/get_search_suggestions", json!({"input": input}), "").await
    }

    pub async fn browse_raw(&self, browse_id: &str, params: Option<&str>) -> Result<Value> {
        let mut b = json!({"browseId": browse_id});
        if let Some(p) = params {
            b["params"] = json!(p);
        }
        self.post("browse", b, "").await
    }

    pub async fn browse_continuation_raw(&self, token: &str) -> Result<Value> {
        let q = format!("&ctoken={t}&continuation={t}&type=next", t = urlenc(token));
        self.post("browse", json!({}), &q).await
    }

    pub async fn next_raw(&self, video_id: &str, playlist_id: Option<&str>) -> Result<Value> {
        let mut b = json!({"videoId": video_id, "isAudioOnly": true});
        if let Some(p) = playlist_id {
            b["playlistId"] = json!(p);
        }
        self.post("next", b, "").await
    }

    // ---- API typée ----

    pub async fn search(&self, query: &str, filter: SearchFilter) -> Result<Vec<YtItem>> {
        let v = self.search_raw(query, Some(filter.params())).await?;
        Ok(parser::search_items(&v))
    }

    pub async fn suggestions(&self, input: &str) -> Result<Vec<String>> {
        Ok(parser::suggestions(&self.suggestions_raw(input).await?))
    }

    pub async fn home(&self) -> Result<Vec<Section>> {
        let charts = self.browse_raw("FEmusic_charts", None);
        let main = async {
            let mut out = vec![];
            let mut page: SectionsPage = parser::sections_page(&self.browse_raw("FEmusic_home", None).await?);
            out.extend(page.sections.clone());
            for _ in 0..2 {
                let Some(tok) = page.continuation.clone() else { break };
                match self.browse_continuation_raw(&tok).await {
                    Ok(v) => {
                        page = parser::sections_page(&v);
                        out.extend(page.sections.clone());
                    }
                    Err(_) => break,
                }
            }
            Ok::<_, NetError>(out)
        };
        let (main, charts) = futures::join!(main, charts);
        let mut out = main?;
        if let Ok(c) = charts {
            out.extend(parser::sections(&c).into_iter().filter(|s| !s.items.is_empty() && !s.title.trim().is_empty()));
        }
        let mut seen = std::collections::HashSet::new();
        Ok(out.into_iter().filter(|s| !s.title.trim().is_empty() && seen.insert(s.title.clone())).collect())
    }

    pub async fn collection(&self, browse_id: &str) -> Result<CollectionPage> {
        Ok(parser::collection(&self.browse_raw(browse_id, None).await?, browse_id))
    }

    pub async fn artist(&self, browse_id: &str) -> Result<ArtistPage> {
        Ok(parser::artist(&self.browse_raw(browse_id, None).await?))
    }

    pub async fn browse(&self, browse_id: &str, params: Option<&str>) -> Result<Vec<Section>> {
        let v = self.browse_raw(browse_id, params).await?;
        Ok(parser::sections(&v).into_iter().filter(|s| !s.items.is_empty()).collect())
    }

    pub async fn radio(&self, video_id: &str) -> Result<Vec<Track>> {
        let v = self.next_raw(video_id, Some(&format!("RDAMVM{video_id}"))).await?;
        Ok(parser::radio(&v, video_id))
    }

    pub async fn related(&self, video_id: &str) -> Result<Vec<Section>> {
        let v = self.next_raw(video_id, None).await?;
        match parser::related_id(&v) {
            Some(id) => self.browse(&id, None).await,
            None => Ok(vec![]),
        }
    }

    pub async fn track(&self, video_id: &str) -> Result<Option<Track>> {
        let v = self.next_raw(video_id, None).await?;
        Ok(parser::seed(&v, video_id))
    }
}

fn urlenc(s: &str) -> String {
    s.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}
