use unison_net::update::*;

#[test]
fn compares_versions() {
    assert!(is_newer("0.2.0", "0.1.0"));
    assert!(is_newer("v0.10.0", "0.9.9"));
    assert!(is_newer("1.0.1", "1.0"));
    assert!(!is_newer("0.1.0", "0.1.0"));
    assert!(!is_newer("0.1", "0.1.0"));
    assert!(!is_newer("0.0.9", "0.1.0"));
    assert!(!is_newer("0.1.0-beta", "0.1.0"));
}

const HASH: &str = "0429218966f227cdf62c114e100ed905eaa89279a58f615de8b70e7550836fc7";

fn release(url: &str, digest: &str, flags: &str) -> String {
    format!(
        r#"{{"tag_name":"v0.2.0",{flags}"body":" Nouveautés ","html_url":"https://github.com/LuckyTheCookie/unison/releases/tag/v0.2.0",
        "assets":[{{"name":"Unison_0.2.0_amd64.deb","browser_download_url":"x"}},
        {{"name":"Unison_0.2.0_amd64.AppImage","size":12,"browser_download_url":"{url}","digest":"{digest}"}},
        {{"name":"Unison_0.2.0_x64-setup.exe","size":34,"browser_download_url":"{SETUP}","digest":"sha256:{HASH}"}}]}}"#
    )
}

const GOOD: &str = "https://github.com/LuckyTheCookie/unison/releases/download/v0.2.0/Unison_0.2.0_amd64.AppImage";
const SETUP: &str = "https://github.com/LuckyTheCookie/unison/releases/download/v0.2.0/Unison_0.2.0_x64-setup.exe";

#[test]
fn reads_release_and_appimage() {
    let r = parse_release(&release(GOOD, &format!("sha256:{HASH}"), "")).unwrap();
    assert_eq!((r.version.as_str(), r.notes.as_str()), ("0.2.0", "Nouveautés"));
    assert_eq!(r.appimage, Some(Asset { url: GOOD.into(), sha256: HASH.into(), size: 12 }));
    assert_eq!(r.windows, Some(Asset { url: SETUP.into(), sha256: HASH.into(), size: 34 }));
    assert_eq!(r.installer(), if cfg!(windows) { r.windows.as_ref() } else { r.appimage.as_ref() });
}

#[test]
fn refuses_untrusted_or_unverifiable_downloads() {
    let elsewhere = release("https://example.com/Unison.AppImage", &format!("sha256:{HASH}"), "");
    assert_eq!(parse_release(&elsewhere).unwrap().appimage, None);
    assert_eq!(parse_release(&release(GOOD, "", "")).unwrap().appimage, None);
}

#[test]
fn ignores_drafts_and_prereleases() {
    assert!(parse_release(&release(GOOD, "", r#""draft":true,"#)).is_none());
    assert!(parse_release(&release(GOOD, "", r#""prerelease":true,"#)).is_none());
    assert!(parse_release(r#"{"message":"Not Found"}"#).is_none());
}

#[tokio::test]
#[ignore = "réseau"]
async fn live_latest() {
    latest().await.unwrap();
}

/// Sert `body` une fois en HTTP local.
async fn serve(body: &'static [u8]) -> String {
    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let url = format!("http://{}/f", l.local_addr().unwrap());
    tokio::spawn(async move {
        let (mut s, _) = l.accept().await.unwrap();
        let _ = s.read(&mut [0; 2048]).await;
        let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", body.len());
        s.write_all(head.as_bytes()).await.unwrap();
        s.write_all(body).await.unwrap();
    });
    url
}

#[tokio::test]
async fn replaces_file_only_when_hash_matches() {
    // SHA-256 de « nouvelle version ».
    use sha2::Digest;
    let good: String = sha2::Sha256::digest(b"nouvelle version").iter().map(|b| format!("{b:02x}")).collect();
    let dir = std::env::temp_dir().join(format!("unison-update-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let app = dir.join("Unison.AppImage");
    std::fs::write(&app, "ancienne").unwrap();

    let bad = Asset { url: serve(b"nouvelle version").await, sha256: HASH.into(), size: 0 };
    assert!(replace_with(&bad, &app, |_| {}).await.is_err());
    assert_eq!(std::fs::read_to_string(&app).unwrap(), "ancienne");
    assert!(!dir.join("Unison.AppImage.new").exists());

    let ok = Asset { url: serve(b"nouvelle version").await, sha256: good, size: 0 };
    replace_with(&ok, &app, |_| {}).await.unwrap();
    assert_eq!(std::fs::read_to_string(&app).unwrap(), "nouvelle version");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(std::fs::metadata(&app).unwrap().permissions().mode() & 0o111, 0o111);
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn picks_the_newest_release_that_has_an_appimage() {
    // v2.18.0 : correctif Android seul, sans paquet PC ; pc-v0.9.0 : ancien format de tag, ignoré.
    let android_only = r#"{"tag_name":"v2.18.0","html_url":"https://github.com/LuckyTheCookie/unison/releases/tag/v2.18.0","assets":[{"name":"Unison-v2.18.0.apk","browser_download_url":"x"}]}"#;
    let old = r#"{"tag_name":"pc-v0.9.0","html_url":"https://github.com/LuckyTheCookie/unison/releases/tag/pc-v0.9.0","assets":[]}"#;
    let both = release(GOOD, &format!("sha256:{HASH}"), "");
    let r = pick_release(&format!("[{android_only},{old},{both}]")).unwrap();
    assert_eq!(r.version, "0.2.0");
    assert!(r.appimage.is_some());
    assert!(parse_release(old).is_none());
    assert!(pick_release(&format!("[{android_only}]")).is_none());
}

#[test]
fn skips_releases_without_a_package_for_this_system() {
    // v0.3.0 n'a que l'AppImage : sous Windows on garde v0.2.0, qui a aussi l'installateur.
    let linux_only = r#"{"tag_name":"v0.3.0","html_url":"https://github.com/LuckyTheCookie/unison/releases/tag/v0.3.0","assets":[
        {"name":"Unison_0.3.0_amd64.AppImage","size":12,"browser_download_url":"https://github.com/LuckyTheCookie/unison/releases/download/v0.3.0/Unison_0.3.0_amd64.AppImage","digest":"sha256:0429218966f227cdf62c114e100ed905eaa89279a58f615de8b70e7550836fc7"}]}"#;
    let both = release(GOOD, &format!("sha256:{HASH}"), "");
    let r = pick_release(&format!("[{linux_only},{both}]")).unwrap();
    assert_eq!(r.version, if cfg!(windows) { "0.2.0" } else { "0.3.0" });
}
