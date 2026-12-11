use unison_core::lyrics::*;
use unison_core::model::Track;

#[test]
fn lrc_basic_and_offset() {
    let l = lrc::parse("[offset:100]\n[00:01.00]Hello world\n[00:03.50][00:10.00]Again\n");
    assert_eq!(l.len(), 3);
    assert_eq!(l[0].time_ms, 900);
    assert_eq!(l[0].text, "Hello world");
    assert_eq!(l[2].time_ms, 9_900);
}

#[test]
fn lrc_enhanced_words() {
    let l = lrc::parse("[00:12.00]<00:12.00>Un <00:12.40>mot <00:12.90>");
    let w = l[0].words.as_ref().unwrap();
    assert_eq!(w.len(), 2);
    assert_eq!(w[0].text, "Un ");
    assert_eq!(w[1].start_ms, 12_400);
    assert_eq!(l[0].text, "Un mot");
}

#[test]
fn yrc_words() {
    let l = lrc::parse_yrc("[1000,2000](1000,500,0)Hel(1500,500,0)lo (2000,1000,0)you\n{\"t\":0}");
    assert_eq!(l.len(), 1);
    assert_eq!(l[0].text, "Hello you");
    assert_eq!(l[0].words.as_ref().unwrap().len(), 3);
}

#[test]
fn estimate_fills_words_and_interludes() {
    let lyr = Lyrics { lines: vec![LyricLine::plain(10_000, "one two"), LyricLine::plain(30_000, "three")], synced: true, source: "t".into(), word_synced: false };
    let done = karaoke::with_interludes(karaoke::complete(lyr));
    assert!(done.lines.iter().any(|l| l.text.is_empty()));
    assert_eq!(done.lines[0].text, "");
    let w = done.lines[1].words.as_ref().unwrap();
    assert_eq!(w.iter().map(|x| x.text.as_str()).collect::<String>(), "one two");
}

#[test]
fn title_cleanup() {
    let t = |title: &str, artist: &str| Track { id: "x".into(), title: title.into(), artist: artist.into(), ..Default::default() };
    assert_eq!(query::title(&t("Daft Punk - One More Time (Official Video)", "Daft Punk")), "One More Time");
    assert_eq!(query::title(&t("Song [Lyrics]", "A")), "Song");
    assert_eq!(query::artist(&t("x", "KATSEYE (캣츠아이)")), "KATSEYE");
    assert_eq!(norm_title("Café (Remastered 2011)"), "cafe");
}

#[test]
fn index_at_binary_search() {
    let l = Lyrics { lines: vec![LyricLine::plain(1000, "a"), LyricLine::plain(2000, "b")], synced: true, source: "t".into(), word_synced: false };
    assert_eq!(l.index_at(500), -1);
    assert_eq!(l.index_at(1500), 0);
    assert_eq!(l.index_at(9000), 1);
}

#[test]
fn csv_detects_columns_and_scores() {
    use unison_core::csv_import::*;
    let e = parse("\u{feff}Track Name;Artist Name(s);Album\n\"Hello, World\";\"A;B\";X\nSong;C;Y\n");
    assert_eq!(e.len(), 2);
    assert_eq!(e[0], Entry { title: "Hello, World".into(), artist: "A".into() });
    let plain = parse("One More Time,Daft Punk\nAround the World,Daft Punk");
    assert_eq!(plain.len(), 2);
    assert!(score(&plain[0], "One More Time", "Daft Punk") > score(&plain[0], "One More Time (Live)", "Other"));
}
