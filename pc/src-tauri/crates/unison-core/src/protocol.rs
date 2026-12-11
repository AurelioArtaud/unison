use crate::model::{RepeatMode, SessionSnapshot, Track, TransportKind};
use percent_encoding::{percent_decode_str, utf8_percent_encode, NON_ALPHANUMERIC};
use serde::{Deserialize, Serialize};

pub const PROTOCOL: i32 = 3;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Cmd {
    #[serde(rename = "add")]
    Add {
        track: Track,
        #[serde(default, rename = "playNext")]
        play_next: bool,
    },
    #[serde(rename = "addMany")]
    AddMany {
        tracks: Vec<Track>,
        #[serde(default, rename = "playNext")]
        play_next: bool,
        #[serde(default)]
        auto: bool,
    },
    #[serde(rename = "playAll")]
    PlayAll {
        tracks: Vec<Track>,
        #[serde(default)]
        index: i32,
        #[serde(default)]
        shuffle: bool,
    },
    #[serde(rename = "remove")]
    Remove { uid: String },
    #[serde(rename = "move")]
    Move {
        uid: String,
        #[serde(rename = "toIndex")]
        to_index: i32,
    },
    #[serde(rename = "playNow")]
    PlayNow { uid: String },
    #[serde(rename = "skip")]
    Skip,
    #[serde(rename = "previous")]
    Previous,
    #[serde(rename = "pause")]
    Pause,
    #[serde(rename = "resume")]
    Resume,
    #[serde(rename = "seek")]
    Seek {
        #[serde(rename = "positionMs")]
        position_ms: i64,
    },
    #[serde(rename = "shuffle")]
    Shuffle { on: bool },
    #[serde(rename = "clear")]
    Clear,
    #[serde(rename = "repeat")]
    Repeat { mode: RepeatMode },
    #[serde(rename = "autoplay")]
    Autoplay { on: bool },
}

fn one() -> i32 {
    1
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "t")]
pub enum Msg {
    #[serde(rename = "hello")]
    Hello {
        #[serde(rename = "deviceId")]
        device_id: String,
        name: String,
        color: i32,
        secret: String,
        #[serde(default = "one")]
        v: i32,
    },
    #[serde(rename = "welcome")]
    Welcome {
        #[serde(rename = "memberId")]
        member_id: String,
        snapshot: SessionSnapshot,
    },
    #[serde(rename = "rejected")]
    Rejected { reason: String },
    #[serde(rename = "state")]
    State { snapshot: SessionSnapshot },
    #[serde(rename = "cmd")]
    Command { cmd: Cmd },
    #[serde(rename = "ping")]
    Ping {
        #[serde(rename = "clientTime")]
        client_time: i64,
    },
    #[serde(rename = "pong")]
    Pong {
        #[serde(rename = "clientTime")]
        client_time: i64,
        #[serde(rename = "hostTime")]
        host_time: i64,
    },
    #[serde(rename = "bye")]
    Bye,
}

impl Msg {
    pub fn encode(&self) -> String {
        serde_json::to_string(self).expect("Msg serializes")
    }

    pub fn decode(text: &str) -> Option<Msg> {
        serde_json::from_str(text).ok()
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JoinInfo {
    pub session_id: String,
    pub secret: String,
    pub host_name: String,
    pub transport: TransportKind,
    pub host: Option<String>,
    pub port: Option<u16>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Parsed {
    Ok(JoinInfo),
    Outdated,
    Invalid,
}

impl JoinInfo {
    pub fn to_uri(&self) -> String {
        let mut s = format!(
            "unison://join?v={}&s={}&k={}&n={}&t={}",
            PROTOCOL,
            self.session_id,
            self.secret,
            utf8_percent_encode(&self.host_name, NON_ALPHANUMERIC),
            if self.transport == TransportKind::Lan { "lan" } else { "nearby" }
        );
        if let Some(h) = &self.host {
            s.push_str("&h=");
            s.push_str(h);
        }
        if let Some(p) = self.port {
            s.push_str(&format!("&p={p}"));
        }
        s
    }

    pub fn inspect(raw: &str) -> Parsed {
        let text = raw.trim();
        let Some(query) = text.strip_prefix("unison://join?") else {
            return Parsed::Invalid;
        };
        let mut get = std::collections::HashMap::new();
        for part in query.split('&') {
            if let Some(i) = part.find('=') {
                if i > 0 {
                    let v = percent_decode_str(&part[i + 1..].replace('+', " "))
                        .decode_utf8_lossy()
                        .into_owned();
                    get.insert(part[..i].to_string(), v);
                }
            }
        }
        let (Some(s), Some(k)) = (get.get("s"), get.get("k")) else {
            return Parsed::Invalid;
        };
        let v = get.get("v").and_then(|v| v.parse::<i32>().ok()).unwrap_or(1);
        if v != PROTOCOL {
            return Parsed::Outdated;
        }
        let t = if get.get("t").map(String::as_str) == Some("nearby") {
            TransportKind::Nearby
        } else {
            TransportKind::Lan
        };
        let h = get.get("h").cloned();
        let p = get.get("p").and_then(|p| p.parse::<u16>().ok());
        if t == TransportKind::Lan && (h.is_none() || p.is_none()) {
            return Parsed::Invalid;
        }
        Parsed::Ok(JoinInfo {
            session_id: s.clone(),
            secret: k.clone(),
            host_name: get.get("n").cloned().unwrap_or_else(|| "Hôte".into()),
            transport: t,
            host: h,
            port: p,
        })
    }

    pub fn parse(raw: &str) -> Option<JoinInfo> {
        match Self::inspect(raw) {
            Parsed::Ok(i) => Some(i),
            _ => None,
        }
    }
}
