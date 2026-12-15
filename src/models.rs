use crate::limits::*;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use uuid::Uuid;

#[derive(Clone)]
pub struct Runtime {
    pub status: String,
    pub last_error: String,
    pub robux: Option<i64>,
    pub thumbnail: String,
    pub tracker: String,
    pub process_id: Option<u32>,
    pub process_started: Option<u64>,
    pub process_name: String,
    pub relaunch_attempts: u32,
}

impl Default for Runtime {
    fn default() -> Self {
        Self {
            status: "Unchecked".into(),
            last_error: String::new(),
            robux: None,
            thumbnail: String::new(),
            tracker: String::new(),
            process_id: None,
            process_started: None,
            process_name: String::new(),
            relaunch_attempts: 0,
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub id: Uuid,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub security_token: String,
    pub alias: String,
    pub description: String,
    pub group: String,
    pub fields: HashMap<String, String>,
    pub last_use: Option<DateTime<Utc>>,
    pub place_id: i64,
    pub job_id: String,
    pub launch_mode: String,
    pub follow_user_id: i64,
    pub auto_relaunch: bool,
    pub relaunch_seconds: i32,
    #[serde(skip)]
    pub rt: Runtime,
}

impl Default for Account {
    fn default() -> Self {
        Self {
            id: Uuid::new_v4(),
            user_id: 0,
            username: String::new(),
            display_name: String::new(),
            security_token: String::new(),
            alias: String::new(),
            description: String::new(),
            group: String::new(),
            fields: HashMap::new(),
            last_use: None,
            place_id: 0,
            job_id: String::new(),
            launch_mode: "game".into(),
            follow_user_id: 0,
            auto_relaunch: false,
            relaunch_seconds: 60,
            rt: Runtime::default(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub multi_instance: bool,
    pub launch_delay: i32,
    pub hide_usernames: bool,
    pub remember_windows: bool,
    pub close_previous: bool,
    pub api_enabled: bool,
    pub api_port: i32,
    pub api_token: String,
    pub accent: String,
}

pub fn random_token() -> String {
    use rand::RngExt;
    let mut bytes = [0u8; 32];
    rand::rng().fill(&mut bytes);
    hex::encode_upper(bytes)
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            multi_instance: false,
            launch_delay: DEFAULT_DELAY as i32,
            hide_usernames: false,
            remember_windows: true,
            close_previous: false,
            api_enabled: false,
            api_port: DEFAULT_PORT as i32,
            api_token: random_token(),
            accent: "blue".into(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub place_id: i64,
    pub universe_id: i64,
    pub name: String,
    pub creator: String,
    pub favorite: bool,
    pub image: String,
    pub players: i64,
    pub last_played: DateTime<Utc>,
}

impl Default for Game {
    fn default() -> Self {
        Self {
            place_id: 0,
            universe_id: 0,
            name: String::new(),
            creator: String::new(),
            favorite: false,
            image: String::new(),
            players: 0,
            last_played: Utc::now(),
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Database {
    pub accounts: Vec<Account>,
    pub groups: Vec<String>,
    pub games: Vec<Game>,
    pub settings: Settings,
}

#[derive(Serialize, Deserialize, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Activity {
    pub time: DateTime<Utc>,
    pub kind: String,
    pub message: String,
}

pub struct LaunchResult {
    pub requested: usize,
    pub launched: usize,
    pub failed: usize,
    pub cancelled: bool,
}

pub fn redact(message: &str, secrets: &[&str]) -> String {
    let mut ordered: Vec<&&str> = secrets.iter().filter(|s| !s.is_empty()).collect();
    ordered.sort_by_key(|s| std::cmp::Reverse(s.len()));
    let mut out = message.to_string();
    for secret in ordered {
        out = out.replace(*secret, "[redacted]");
    }
    if out.chars().count() > MAX_LOG_LEN {
        out = out.chars().take(MAX_LOG_LEN).collect();
    }
    out
}

pub fn clean_cookie(input: &str) -> Result<String, String> {
    let mut result = input.trim().to_string();
    const PREFIX: &str = ".ROBLOSECURITY=";
    if result
        .get(..PREFIX.len())
        .is_some_and(|prefix| prefix.eq_ignore_ascii_case(PREFIX))
    {
        result = result[PREFIX.len()..]
            .split(';')
            .next()
            .unwrap_or("")
            .to_string();
    }
    if !result.is_ascii()
        || result.len() < MIN_COOKIE_LEN
        || result.len() > MAX_COOKIE_LEN
        || result
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == ';')
    {
        return Err("Enter a valid Roblox session cookie.".into());
    }
    Ok(result)
}

pub fn trusted_origin(source: &str) -> bool {
    match url::Url::parse(source) {
        Ok(u) => {
            u.scheme() == "http"
                && u.host_str() == Some("orbit.localhost")
                && u.port().is_none()
                && u.path() == "/index.html"
        }
        Err(_) => false,
    }
}
