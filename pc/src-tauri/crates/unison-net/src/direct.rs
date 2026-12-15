//! L'adresse du flux audio demandée directement à YouTube, sans lancer yt-dlp : environ 0,2 s au lieu de 2,5 s.
//!
//! On se présente comme le client « visionOS », que yt-dlp utilise lui aussi : ses adresses n'ont ni signature à
//! déchiffrer ni jeton anti-robot. YouTube peut changer cela à tout moment : toute réponse inattendue renvoie
//! `None`, et [`crate::resolve`] repasse alors par yt-dlp.
use crate::resolve::{ResolvedStream, expiry_of};
use serde_json::{Value, json};
use std::sync::Mutex;
use std::time::Duration;

const BASE: &str = "https://www.youtube.com";
const CLIENT_NAME: &str = "VISIONOS";
/// À reprendre de yt-dlp (`_base.py`, client `visionos`) si YouTube finit par refuser celle-ci.
const CLIENT_VERSION: &str = "1.02";
const USER_AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 15_7_3) AppleWebKit/605.1.15 (KHTML, like Gecko) Version/26.0 Safari/605.1.15";
/// Au-delà, mieux vaut passer à yt-dlp que d'attendre.
const TIMEOUT: Duration = Duration::from_secs(4);

pub(crate) struct Direct {
    http: reqwest::Client,
    base: String,
    /// Identifiant anonyme de visiteur, donné par YouTube à la première demande et exigé ensuite.
    visitor: Mutex<Option<String>>,
}

impl Direct {
    pub fn new(base: Option<&str>) -> Self {
        let http = reqwest::Client::builder().timeout(TIMEOUT).build().unwrap_or_default();
        Self { http, base: base.unwrap_or(BASE).into(), visitor: Default::default() }
    }

    /// Le flux audio (AAC, itag 140) du titre `id`, ou `None` s'il faut s'y prendre autrement.
    pub async fn lookup(&self, id: &str) -> Option<ResolvedStream> {
        loop {
            let visitor = self.visitor.lock().unwrap().clone();
            let answer = self.ask(id, visitor.as_deref()).await?;
            if let Some(stream) = read(&answer, id) {
                self.remember(&answer);
                return Some(stream);
            }
            // La toute première demande est refusée faute d'identifiant : on recommence avec celui reçu.
            if visitor.is_some() || !self.remember(&answer) {
                return None;
            }
        }
    }

    fn remember(&self, answer: &Value) -> bool {
        let Some(v) = answer["responseContext"]["visitorData"].as_str() else { return false };
        self.visitor.lock().unwrap().get_or_insert_with(|| v.into());
        true
    }

    async fn ask(&self, id: &str, visitor: Option<&str>) -> Option<Value> {
        let mut client = json!({
            "clientName": CLIENT_NAME, "clientVersion": CLIENT_VERSION, "deviceMake": "Apple", "deviceModel": "RealityDevice17,1",
            "userAgent": USER_AGENT, "osName": "visionOS", "osVersion": "26.5.23O471", "hl": "en",
        });
        if let Some(v) = visitor {
            client["visitorData"] = json!(v);
        }
        let body = json!({ "context": { "client": client }, "videoId": id, "contentCheckOk": true, "racyCheckOk": true });
        let mut request = self.http.post(format!("{}/youtubei/v1/player?prettyPrint=false", self.base)).header("User-Agent", USER_AGENT).json(&body);
        if let Some(v) = visitor {
            request = request.header("X-Goog-Visitor-Id", v);
        }
        request.send().await.ok()?.error_for_status().ok()?.json().await.ok()
    }
}

/// Le flux à lire dans la réponse, s'il est bien là et bien celui du titre demandé.
fn read(answer: &Value, id: &str) -> Option<ResolvedStream> {
    if answer["playabilityStatus"]["status"] != "OK" || answer["videoDetails"]["videoId"] != id {
        return None;
    }
    let format = answer["streamingData"]["adaptiveFormats"].as_array()?.iter().find(|f| f["itag"] == 140)?;
    let url = format["url"].as_str().filter(|u| !u.is_empty())?;
    Some(ResolvedStream {
        video_id: id.into(),
        url: url.into(),
        headers: vec![("User-Agent".into(), USER_AGENT.into())],
        itag: "140".into(),
        codec: "mp4a.40.2".into(),
        ext: "m4a".into(),
        expires_at_ms: expiry_of(url),
        content_length: format["contentLength"].as_str().and_then(|v| v.parse().ok()),
        loudness_db: None,
    })
}
