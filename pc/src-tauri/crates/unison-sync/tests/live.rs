//! Deux appareils d'un même compte face à un vrai serveur PostgREST chargé avec la migration Supabase.
//! Ignoré par défaut : il faut `SYNC_TEST_REST` (adresse du serveur) et `SYNC_TEST_TOKEN` (jeton d'un compte vide).
use std::sync::Arc;
use unison_core::model::Track;
use unison_library::Library;
use unison_net::account::Account;
use unison_sync::Syncer;

struct Device {
    library: Arc<Library>,
    sync: Syncer,
}

fn device(name: &str, rest: &str, token: &str) -> Device {
    let dir = std::env::temp_dir().join(format!("unison-sync-{}-{name}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let session = format!(
        r#"{{"userId":"00000000-0000-0000-0000-00000000000a","email":"a@b.fr","accessToken":"{token}","refreshToken":"r","expiresAt":99999999999999}}"#
    );
    std::fs::write(dir.join("account.json"), session).unwrap();
    let library = Arc::new(Library::in_memory().unwrap());
    let account = Arc::new(Account::with_server(dir.join("account.json"), "http://127.0.0.1:1", "k"));
    let sync = Syncer::with_server(account, library.clone(), dir.join("sync.json"), name.into(), rest.into(), "k".into());
    Device { library, sync }
}

fn track(id: &str) -> Track {
    Track { id: id.into(), title: format!("Titre {id}"), artist: "Artiste".into(), duration_ms: 200_000, ..Default::default() }
}

fn names(d: &Device) -> Vec<(String, Vec<String>)> {
    let mut v: Vec<_> = d.library.playlist_rows().unwrap().into_iter().map(|(_, n, _, t)| (n, t.into_iter().map(|t| t.id).collect())).collect();
    v.sort();
    v
}

fn favorites(d: &Device) -> Vec<String> {
    let mut v = d.library.favorite_ids().unwrap();
    v.sort();
    v
}

#[tokio::test]
#[ignore]
async fn two_devices_end_up_with_the_same_library() {
    let rest = std::env::var("SYNC_TEST_REST").unwrap();
    let token = std::env::var("SYNC_TEST_TOKEN").unwrap();
    let phone = device("phone", &rest, &token);
    let pc = device("pc", &rest, &token);

    phone.library.add_favorites(&[track("a")]).unwrap();
    phone.library.record_play(&track("a"), None, false).unwrap();
    let road = phone.library.create_playlist("Route").unwrap();
    phone.library.append_to_playlist(road, &[track("a"), track("b")]).unwrap();
    pc.library.add_favorites(&[track("c")]).unwrap();

    phone.sync.run().await.unwrap();
    let got = pc.sync.run().await.unwrap();
    assert_eq!((got.plays, got.favorites, got.playlists), (1, 1, 1));
    phone.sync.run().await.unwrap();
    assert_eq!(favorites(&phone), vec!["a", "c"]);
    assert_eq!(favorites(&pc), vec!["a", "c"]);
    assert_eq!(names(&pc), names(&phone));
    assert_eq!(pc.library.history(10).unwrap()[0].track.id, "a");

    // Une seconde synchro ne change plus rien et ne duplique rien.
    assert!(!pc.sync.run().await.unwrap().changed());
    assert!(!phone.sync.run().await.unwrap().changed());
    assert_eq!(pc.library.history(10).unwrap()[0].plays, 1);

    // Sur le PC : un favori retiré, la playlist renommée et réordonnée.
    pc.library.remove_favorite("a").unwrap();
    let pid = pc.library.playlist_rows().unwrap()[0].0;
    pc.library.write_playlist(Some(pid), "Voyage", 0, &[track("b"), track("a")]).unwrap();
    pc.sync.run().await.unwrap();
    phone.sync.run().await.unwrap();
    assert_eq!(favorites(&phone), vec!["c"]);
    assert_eq!(names(&phone), vec![("Voyage".to_string(), vec!["b".to_string(), "a".to_string()])]);

    // Reprise de lecture : le PC voit ce que joue le téléphone, mais pas le téléphone lui-même.
    let now = unison_sync::resume::Playing { track: track("b"), position_ms: 42_000, playing: false };
    phone.sync.publish_playback(&now, "téléphone").await.unwrap();
    let offer = pc.sync.remote_playback().await.unwrap().unwrap();
    assert_eq!((offer.track.id.as_str(), offer.position_ms, offer.device_name.as_str()), ("b", 42_000, "téléphone"));
    assert!(phone.sync.remote_playback().await.unwrap().is_none());

    // Le PC reprend l'écoute : le téléphone l'apprend, une seule fois.
    assert_eq!(phone.sync.taken_over(0).await.unwrap(), None);
    pc.sync.take_over("phone");
    pc.sync.publish_playback(&now, "PC").await.unwrap();
    let at = phone.sync.taken_over(0).await.unwrap().expect("reprise signalée");
    assert_eq!(phone.sync.taken_over(at).await.unwrap(), None);
    assert_eq!(pc.sync.taken_over(0).await.unwrap(), None);

    // Le favori revient, et la suppression de la playlist se propage.
    phone.library.add_favorites(&[track("a")]).unwrap();
    phone.library.delete_playlist(road).unwrap();
    phone.sync.run().await.unwrap();
    pc.sync.run().await.unwrap();
    assert_eq!(favorites(&pc), vec!["a", "c"]);
    assert!(names(&pc).is_empty());
}
