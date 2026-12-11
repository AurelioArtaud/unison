//! Décide quoi faire en comparant trois états : ce qu'il y a ici, ce qu'il y avait à la dernière synchro
//! (la « base »), et ce que dit le serveur. Ce qui a changé ici depuis la base l'emporte ; le reste suit le serveur.
//! Même logique que `LibraryMerge.kt` dans l'app Android.
use std::collections::{BTreeMap, BTreeSet};

#[derive(Debug, Default, PartialEq)]
pub struct FavoritePlan {
    /// À envoyer : (titre, retiré).
    pub push: Vec<(String, bool)>,
    pub add: Vec<String>,
    pub remove: Vec<String>,
    /// La base à retenir une fois le plan appliqué.
    pub base: BTreeSet<String>,
}

/// `remote` associe à chaque titre connu du serveur le fait qu'il soit encore un favori.
pub fn favorites(local: &BTreeSet<String>, base: &BTreeSet<String>, remote: &BTreeMap<String, bool>) -> FavoritePlan {
    let mut plan = FavoritePlan::default();
    let all: BTreeSet<&String> = local.iter().chain(base).chain(remote.keys()).collect();
    for id in all {
        let here = local.contains(id);
        let there = remote.get(id).copied();
        let keep = if here != base.contains(id) {
            if there.is_some_and(|t| t != here) || (there.is_none() && here) {
                plan.push.push((id.clone(), !here));
            }
            here
        } else {
            match there {
                Some(true) if !here => {
                    plan.add.push(id.clone());
                    true
                }
                Some(false) if here => {
                    plan.remove.push(id.clone());
                    false
                }
                None if here => {
                    plan.push.push((id.clone(), false));
                    true
                }
                _ => here,
            }
        };
        if keep {
            plan.base.insert(id.clone());
        }
    }
    plan
}

/// Ce qu'on retient d'une playlist déjà synchronisée.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Linked {
    pub pid: i64,
    pub signature: String,
    pub changed_at: i64,
}

#[derive(Debug, Clone)]
pub struct Remote {
    pub id: String,
    pub signature: String,
    pub deleted: bool,
    pub changed_at: i64,
}

#[derive(Debug, PartialEq)]
pub enum PlaylistAction {
    /// Envoyer la playlist locale `pid` sous l'identifiant `id`.
    Push { id: String, pid: i64 },
    /// Dire au serveur qu'elle a été supprimée ici.
    PushDeleted { id: String },
    /// Remplacer la playlist locale par celle du serveur.
    Replace { id: String, pid: i64 },
    /// Créer ici une playlist venue du serveur.
    Create { id: String },
    DeleteLocal { pid: i64 },
    /// La même playlist existe des deux côtés sans avoir encore été reliée.
    Link { id: String, pid: i64 },
}

/// `local` associe à chaque playlist locale sa signature (nom et titres).
pub fn playlists(
    local: &BTreeMap<i64, String>,
    base: &BTreeMap<String, Linked>,
    remote: &[Remote],
    mut new_id: impl FnMut() -> String,
) -> Vec<PlaylistAction> {
    use PlaylistAction::*;
    let by_id: BTreeMap<&str, &Remote> = remote.iter().map(|r| (r.id.as_str(), r)).collect();
    let mut actions = vec![];
    for (id, linked) in base {
        let there = by_id.get(id.as_str());
        match local.get(&linked.pid) {
            None => {
                if there.is_some_and(|r| !r.deleted) {
                    actions.push(PushDeleted { id: id.clone() });
                }
            }
            Some(signature) if *signature != linked.signature => actions.push(Push { id: id.clone(), pid: linked.pid }),
            Some(_) => match there {
                None => actions.push(Push { id: id.clone(), pid: linked.pid }),
                Some(r) if r.changed_at != linked.changed_at => actions.push(if r.deleted {
                    DeleteLocal { pid: linked.pid }
                } else {
                    Replace { id: id.clone(), pid: linked.pid }
                }),
                Some(_) => {}
            },
        }
    }
    let linked_pids: BTreeSet<i64> = base.values().map(|l| l.pid).collect();
    let mut free: Vec<&Remote> = remote.iter().filter(|r| !r.deleted && !base.contains_key(&r.id)).collect();
    for (pid, signature) in local.iter().filter(|(pid, _)| !linked_pids.contains(pid)) {
        match free.iter().position(|r| r.signature == *signature) {
            Some(i) => actions.push(Link { id: free.remove(i).id.clone(), pid: *pid }),
            None => actions.push(Push { id: new_id(), pid: *pid }),
        }
    }
    actions.extend(free.into_iter().map(|r| Create { id: r.id.clone() }));
    actions
}
