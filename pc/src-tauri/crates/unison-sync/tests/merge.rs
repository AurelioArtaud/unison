use std::collections::{BTreeMap, BTreeSet};
use unison_sync::merge::{self, Linked, PlaylistAction::*, Remote};

fn set(ids: &[&str]) -> BTreeSet<String> {
    ids.iter().map(|s| s.to_string()).collect()
}

fn remote(rows: &[(&str, bool)]) -> BTreeMap<String, bool> {
    rows.iter().map(|(id, on)| (id.to_string(), *on)).collect()
}

#[test]
fn first_sync_merges_both_sides() {
    let p = merge::favorites(&set(&["a"]), &set(&[]), &remote(&[("b", true), ("c", false)]));
    assert_eq!(p.push, vec![("a".to_string(), false)]);
    assert_eq!(p.add, vec!["b"]);
    assert!(p.remove.is_empty());
    assert_eq!(p.base, set(&["a", "b"]));
}

#[test]
fn a_removal_travels_both_ways() {
    // « a » retiré ici, « b » retiré ailleurs.
    let p = merge::favorites(&set(&["b"]), &set(&["a", "b"]), &remote(&[("a", true), ("b", false)]));
    assert_eq!(p.push, vec![("a".to_string(), true)]);
    assert_eq!(p.remove, vec!["b"]);
    assert!(p.base.is_empty());
}

#[test]
fn nothing_to_do_when_everything_matches() {
    let p = merge::favorites(&set(&["a"]), &set(&["a"]), &remote(&[("a", true), ("z", false)]));
    assert!(p.push.is_empty() && p.add.is_empty() && p.remove.is_empty());
}

fn linked(pid: i64, signature: &str) -> BTreeMap<String, Linked> {
    BTreeMap::from([("u".to_string(), Linked { pid, signature: signature.into(), changed_at: 1 })])
}

fn row(signature: &str, deleted: bool, changed_at: i64) -> Remote {
    Remote { id: "u".into(), signature: signature.into(), deleted, changed_at }
}

fn plan(local: &[(i64, &str)], base: &BTreeMap<String, Linked>, remote: &[Remote]) -> Vec<merge::PlaylistAction> {
    let local = local.iter().map(|(p, s)| (*p, s.to_string())).collect();
    merge::playlists(&local, base, remote, || "new".into())
}

#[test]
fn playlist_changes_follow_whoever_changed() {
    let base = linked(1, "a");
    assert_eq!(plan(&[(1, "edited")], &base, &[row("a", false, 1)]), vec![Push { id: "u".into(), pid: 1 }]);
    assert_eq!(plan(&[(1, "a")], &base, &[row("b", false, 2)]), vec![Replace { id: "u".into(), pid: 1 }]);
    assert_eq!(plan(&[(1, "a")], &base, &[row("a", true, 2)]), vec![DeleteLocal { pid: 1 }]);
    assert_eq!(plan(&[], &base, &[row("a", false, 1)]), vec![PushDeleted { id: "u".into() }]);
    assert_eq!(plan(&[(1, "a")], &base, &[row("a", false, 1)]), vec![]);
}

#[test]
fn unlinked_playlists_are_matched_pushed_or_created() {
    let none = BTreeMap::new();
    assert_eq!(plan(&[(1, "a")], &none, &[row("a", false, 1)]), vec![Link { id: "u".into(), pid: 1 }]);
    assert_eq!(plan(&[(1, "x")], &none, &[row("a", false, 1)]), vec![Push { id: "new".into(), pid: 1 }, Create { id: "u".into() }]);
    assert_eq!(plan(&[], &none, &[row("a", true, 1)]), vec![]);
}
