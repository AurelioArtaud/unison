use serde_json::{Value, json};
use std::sync::{Arc, Mutex};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use unison_net::resolve::Resolver;

/// Un faux YouTube : refuse sans identifiant de visiteur, comme le vrai. Renvoie son adresse et les demandes reçues.
async fn youtube() -> (String, Arc<Mutex<Vec<Value>>>) {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}", listener.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<Value>>> = Default::default();
    let log = seen.clone();
    tokio::spawn(async move {
        while let Ok((mut socket, _)) = listener.accept().await {
            let log = log.clone();
            tokio::spawn(async move {
                let mut data = vec![];
                let body = loop {
                    let mut buf = [0u8; 4096];
                    let n = socket.read(&mut buf).await.unwrap();
                    if n == 0 {
                        return;
                    }
                    data.extend_from_slice(&buf[..n]);
                    let Some(end) = data.windows(4).position(|w| w == b"\r\n\r\n") else { continue };
                    let head = String::from_utf8_lossy(&data[..end]).to_lowercase();
                    let length: usize = head.lines().find_map(|l| l.strip_prefix("content-length: ")).unwrap().parse().unwrap();
                    if data.len() >= end + 4 + length {
                        break serde_json::from_slice::<Value>(&data[end + 4..end + 4 + length]).unwrap();
                    }
                };
                log.lock().unwrap().push(body.clone());
                let id = body["videoId"].as_str().unwrap();
                let known = body["context"]["client"]["visitorData"] == "v1";
                let status = if known && id != "gated000000" { "OK" } else { "LOGIN_REQUIRED" };
                let answer = json!({
                    "responseContext": { "visitorData": "v1" },
                    "playabilityStatus": { "status": status },
                    "videoDetails": { "videoId": id },
                    "streamingData": { "adaptiveFormats": [
                        { "itag": 251, "url": "https://example.com/opus" },
                        { "itag": 140, "url": "https://example.com/a?expire=4000000000", "contentLength": "1234" },
                    ] },
                })
                .to_string();
                let response = format!("HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{answer}", answer.len());
                socket.write_all(response.as_bytes()).await.unwrap();
            });
        }
    });
    (url, seen)
}

/// Sans yt-dlp : un titre qui devrait passer par lui échoue avec son absence.
fn resolver(url: &str) -> Resolver {
    Resolver::new("/nonexistent/yt-dlp").with_player_server(url)
}

#[tokio::test]
async fn the_stream_is_asked_directly_once_the_visitor_is_known() {
    let (url, seen) = youtube().await;
    let r = resolver(&url);
    let s = r.resolve("abcdefghijk").await.unwrap();
    assert_eq!((s.url.as_str(), s.itag.as_str(), s.content_length), ("https://example.com/a?expire=4000000000", "140", Some(1234)));
    assert_eq!(s.expires_at_ms, 4_000_000_000_000);
    assert_eq!(seen.lock().unwrap().len(), 2, "un refus, puis la demande avec l'identifiant reçu");
    r.resolve("lmnopqrstuv").await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3);
    r.resolve("abcdefghijk").await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), 3, "gardé en mémoire");
}

#[tokio::test]
async fn yt_dlp_takes_over_when_youtube_refuses_or_the_address_failed() {
    let (url, seen) = youtube().await;
    let r = resolver(&url);
    let missing = |e: unison_net::innertube::NetError| e.to_string().contains("yt-dlp introuvable");
    assert!(missing(r.resolve("gated000000").await.unwrap_err()));
    // Une adresse donnée en direct mais illisible : on ne la redemande pas de la même façon.
    r.resolve("abcdefghijk").await.unwrap();
    r.invalidate("abcdefghijk").await;
    let asked = seen.lock().unwrap().len();
    assert!(missing(r.resolve("abcdefghijk").await.unwrap_err()));
    assert_eq!(seen.lock().unwrap().len(), asked);
}

/// Une erreur de lecture quelconque (coupure réseau, décodage...) ne doit pas bannir la voie directe : seule une
/// adresse confirmée refusée (`invalidate`) le fait. `forget` ne fait qu'oublier l'adresse en mémoire.
#[tokio::test]
async fn a_generic_playback_error_does_not_distrust_the_direct_address() {
    let (url, seen) = youtube().await;
    let r = resolver(&url);
    r.resolve("abcdefghijk").await.unwrap();
    let asked = seen.lock().unwrap().len();

    // Erreur générique : on oublie l'adresse en cache, mais on retente la voie directe au prochain essai.
    r.forget("abcdefghijk").await;
    r.resolve("abcdefghijk").await.unwrap();
    assert_eq!(seen.lock().unwrap().len(), asked + 1, "la voie directe a bien été retentée, pas bannie");
}

/// Un faux yt-dlp : sans cookies il refuse un titre réservé aux adultes ; seul Firefox donne un compte qui peut le lire.
#[cfg(unix)]
fn fake_yt_dlp(dir: &std::path::Path, browsers: &[&str]) -> String {
    use std::os::unix::fs::PermissionsExt;
    let path = dir.join("yt-dlp");
    let ok = r#"{"url":"https://example.com/adult?expire=4000000000","format_id":"140","acodec":"mp4a.40.2","ext":"m4a","http_headers":{}}"#;
    let cases: String = browsers
        .iter()
        .map(|b| format!("  *\"--cookies-from-browser {b}\"*) echo '{ok}'; exit 0;;\n"))
        .collect();
    let script = format!(
        "#!/bin/sh\ncase \"$*\" in\n{cases}  *\"--cookies-from-browser\"*) echo 'ERROR: could not find cookies database' >&2; exit 1;;\n  *) echo 'ERROR: [youtube] x: Sign in to confirm your age. Use --cookies-from-browser' >&2; exit 1;;\nesac\n"
    );
    std::fs::write(&path, script).unwrap();
    std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o755)).unwrap();
    path.to_string_lossy().into()
}

#[cfg(unix)]
#[tokio::test]
async fn an_age_gated_track_is_opened_with_the_first_browser_that_works() {
    let (url, _) = youtube().await;
    let dir = std::env::temp_dir().join(format!("unison-fake-ytdlp-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let r = Resolver::new(fake_yt_dlp(&dir, &["firefox"])).with_player_server(&url);
    let s = r.resolve("gated000000").await.unwrap();
    assert_eq!(s.url, "https://example.com/adult?expire=4000000000");
    std::fs::remove_dir_all(&dir).ok();
}

#[cfg(unix)]
#[tokio::test]
async fn without_a_signed_in_browser_the_age_error_is_kept_for_the_caller() {
    let (url, _) = youtube().await;
    let dir = std::env::temp_dir().join(format!("unison-fake-ytdlp-none-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let r = Resolver::new(fake_yt_dlp(&dir, &[])).with_player_server(&url);
    let e = r.resolve("gated000000").await.unwrap_err().to_string();
    assert!(unison_net::resolve::is_age_gated(&e), "{e}");
    std::fs::remove_dir_all(&dir).ok();
}

#[test]
fn age_errors_are_told_apart_from_the_others() {
    use unison_net::resolve::is_age_gated;
    assert!(is_age_gated("yt-dlp : ERROR: [youtube] x: Sign in to confirm your age. Use --cookies-from-browser"));
    assert!(is_age_gated("ERROR: [youtube] x: Sorry, this content is age-restricted"));
    assert!(!is_age_gated("yt-dlp : ERROR: [youtube] x: Video unavailable"));
    assert!(!is_age_gated("yt-dlp introuvable (No such file or directory)"));
}
