use unison_net::innertube::{InnerTube, SearchFilter};
use unison_net::parser::YtItem;

#[tokio::test]
#[ignore = "réseau"]
async fn live_catalog() {
    let yt = InnerTube::new("FR", "fr").unwrap();
    let songs = yt.search("daft punk around the world", SearchFilter::Songs).await.unwrap();
    println!("{} songs", songs.len());
    for i in songs.iter().take(3) { println!("{i:?}"); }
    assert!(songs.iter().any(|i| matches!(i, YtItem::Song(_))));
    let albums = yt.search("random access memories", SearchFilter::Albums).await.unwrap();
    println!("{:?}", albums.first());
    assert!(!albums.is_empty());
    if let Some(YtItem::Album { browse_id, .. }) = albums.first() {
        let page = yt.collection(browse_id).await.unwrap();
        println!("{} / {} / {} tracks", page.title, page.artist, page.tracks.len());
        assert!(!page.tracks.is_empty());
    }
    let home = yt.home().await.unwrap();
    println!("home: {} sections", home.len());
    assert!(!home.is_empty());
    let sugg = yt.suggestions("dafu").await.unwrap();
    println!("{sugg:?}");
}

#[tokio::test]
#[ignore = "réseau"]
async fn live_resolve() {
    let r = unison_net::resolve::Resolver::new("yt-dlp");
    let s = r.resolve("Jb6gcoR266U").await.unwrap();
    println!("{} {} {:?} exp={}", s.itag, s.codec, s.content_length, s.expires_at_ms);
    assert_eq!(s.itag, "140");
    let again = r.resolve("Jb6gcoR266U").await.unwrap();
    assert_eq!(again.url, s.url);
}
