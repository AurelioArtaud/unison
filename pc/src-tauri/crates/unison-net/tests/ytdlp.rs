use unison_net::ytdlp::pick_asset;

const HASH: &str = "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef";

fn release(url: &str, digest: &str) -> String {
    format!(r#"{{"assets":[{{"name":"yt-dlp_linux","browser_download_url":"{url}","digest":"{digest}","size":123}},{{"name":"other","browser_download_url":"{url}","digest":"{digest}"}}]}}"#)
}

#[test]
fn the_asset_is_read_with_its_checksum() {
    let url = "https://github.com/yt-dlp/yt-dlp/releases/download/2026.08.19/yt-dlp_linux";
    let a = pick_asset(&release(url, &format!("sha256:{HASH}")), "yt-dlp_linux").unwrap();
    assert_eq!((a.url.as_str(), a.sha256.as_str(), a.size), (url, HASH, 123));
    assert!(pick_asset(&release(url, &format!("sha256:{HASH}")), "yt-dlp.exe").is_none());
}

#[test]
fn an_asset_without_checksum_or_from_elsewhere_is_refused() {
    let good = "https://github.com/yt-dlp/yt-dlp/releases/download/x/yt-dlp_linux";
    assert!(pick_asset(&release(good, ""), "yt-dlp_linux").is_none());
    assert!(pick_asset(&release(good, "sha256:abc"), "yt-dlp_linux").is_none());
    assert!(pick_asset(&release("https://evil.example/yt-dlp_linux", &format!("sha256:{HASH}")), "yt-dlp_linux").is_none());
}

/// Réseau : sans yt-dlp dans le PATH, la dernière version est téléchargée, vérifiée, et se lance.
#[tokio::test]
#[ignore]
async fn live_download_when_missing() {
    let dir = std::env::temp_dir().join(format!("unison-ytdlp-live-{}", std::process::id()));
    let bin = unison_net::ytdlp::ensure("yt-dlp", &dir).await.unwrap();
    assert!(bin.starts_with(dir.to_str().unwrap()), "{bin}");
    assert!(unison_net::ytdlp::runs(&bin).await);
    std::fs::remove_dir_all(&dir).ok();
}
