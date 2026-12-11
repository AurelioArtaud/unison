use unison_core::frecency::PlayContext;
use unison_core::model::Track;
use unison_library::*;

fn t(id: &str) -> Track {
    Track { id: id.into(), title: format!("T {id}"), artist: "Art".into(), album: "Alb".into(), cover: "c".into(), duration_ms: 1000, explicit: false }
}

#[test]
fn favorites_toggle() {
    let l = Library::in_memory().unwrap();
    assert!(l.toggle_favorite(&t("a")).unwrap());
    assert!(l.is_favorite("a").unwrap());
    assert!(!l.toggle_favorite(&t("a")).unwrap());
    l.add_favorites(&[t("b"), t("c")]).unwrap();
    assert_eq!(l.favorites().unwrap().iter().map(|x| x.id.as_str()).collect::<Vec<_>>(), ["b", "c"]);
}

#[test]
fn playlists_crud_and_order() {
    let l = Library::in_memory().unwrap();
    let pid = l.create_playlist(" Road ").unwrap();
    assert_eq!(l.append_to_playlist(pid, &[t("a"), t("b"), t("a"), t("c")]).unwrap(), 3);
    assert_eq!(l.append_to_playlist(pid, &[t("c"), t("d")]).unwrap(), 1);
    let s = l.playlists().unwrap();
    assert_eq!(s[0].name, "Road");
    assert_eq!(s[0].count, 4);
    let rows = l.playlist_tracks(pid).unwrap();
    l.move_playlist_track(rows[3].row_id, 0).unwrap();
    assert_eq!(l.playlist_tracks(pid).unwrap()[0].track.id, "d");
    l.remove_playlist_track(rows[0].row_id).unwrap();
    assert_eq!(l.playlist_tracks(pid).unwrap().len(), 3);
    l.delete_playlist(pid).unwrap();
    assert!(l.playlists().unwrap().is_empty());
}

#[test]
fn history_and_contexts() {
    let l = Library::in_memory().unwrap();
    let ctx = PlayContext { key: "c:MPRE1".into(), kind: "album".into(), title: "Alb".into(), subtitle: "".into(), thumbnail: "".into() };
    l.record_play(&t("a"), Some(&ctx), false).unwrap();
    l.record_play(&t("a"), Some(&ctx), false).unwrap();
    l.record_play(&t("b"), None, true).unwrap();
    let h = l.history(10).unwrap();
    assert_eq!(h.len(), 2);
    assert_eq!(h.iter().find(|e| e.track.id == "a").unwrap().plays, 2);
    assert_eq!(h.iter().find(|e| e.track.id == "b").unwrap().ctx.as_deref(), Some("~radio"));
    assert_eq!(l.most_played(5).unwrap().len(), 1);
    assert_eq!(l.contexts(5).unwrap().len(), 1);
    assert_eq!(l.contexts(5).unwrap()[0].heat, 1.0);
    l.clear_history().unwrap();
    assert!(l.history(10).unwrap().is_empty());
}

#[test]
fn saved_subs_downloads_search() {
    let l = Library::in_memory().unwrap();
    l.save(&Saved { browse_id: "MPRE".into(), title: "A".into(), subtitle: "".into(), thumbnail: "".into(), is_album: true, added_at: 0 }).unwrap();
    assert_eq!(l.saved().unwrap().len(), 1);
    l.unsave("MPRE").unwrap();
    l.subscribe("UC1", "Artist", "").unwrap();
    l.subscribe("UC1", "Artist", "").unwrap();
    assert_eq!(l.subscriptions().unwrap().len(), 1);
    l.upsert_download(&t("d"), download_state::DONE, 10, 10, 140).unwrap();
    assert_eq!(l.downloads().unwrap()[0].state, 3);
    l.toggle_favorite(&t("fav")).unwrap();
    let found = l.search_tracks("T fav", 10).unwrap();
    assert_eq!(found.len(), 1);
    assert_eq!(l.search_tracks("Art", 10).unwrap().len(), 2);
}

#[test]
fn every_play_is_logged_for_wrapped() {
    let lib = Library::in_memory().unwrap();
    let track = unison_core::model::Track { id: "a".into(), title: "A".into(), artist: "X".into(), duration_ms: 1_000, ..Default::default() };
    lib.record_play(&track, None, false).unwrap();
    lib.record_play(&track, None, false).unwrap();
    // L'historique regroupe, le journal garde chaque écoute.
    assert_eq!(lib.history(10).unwrap().len(), 1);
    let events = lib.play_events().unwrap();
    assert_eq!(events.len(), 2);
    assert_eq!((events[0].track_id.as_str(), events[0].artist.as_str()), ("a", "X"));
    lib.clear_history().unwrap();
    assert!(lib.play_events().unwrap().is_empty());
}

/// A database created by the first Wrapped build has play_event without device/seq: it must open,
/// keep its plays, and record new ones once each.
#[test]
fn upgrades_a_wrapped_play_log_and_records_each_play_once() {
    let path = std::env::temp_dir().join(format!("unison-lib-upgrade-{}.db", std::process::id()));
    let _ = std::fs::remove_file(&path);
    {
        let c = rusqlite::Connection::open(&path).unwrap();
        c.execute_batch(
            "CREATE TABLE play_event (id INTEGER PRIMARY KEY AUTOINCREMENT NOT NULL, trackId TEXT NOT NULL, title TEXT NOT NULL, artist TEXT NOT NULL, album TEXT NOT NULL, cover TEXT NOT NULL, durationMs INTEGER NOT NULL, playedAt INTEGER NOT NULL);
             INSERT INTO play_event (trackId, title, artist, album, cover, durationMs, playedAt) VALUES ('old', 'Old', 'A', '', '', 1000, 1);",
        )
        .unwrap();
    }
    let lib = unison_library::Library::open(&path).unwrap();
    assert_eq!(lib.play_events().unwrap().len(), 1);
    let t = unison_core::model::Track { id: "new".into(), title: "New".into(), artist: "B".into(), duration_ms: 2000, ..Default::default() };
    lib.record_play(&t, None, false).unwrap();
    assert_eq!(lib.play_events().unwrap().iter().filter(|e| e.track_id == "new").count(), 1);
    assert_eq!(lib.local_events_after(0, 10).unwrap().len(), 2);
    drop(lib);
    let _ = std::fs::remove_file(&path);
}
