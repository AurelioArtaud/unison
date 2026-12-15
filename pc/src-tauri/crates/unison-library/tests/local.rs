use std::path::{Path, PathBuf};
use unison_library::local::{LocalMusic, PREFIX};

/// WAV mono d'une seconde ; `tone` rend le contenu unique.
fn wav(path: &Path, tone: u8) {
    let rate = 8_000u32;
    let len = rate * 2;
    let mut b = Vec::new();
    b.extend_from_slice(b"RIFF");
    b.extend_from_slice(&(36 + len).to_le_bytes());
    b.extend_from_slice(b"WAVEfmt ");
    b.extend_from_slice(&16u32.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&1u16.to_le_bytes());
    b.extend_from_slice(&rate.to_le_bytes());
    b.extend_from_slice(&(rate * 2).to_le_bytes());
    b.extend_from_slice(&2u16.to_le_bytes());
    b.extend_from_slice(&16u16.to_le_bytes());
    b.extend_from_slice(b"data");
    b.extend_from_slice(&len.to_le_bytes());
    b.resize(b.len() + len as usize, tone);
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, b).unwrap();
}

struct Dir(PathBuf);
impl Drop for Dir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn setup(name: &str) -> (Dir, PathBuf, LocalMusic) {
    let root = std::env::temp_dir().join(format!("unison-local-{name}-{}", std::process::id()));
    let music = root.join("music");
    wav(&music.join("Daft Punk - Aerodynamic.wav"), 1);
    wav(&music.join("sub/Sans artiste.wav"), 2);
    wav(&music.join(".cache/cache.wav"), 3);
    std::fs::write(music.join("notes.txt"), "pas de la musique").unwrap();
    std::fs::write(music.join("cassé.mp3"), "pas un mp3").unwrap();
    let music = dunce::canonicalize(&music).unwrap();
    let lib = LocalMusic::open(root.join("local.json"), root.join("covers"));
    lib.add_folder(music.clone()).unwrap();
    lib.scan();
    (Dir(root), music, lib)
}

#[test]
fn reads_audio_files_and_their_names() {
    let (_d, _music, lib) = setup("read");
    let tracks = lib.view().tracks;
    assert_eq!(tracks.len(), 2, "{tracks:?}");
    let named = tracks.iter().find(|t| t.title == "Aerodynamic").unwrap();
    assert_eq!(named.artist, "Daft Punk");
    assert_eq!(named.duration_ms, 1_000);
    assert!(named.id.starts_with(PREFIX));
    assert!(lib.path_of(&named.id).unwrap().is_file());
    assert!(tracks.iter().any(|t| t.title == "Sans artiste" && t.artist.is_empty()));
}

#[test]
fn moving_a_file_keeps_its_id_and_deleting_removes_it() {
    let (_d, music, lib) = setup("move");
    let before = lib.view().tracks.into_iter().find(|t| t.title == "Aerodynamic").unwrap();
    std::fs::rename(music.join("Daft Punk - Aerodynamic.wav"), music.join("sub/renommé.wav")).unwrap();
    lib.scan();
    assert_eq!(lib.path_of(&before.id), Some(music.join("sub/renommé.wav")));
    std::fs::remove_file(music.join("sub/renommé.wav")).unwrap();
    lib.scan();
    assert_eq!(lib.path_of(&before.id), None);
    assert_eq!(lib.view().tracks.len(), 1);
}

#[test]
fn excluded_subfolder_is_skipped() {
    let (_d, music, lib) = setup("exclude");
    assert!(lib.exclude(music.clone()).is_err());
    lib.exclude(music.join("sub")).unwrap();
    lib.scan();
    assert_eq!(lib.view().tracks.len(), 1);
    lib.include(&music.join("sub"));
    lib.scan();
    assert_eq!(lib.view().tracks.len(), 2);
}

#[test]
fn hidden_tracks_stay_playable_and_are_remembered() {
    let (d, _music, lib) = setup("hide");
    let id = lib.view().tracks[0].id.clone();
    lib.hide(vec![id.clone()]);
    lib.scan();
    assert_eq!((lib.view().tracks.len(), lib.view().hidden), (1, 1));
    assert!(lib.path_of(&id).is_some());
    let reopened = LocalMusic::open(d.0.join("local.json"), d.0.join("covers"));
    assert_eq!(reopened.view().hidden, 1);
    reopened.restore_hidden();
    assert_eq!(reopened.view().tracks.len(), 2);
}

#[test]
fn removing_a_folder_never_deletes_files() {
    let (_d, music, lib) = setup("remove");
    lib.remove_folder(&music);
    lib.scan();
    assert!(lib.view().tracks.is_empty());
    assert!(music.join("Daft Punk - Aerodynamic.wav").is_file());
}
