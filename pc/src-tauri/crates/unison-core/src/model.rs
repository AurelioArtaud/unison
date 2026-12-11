use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct Track {
    pub id: String,
    pub title: String,
    pub artist: String,
    #[serde(default)]
    pub album: String,
    #[serde(default)]
    pub cover: String,
    #[serde(default)]
    pub duration_ms: i64,
    #[serde(default)]
    pub explicit: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Member {
    pub id: String,
    pub name: String,
    pub color: i32,
    #[serde(default)]
    pub is_host: bool,
}

pub const AUTO: &str = "auto";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct QueueItem {
    pub uid: String,
    pub track: Track,
    pub added_by: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct PlayAnchor {
    #[serde(default)]
    pub item: Option<QueueItem>,
    #[serde(default)]
    pub position_ms: i64,
    #[serde(default)]
    pub host_time_ms: i64,
    #[serde(default)]
    pub playing: bool,
}

impl PlayAnchor {
    pub fn position_at(&self, host_now: i64) -> i64 {
        if self.playing {
            self.position_ms + (host_now - self.host_time_ms).max(0)
        } else {
            self.position_ms
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum TransportKind {
    #[default]
    Local,
    Lan,
    Nearby,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize, Default)]
#[serde(rename_all = "UPPERCASE")]
pub enum RepeatMode {
    #[default]
    Off,
    All,
    One,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionSnapshot {
    #[serde(default)]
    pub session_id: String,
    #[serde(default)]
    pub host_name: String,
    #[serde(default)]
    pub transport: TransportKind,
    #[serde(default)]
    pub members: Vec<Member>,
    #[serde(default)]
    pub queue: Vec<QueueItem>,
    #[serde(default)]
    pub history: Vec<QueueItem>,
    #[serde(default)]
    pub anchor: PlayAnchor,
    #[serde(default)]
    pub repeat: RepeatMode,
    #[serde(default = "yes")]
    pub autoplay: bool,
    #[serde(default)]
    pub shuffle: bool,
    #[serde(default)]
    pub queue_order: Vec<String>,
    #[serde(default)]
    pub version: i64,
}

impl Default for SessionSnapshot {
    fn default() -> Self {
        Self {
            session_id: String::new(),
            host_name: String::new(),
            transport: TransportKind::Local,
            members: vec![],
            queue: vec![],
            history: vec![],
            anchor: PlayAnchor::default(),
            repeat: RepeatMode::Off,
            autoplay: true,
            shuffle: false,
            queue_order: vec![],
            version: 0,
        }
    }
}

impl SessionSnapshot {
    pub fn member(&self, id: &str) -> Option<&Member> {
        self.members.iter().find(|m| m.id == id)
    }

    pub fn shared(&self) -> bool {
        self.members.len() > 1
    }
}
