//! Session partagée (hôte / invité) : implémentée plus loin ; ici, les points d'accroche du contrôleur.
use crate::controller::Controller;
use serde::Serialize;
use unison_core::model::SessionSnapshot;
use unison_core::protocol::Cmd;

#[derive(Debug, Clone, Serialize, PartialEq)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum Status {
    Idle,
}

pub struct Link;

pub(crate) fn broadcast(_c: &Controller, _snap: &SessionSnapshot) {}

pub(crate) fn send_cmd(_c: &Controller, _cmd: Cmd) {}
