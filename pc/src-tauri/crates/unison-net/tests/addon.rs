use unison_net::addon::*;

#[test]
fn base_validation() {
    assert_eq!(check_base("example.com/api/manifest.json/").unwrap(), "https://example.com/api");
    assert!(check_base("http://example.com").is_err());
    assert!(check_base("https://user:pw@example.com").is_err());
    assert!(check_base("https://localhost:8080").is_err());
    assert!(check_base("https://192.168.1.5").is_err());
    assert!(check_base("https://[::1]").is_err());
}

#[test]
fn manifest_and_search() {
    let m = parse_manifest(r#"{"id":"saavn","name":"Saavn","resources":["search","stream"]}"#).unwrap();
    assert_eq!((m.id.as_str(), m.name.as_str()), ("saavn", "Saavn"));
    assert!(parse_manifest(r#"{"modules":[]}"#).is_err());
    assert!(parse_manifest(r#"{"id":"x","resources":["stream"]}"#).is_err());
    let t = parse_search(r#"{"tracks":[{"id":"1","title":"A","artist":["X","Y"],"duration":61,"artworkURL":"https://i/x.jpg"},{"id":"1","title":"dup"},{"id":"..","title":"bad"},{"title":"noid"}]}"#, "cfg").unwrap();
    assert_eq!(t.len(), 1);
    assert_eq!(t[0].id, "src:cfg::1");
    assert_eq!(t[0].artist, "X, Y");
    assert_eq!(t[0].duration_ms, 61_000);
    assert_eq!(split_id(&t[0].id), Some(("cfg", "1")));
}

#[test]
fn stream_rules() {
    let s = parse_stream(r#"{"url":"https://cdn.example.com/a.flac","codec":"FLAC","headers":{"Referer":"https://x","Cookie":"no"}}"#).unwrap();
    assert_eq!(s.codec, "flac");
    assert_eq!(s.headers.len(), 1);
    assert!(parse_stream(r#"{"url":"http://cdn.example.com/a.mp3"}"#).is_err());
    assert!(parse_stream(r#"{"url":"https://10.0.0.1/a.mp3"}"#).is_err());
    assert!(parse_stream(r#"{"url":"https://cdn.example.com/a.m3u8"}"#).is_err());
    assert!(parse_stream(r#"{"url":"https://cdn.example.com/a.mp3","drm":true}"#).is_err());
}
