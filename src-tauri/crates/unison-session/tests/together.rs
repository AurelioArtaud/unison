use std::sync::Arc;
use std::time::{Duration, Instant};
use unison_audio::Sink;
use unison_core::model::*;
use unison_core::protocol::Cmd;
use unison_library::Library;
use unison_session::{Config, Controller};

fn ctl(rt: &tokio::runtime::Runtime, id: &str, name: &str) -> Controller {
    Controller::start(
        Config { sources: Arc::new(|_| None), me: Member { id: id.into(), name: name.into(), color: 1, is_host: true }, yt_dlp: "false".into(), downloads_dir: None, sink: Sink::Discard { rate: 48_000 } },
        Arc::new(Library::in_memory().unwrap()),
        Arc::new(|_| {}),
        rt.handle().clone(),
    )
    .unwrap()
}

fn wait(f: impl Fn() -> bool, secs: u64) -> bool {
    let end = Instant::now() + Duration::from_secs(secs);
    while Instant::now() < end {
        if f() { return true; }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}

fn t(id: &str) -> Track {
    Track { id: id.into(), title: id.into(), artist: "x".into(), duration_ms: 200_000, ..Default::default() }
}

#[test]
fn host_and_guest_share_queue() {
    let rt = tokio::runtime::Runtime::new().unwrap();
    let host = ctl(&rt, "host-dev", "Hôte");
    let guest = ctl(&rt, "guest-dev", "Invité");
    let uri = rt.block_on(unison_session::host_start(&host)).unwrap().to_uri();
    rt.block_on(unison_session::join(&guest, &uri)).unwrap();
    assert!(wait(|| host.snapshot().members.len() == 2, 5), "l'invité n'est pas listé");
    assert!(wait(|| guest.snapshot().members.len() == 2, 5));

    // L'invité ajoute un titre : l'hôte l'applique et rediffuse.
    guest.dispatch(Cmd::AddMany { tracks: vec![t("a"), t("b"), t("c")], play_next: false, auto: false });
    assert!(wait(|| host.snapshot().queue.len() == 2, 5), "commande non reçue par l'hôte");
    assert!(wait(|| guest.snapshot().queue.len() == 2, 5), "état non rediffusé");
    assert_eq!(host.snapshot().queue[0].added_by, "guest-dev");
    assert_eq!(guest.snapshot().anchor.item.as_ref().unwrap().track.id, "a");

    // Un mauvais code est refusé.
    let guest2 = ctl(&rt, "g2", "Intrus");
    let bad = uri.replace("&k=", "&k=zzzz");
    assert!(rt.block_on(unison_session::join(&guest2, &bad)).is_err());

    // Départ de l'invité.
    unison_session::leave(&guest);
    assert!(wait(|| host.snapshot().members.len() == 1, 5), "départ non vu");
    unison_session::host_stop(&host);
}
