use unison_core::model::Track;
use unison_net::matcher::{best, queries, score};
use unison_net::saavn::*;

/// Réponse réduite de l'API ; l'adresse chiffrée est une vraie réponse du service.
const SEARCH: &str = r#"{"results":[
 {"token":"RSwBZzBzUl8","title":"My Queen","image":"https://c.saavncdn.com/973/a-150x150.jpg","isExplicit":false,
  "more_info":{"album":"Rap in India","duration":"183","artists":{"primary":[{"name":"KD DESIROCK"},{"name":"Swara"}]},
  "encrypted_media_url":"ID2ieOjCrwfgWvL5sXl4B1ImC5QfbsDyZGiofQNDGCw6X5mMVqGDckTY5vOYtzjvjroaPz6n8QcdQgof2qB6Lhw7tS9a8Gtq"}},
 {"token":"bad token","title":"x","more_info":{"encrypted_media_url":"a"}},
 {"token":"noUrl","title":"x","more_info":{}}
]}"#;

#[test]
fn parses_search_results() {
    let rows = parse_search(SEARCH).unwrap();
    assert_eq!(rows.len(), 1);
    let t = &rows[0].track;
    assert_eq!(t.id, "src:saavn::RSwBZzBzUl8");
    assert_eq!(t.artist, "KD DESIROCK, Swara");
    assert_eq!(t.duration_ms, 183_000);
    assert_eq!(t.cover, "https://c.saavncdn.com/973/a-500x500.jpg");
}

#[test]
fn decrypts_stream_address() {
    let url = decrypt(&parse_search(SEARCH).unwrap()[0].encrypted_url).unwrap();
    assert!(url.contains("saavncdn.com/") && url.ends_with(".mp4"), "{url}");
    assert!(decrypt("pas du base64 !").is_none());
    assert!(decrypt("AAAA").is_none());
}

#[test]
fn quality_changes_file_suffix() {
    assert_eq!(with_quality("https://a/b_96.mp4", 320), "https://a/b_320.mp4");
    assert_eq!(with_quality("https://a/b_320.mp4", LOW_KBPS), "https://a/b_96.mp4");
    assert_eq!(with_quality("https://a/b.mp4", 320), "https://a/b.mp4");
}

fn t(title: &str, artist: &str, secs: i64) -> Track {
    Track { id: title.into(), title: title.into(), artist: artist.into(), duration_ms: secs * 1000, ..Default::default() }
}

#[test]
fn matches_same_recording_only() {
    let want = t("Bohemian Rhapsody", "Queen", 354);
    assert!(score(&want, &t("Bohemian Rhapsody (Remastered 2011)", "Queen", 355)).is_some());
    assert!(score(&want, &t("Bohemian Rhapsody - Live", "Queen", 354)).is_none());
    assert!(score(&want, &t("Bohemian Rhapsody (Remix)", "Queen", 354)).is_none());
    assert!(score(&want, &t("Bohemian Rhapsody", "Panic! At The Disco", 354)).is_none());
    assert!(score(&want, &t("Bohemian Rhapsody", "Queen", 200)).is_none());
    assert!(score(&t("Déjà vu", "Beyoncé", 0), &t("Deja Vu", "Beyonce & Jay-Z", 240)).is_some());
    assert!(score(&t("Song (Radio Edit)", "A", 200), &t("Song", "A", 200)).is_some());
}

#[test]
fn picks_closest_candidate() {
    let want = t("Song", "A", 200);
    let found = best(&want, vec![t("Song", "A", 203), t("Song", "A", 200), t("Other", "A", 200)]).unwrap();
    assert_eq!(found.duration_ms, 200_000);
    assert!(best(&want, vec![t("Other", "A", 200)]).is_none());
}

#[test]
fn builds_fallback_query() {
    assert_eq!(queries(&t("Titre (feat. B)", "Jul, SCH & Naps", 0)), vec!["Titre (feat. B) Jul, SCH & Naps", "Jul Titre"]);
    assert_eq!(queries(&t("Song", "A", 0)), vec!["Song A", "A Song"]);
    assert_eq!(queries(&t("Song", "", 0)), vec!["Song"]);
}

#[tokio::test]
#[ignore = "réseau"]
async fn live_search_and_stream() {
    let hits = Saavn::new(reqwest::Client::new()).search("daft punk get lucky").await.unwrap();
    assert!(!hits.is_empty());
    // Certains fichiers du catalogue n'existent plus : au moins un des premiers résultats doit se lire.
    for hit in hits.iter().take(5) {
        let (_, token) = unison_net::addon::split_id(&hit.id).unwrap();
        // Un client neuf doit retrouver le titre par son jeton seul (titre rouvert après redémarrage).
        let info = Saavn::new(reqwest::Client::new()).stream(token, BEST_KBPS).await.unwrap();
        let r = reqwest::Client::new().get(info.url).header("Range", "bytes=0-1023").send().await.unwrap();
        if r.status().is_success() {
            return;
        }
    }
    panic!("aucun flux lisible");
}

#[test]
fn keeps_titles_that_start_with_or_contain_avec() {
    use unison_net::matcher::base_title;
    assert_eq!(base_title("Avec le temps"), "Avec le temps");
    assert_eq!(base_title("Dis-moi avec qui"), "Dis-moi avec qui");
    assert_eq!(base_title("Ma chanson - avec Jul"), "Ma chanson");
    assert_eq!(base_title("Ma chanson, avec Jul"), "Ma chanson");
    assert_eq!(base_title("Song feat. Someone"), "Song");
    assert_eq!(base_title("Song (feat. Someone)"), "Song");
    assert_eq!(base_title("Feat of Strength"), "Feat of Strength");
    assert!(unison_net::matcher::score(&t("Avec le temps", "Léo Ferré", 160), &t("Avec le temps", "Léo Ferré", 161)).is_some());
}
