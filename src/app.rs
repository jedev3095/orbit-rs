use crate::control::ControlServer;
use crate::creds::CredentialVault;
use crate::limits::*;
use crate::models::*;
use crate::platform::{self, MultiInstanceGuard};
use crate::roblox::RobloxApi;
use crate::vault::Vault;
use serde_json::{Value, json};
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard};
use tao::event_loop::EventLoopProxy;
use tao::window::WindowId;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub type Res<T> = Result<T, String>;

pub enum WindowRequest {
    Passwords {
        target: Option<Uuid>,
        pick: bool,
        owner: Option<WindowId>,
    },
    QuickLogin,
    SignIn {
        account: Option<Uuid>,
        login: Option<Uuid>,
    },
    Browser(Uuid),
}

pub enum UserEvent {
    Push,
    Open(WindowRequest),
    QueuedSignIn {
        account: Uuid,
        login: Uuid,
        done: oneshot::Sender<bool>,
        cancel: CancellationToken,
    },
    Review {
        title: String,
        intro: String,
        rows: Vec<Value>,
        /// Accounts are being imported too, so no login need be ticked.
        accounts: bool,
        done: oneshot::Sender<Option<Vec<usize>>>,
    },
    AccountAccepted(Uuid),
    OpenBrowser {
        owner: WindowId,
        request: String,
        account: Uuid,
    },
    BrowserIdentity(WindowId, u64, Option<i64>),
    Ipc(WindowId, String),
    Post(WindowId, String),
    Page(WindowId),
    BrowserPage(WindowId, u64),
    BrowserTitle(WindowId, u64, String),
    BrowserNewTab(WindowId, String),
    FillStep(WindowId, u64),
    FillResult(WindowId, u64, String),
    SubmitStep(WindowId, u64, u32),
    AutoCapture(WindowId),
    CaptureDone(WindowId, Result<Account, String>),
    Navigate(WindowId, String),
    CloseWindow(WindowId),
    FillWith(WindowId, Uuid),
}

pub struct Inner {
    pub vault: Vault,
    pub creds: CredentialVault,
    pub activity: Vec<Activity>,
    pub activity_dirty: bool,
    pub multi: Option<MultiInstanceGuard>,
    pub multi_error: String,
    pub server: Option<ControlServer>,
    pub launching: bool,
    pub relaunch: HashMap<Uuid, CancellationToken>,
    pub refresh: crate::refresh::RefreshState,
    pub backups: crate::backups::Backups,
    pub sign_in_windows: Vec<(Uuid, bool)>,
    /// Launches stopped before their process was found.
    pub stopped_launches: HashSet<String>,
    /// Times each account was stopped, so a queued launch can tell it was.
    pub stop_requests: HashMap<Uuid, u64>,
}

pub struct App {
    pub inner: Mutex<Inner>,
    pub api: RobloxApi,
    pub proxy: EventLoopProxy<UserEvent>,
    pub demo: bool,
    pub queue: tokio::sync::Semaphore,
    pub active_launch: Mutex<Option<CancellationToken>>,
    pub lifetime: CancellationToken,
    pub dir: PathBuf,
    /// Serializes starting, stopping and re-keying the local API.
    settings_gate: Mutex<()>,
}

impl App {
    pub fn new(vault: Vault, proxy: EventLoopProxy<UserEvent>, demo: bool) -> Arc<App> {
        let dir = vault.dir.clone();
        let creds = CredentialVault::new(&dir);
        let activity: Vec<Activity> = if demo {
            vec![]
        } else {
            std::fs::read_to_string(dir.join("activity.json"))
                .ok()
                .and_then(|t| serde_json::from_str::<Vec<Activity>>(&t).ok())
                .map(|v| v.into_iter().take(MAX_ACTIVITY).collect())
                .unwrap_or_default()
        };
        let backups = crate::backups::Backups::load(&dir, demo);
        Arc::new(App {
            inner: Mutex::new(Inner {
                vault,
                creds,
                activity,
                activity_dirty: false,
                multi: None,
                multi_error: String::new(),
                server: None,
                launching: false,
                relaunch: HashMap::new(),
                refresh: Default::default(),
                backups,
                sign_in_windows: vec![],
                stopped_launches: HashSet::new(),
                stop_requests: HashMap::new(),
            }),
            api: RobloxApi::new(),
            proxy,
            demo,
            queue: tokio::sync::Semaphore::new(1),
            active_launch: Mutex::new(None),
            lifetime: CancellationToken::new(),
            dir,
            settings_gate: Mutex::new(()),
        })
    }

    pub fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn notify(&self) {
        let _ = self.proxy.send_event(UserEvent::Push);
    }
    pub fn require_live(&self) -> Res<()> {
        if self.demo {
            Err("Preview mode uses sample data. Live account actions are disabled.".into())
        } else {
            Ok(())
        }
    }

    pub fn log(&self, message: &str, kind: &str) {
        {
            let mut g = self.lock();
            let mut secrets: Vec<String> = vec![g.vault.data.settings.api_token.clone()];
            secrets.extend(
                g.vault
                    .data
                    .accounts
                    .iter()
                    .map(|a| a.security_token.clone()),
            );
            secrets.extend(g.creds.secrets());
            let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
            let message = redact(message, &refs);
            g.activity.insert(
                0,
                Activity {
                    time: chrono::Utc::now(),
                    kind: kind.into(),
                    message,
                },
            );
            g.activity.truncate(MAX_ACTIVITY);
            g.activity_dirty = true;
        }
        self.notify();
    }
    pub fn info(&self, message: &str) {
        self.log(message, "info");
    }

    pub fn flush_activity(&self) {
        if self.demo {
            return;
        }
        let snapshot = {
            let mut g = self.lock();
            if !g.activity_dirty {
                return;
            }
            g.activity_dirty = false;
            serde_json::to_vec_pretty(&g.activity).ok()
        };
        if let Some(bytes) = snapshot {
            if crate::crypto::atomic_write(&self.dir.join("activity.json"), &bytes, false).is_err()
            {
                self.lock().activity_dirty = true;
            }
        }
    }

    pub fn save_vault(&self) -> Res<()> {
        self.lock().vault.save().map(drop)
    }

    pub fn is_running(a: &Account) -> bool {
        platform::is_running(a.rt.process_id, a.rt.process_started, &a.rt.process_name)
        //charlotte perospero was here? dont believe you
    }

    pub fn state(&self) -> Value {
        let g = self.lock();
        let s = &g.vault.data.settings;
        let accounts: Vec<Value> = g.vault.data.accounts.iter().map(|a| json!({
            "id": a.id, "userId": a.user_id, "username": a.username, "displayName": a.display_name, "alias": a.alias, "description": a.description, "group": a.group,
            "fields": a.fields, "lastUse": a.last_use, "status": a.rt.status, "lastError": a.rt.last_error, "robux": a.rt.robux, "thumbnail": a.rt.thumbnail,
            "placeId": a.place_id, "jobId": a.job_id, "launchMode": a.launch_mode, "followUserId": a.follow_user_id, "autoRelaunch": a.auto_relaunch, "relaunchSeconds": a.relaunch_seconds,
            "running": Self::is_running(a), "connected": g.server.as_ref().is_some_and(|srv| srv.connected(a.id)),
        })).collect();
        let mut games = g.vault.data.games.clone();
        games.sort_by(|a, b| {
            b.favorite
                .cmp(&a.favorite)
                .then(b.last_played.cmp(&a.last_played))
        });
        json!({
            "accounts": accounts, "games": games, "groups": g.vault.data.groups,
            "settings": { "multiInstance": s.multi_instance, "launchDelay": s.launch_delay, "hideUsernames": s.hide_usernames, "rememberWindows": s.remember_windows, "closePrevious": s.close_previous, "apiEnabled": s.api_enabled, "apiPort": s.api_port, "accent": s.accent },
            "activity": g.activity, "demo": self.demo, "version": env!("CARGO_PKG_VERSION"),
            "apiRunning": g.server.as_ref().is_some_and(|srv| srv.is_running()), "launching": g.launching,
            "multiInstanceReady": g.multi.is_some(), "multiInstanceError": g.multi_error, "backups": g.backups.state(), "sessionRefresh": g.refresh.state(),
            "passwords": { "count": g.creds.count(), "available": g.creds.available },
        })
    }

    pub fn find(&self, id: Uuid) -> Res<Account> {
        self.lock()
            .vault
            .data
            .accounts
            .iter()
            .find(|a| a.id == id)
            .cloned()
            .ok_or_else(|| "Account not found.".to_string())
    }

    pub fn update_account<R>(&self, id: Uuid, f: impl FnOnce(&mut Account) -> R) -> Option<R> {
        self.lock()
            .vault
            .data
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .map(f)
    }

    pub async fn accept_session(
        &self,
        cookie: &str,
        source: &str,
        expected_user: Option<i64>,
        cancel: &CancellationToken,
    ) -> Res<Account> {
        self.require_live()?;
        let cookie = clean_cookie(cookie)?;
        let identity = tokio::select! {
            biased;
            _ = cancel.cancelled() => return Err("Sign-in cancelled.".into()),
            identity = self.api.identify(&cookie) => identity.map_err(String::from)?,
        };
        let stored = {
            let mut g = self.lock();
            commit_session(&mut g.vault, identity, cookie, expected_user, cancel)?
        };
        self.info(&format!(
            "Added or refreshed @{} {source}.",
            stored.username
        ));
        let _ = self.proxy.send_event(UserEvent::AccountAccepted(stored.id));
        Ok(stored)
    }

    pub fn set_failure(
        &self,
        id: Uuid,
        error: &str,
        ticket: &str,
        requires_login: bool,
        status: &str,
    ) {
        self.update_account(id, |a| {
            a.rt.status = if requires_login {
                "Needs login".into()
            } else {
                status.into()
            };
            a.rt.last_error = redact(error, &[&a.security_token, ticket]);
        });
    }

    pub fn ensure_multi(&self) -> Res<()> {
        let mut g = self.lock();
        if !g.vault.data.settings.multi_instance {
            g.multi = None;
            g.multi_error.clear();
            return Ok(());
        }
        if g.multi.is_some() {
            return Ok(());
        }
        match MultiInstanceGuard::start() {
            Ok(m) => {
                g.multi = Some(m);
                g.multi_error.clear();
                Ok(())
            }
            Err(e) => {
                g.multi_error = e.clone();
                Err(e)
            }
        }
    }

    pub fn apply_settings(self: &Arc<Self>) -> Res<()> {
        if self.demo {
            return Ok(());
        }
        let _gate = self.settings_gate.lock().unwrap_or_else(|e| e.into_inner());
        self.reconcile_settings()
    }

    fn reconcile_settings(self: &Arc<Self>) -> Res<()> {
        let multi_failure = self.ensure_multi().err();
        let (enabled, port, token) = {
            let g = self.lock();
            let s = &g.vault.data.settings;
            (s.api_enabled, s.api_port as u16, s.api_token.clone())
        };
        let stale = {
            let g = self.lock();
            g.server
                .as_ref()
                .is_some_and(|srv| !enabled || srv.port != port || !srv.is_running())
        };
        if stale {
            if let Some(s) = self.lock().server.take() {
                s.stop();
            }
        }
        if enabled && self.lock().server.is_none() {
            match ControlServer::start(self.clone(), port, token) {
                Ok(server) => self.lock().server = Some(server),
                Err(_) => {
                    return Err(
                        "Local control server could not start. Check that the port is available."
                            .into(),
                    );
                }
            }
        }
        match multi_failure {
            Some(e) => Err(e),
            None => Ok(()),
        }
    }

    pub async fn command(self: &Arc<Self>, action: &str, p: &Value) -> Res<Value> {
        let text = |name: &str, fallback: &str| {
            p.get(name)
                .and_then(Value::as_str)
                .unwrap_or(fallback)
                .to_string()
        };
        let number =
            |name: &str, fallback: i64| p.get(name).and_then(Value::as_i64).unwrap_or(fallback);
        let flag = |name: &str| p.get(name).and_then(Value::as_bool).unwrap_or(false);
        let target = || -> Res<Uuid> {
            Uuid::parse_str(p.get("id").and_then(Value::as_str).unwrap_or(""))
                .map_err(|_| "Account not found.".to_string())
        };
        match action {
            "state" => Ok(self.state()),
            "searchPlaces" => {
                let page = self
                    .api
                    .search_places(
                        &text("query", ""),
                        &text("cursor", ""),
                        &text("session", ""),
                    )
                    .await?;
                Ok(
                    json!({ "games": page.games, "nextPageToken": page.next_page_token, "sessionId": page.session_id }),
                )
            }
            "rotateApiToken" => {
                let token = random_token();
                {
                    let _gate = self.settings_gate.lock().unwrap_or_else(|e| e.into_inner());
                    let mut g = self.lock();
                    let previous =
                        std::mem::replace(&mut g.vault.data.settings.api_token, token.clone());
                    if let Err(e) = g.vault.save() {
                        g.vault.data.settings.api_token = previous;
                        return Err(e);
                    }
                    if let Some(s) = g.server.as_ref() {
                        s.rotate(token);
                    }
                }
                self.info("API token regenerated. Existing Nexus connections were closed.");
                Ok(Value::Null)
            }
            "disableBackups" => {
                self.lock().backups.disable()?;
                self.info("Scheduled backups disabled.");
                Ok(Value::Null)
            }
            "backupNow" => {
                self.run_backup().await;
                Ok(Value::Null)
            }
            "addCookie" => {
                self.accept_session(
                    &text("cookie", ""),
                    "from a session cookie",
                    None,
                    &self.lifetime,
                )
                .await?;
                Ok(Value::Null)
            }
            "createGroup" | "renameGroup" | "deleteGroup" | "setGroup" => {
                let account_ids = if action == "setGroup" {
                    ids(p)?
                } else {
                    Vec::new()
                };
                let mut g = self.lock();
                let previous = g.vault.data.clone();
                let data = &mut g.vault.data;
                match action {
                    "createGroup" => crate::groups::create(data, &text("name", ""))?,
                    "renameGroup" => {
                        crate::groups::rename(data, &text("oldName", ""), &text("name", ""))?
                    }
                    "deleteGroup" => crate::groups::remove(data, &text("name", ""))?,
                    _ => crate::groups::assign(data, &account_ids, &text("name", ""))?,
                }
                if let Err(error) = g.vault.save() {
                    g.vault.data = previous;
                    return Err(error);
                }
                drop(g);
                self.notify();
                Ok(Value::Null)
            }
            "editAccount" => {
                let id = target()?;
                let description = text("description", "");
                if description.chars().count() > MAX_NOTES_LEN {
                    return Err("Notes are limited to 5,000 characters.".into());
                }
                let fields: Option<HashMap<String, String>> = p
                    .get("fields")
                    .and_then(|f| serde_json::from_value(f.clone()).ok());
                let alias: String = text("alias", "")
                    .trim()
                    .chars()
                    .take(MAX_ALIAS_LEN)
                    .collect();
                let group = text("group", "").trim().to_string();
                let auto = flag("autoRelaunch");
                let username = self.lock().vault.change(|data| {
                    let a = data
                        .accounts
                        .iter_mut()
                        .find(|a| a.id == id)
                        .ok_or("Account not found.")?;
                    a.alias = alias;
                    a.group = group;
                    a.description = description;
                    if let Some(f) = fields {
                        a.fields = f;
                    }
                    a.auto_relaunch = auto;
                    a.relaunch_seconds = number("relaunchSeconds", DEFAULT_RELAUNCH)
                        .clamp(MIN_RELAUNCH, MAX_RELAUNCH)
                        as i32;
                    edit_relaunch(
                        a,
                        crate::launch::LaunchTarget {
                            place_id: number("placeId", 0),
                            job_id: text("jobId", ""),
                            mode: text("launchMode", "game"),
                            user_id: number("followUserId", 0),
                        },
                    )?;
                    Ok(a.username.clone())
                })?;
                if !auto {
                    self.cancel_relaunch(id);
                }
                self.info(&format!("Updated @{username}."));
                Ok(Value::Null)
            }
            "refresh" => {
                self.require_live()?;
                let mut names = HashMap::new();
                for id in ids(p)? {
                    let Ok(account) = self.find(id) else {
                        continue;
                    };
                    let outcome = self
                        .api
                        .refresh(&account.security_token, account.user_id)
                        .await;
                    // A sign-in during the request makes this answer stale.
                    if !self.find(id).is_ok_and(|a| a.security_token == account.security_token) {
                        continue;
                    }
                    match outcome {
                        Ok((identity, status, robux, thumbnail)) => {
                            names.insert(id, (identity.username, identity.display_name));
                            self.update_account(id, |a| {
                                a.rt.status = status;
                                a.rt.last_error.clear();
                                a.rt.robux = robux;
                                a.rt.thumbnail = thumbnail;
                            });
                        }
                        Err(e) => {
                            self.set_failure(
                                id,
                                &e.message,
                                "",
                                e.requires_login(),
                                "Refresh failed",
                            );
                            self.log(
                                &format!(
                                    "@{}: {}",
                                    account.username,
                                    self.find(id).map(|a| a.rt.last_error).unwrap_or_default()
                                ),
                                "error",
                            );
                        }
                    }
                    self.notify();
                    tokio::time::sleep(std::time::Duration::from_millis(REFRESH_GAP_MS)).await;
                }
                if !names.is_empty() {
                    self.lock().vault.change(|data| {
                        for a in &mut data.accounts {
                            if let Some((username, display_name)) = names.remove(&a.id) {
                                a.username = username;
                                a.display_name = display_name;
                            }
                        }
                        Ok(())
                    })?;
                }
                self.info("Account refresh finished.");
                Ok(Value::Null)
            }
            "launch" => {
                let r = self
                    .launch(
                        ids(p)?,
                        number("placeId", 0),
                        text("jobId", ""),
                        text("mode", "game"),
                        number("userId", 0),
                        false,
                        CancellationToken::new(),
                    )
                    .await?;
                Ok(
                    json!({ "requested": r.requested, "launched": r.launched, "failed": r.failed, "cancelled": r.cancelled }),
                )
            }
            "cancelLaunch" => {
                if let Some(t) = self.active_launch.lock().unwrap().as_ref() {
                    t.cancel();
                }
                self.info("Launch queue cancellation requested.");
                Ok(Value::Null)
            }
            "stop" => {
                let mut failures = Vec::new();
                for id in ids(p)? {
                    if let Err(error) = self.find(id).and_then(|a| self.stop_account(&a)) {
                        failures.push(error);
                    }
                }
                self.notify();
                if failures.is_empty() {
                    Ok(Value::Null)
                } else {
                    Err(failures.join(" "))
                }
            }
            "addGame" => {
                self.require_live()?;
                let game = self.api.game(number("placeId", 0)).await?;
                let name = game.name.clone();
                self.lock().vault.change(|data| {
                    if !data.games.iter().any(|x| x.place_id == game.place_id) {
                        data.games.push(game);
                    }
                    Ok(())
                })?;
                self.info(&format!("Added {name} to your library."));
                Ok(Value::Null)
            }
            "favorite" => {
                self.lock().vault.change(|data| {
                    let place = number("placeId", 0);
                    let game = data
                        .games
                        .iter_mut()
                        .find(|x| x.place_id == place)
                        .ok_or("Place not found.")?;
                    game.favorite = !game.favorite;
                    Ok(())
                })?;
                self.notify();
                Ok(Value::Null)
            }
            "removeGame" => {
                self.lock().vault.change(|data| {
                    let place = number("placeId", 0);
                    data.games.retain(|x| x.place_id != place);
                    Ok(())
                })?;
                self.notify();
                Ok(Value::Null)
            }
            "servers" => {
                self.require_live()?;
                Ok(self
                    .api
                    .servers(number("placeId", 0), &text("cursor", ""))
                    .await?)
            }
            "settings" => {
                // Held from saving to applying, so each request reports its own result.
                let gate = self.settings_gate.lock().unwrap_or_else(|e| e.into_inner());
                self.lock().vault.change(|data| {
                    let s = &mut data.settings;
                    s.multi_instance = flag("multiInstance");
                    s.launch_delay =
                        number("launchDelay", DEFAULT_DELAY).clamp(MIN_DELAY, MAX_DELAY) as i32;
                    s.hide_usernames = flag("hideUsernames");
                    s.remember_windows = flag("rememberWindows");
                    s.close_previous = flag("closePrevious");
                    s.api_enabled = flag("apiEnabled");
                    s.api_port = number("apiPort", DEFAULT_PORT).clamp(MIN_PORT, MAX_PORT) as i32;
                    s.accent = if text("accent", "") == "violet" {
                        "violet".into()
                    } else {
                        "blue".into()
                    };
                    Ok(())
                })?;
                let applied = self.reconcile_settings();
                drop(gate);
                self.notify();
                if let Err(error) = applied {
                    self.save_vault()?;
                    return Err(error);
                }
                self.info("Settings saved.");
                Ok(Value::Null)
            }
            "nexusSend" => {
                self.require_live()?;
                let message = text("message", "");
                let ids = ids(p)?;
                let server = self
                    .lock()
                    .server
                    .as_ref()
                    .map(|s| s.clients_handle())
                    .ok_or("Enable local controls in Settings first.")?;
                server.send(&ids, &message)?;
                self.info("Sent a command to connected Nexus clients.");
                Ok(Value::Null)
            }
            "accountTool" => {
                self.require_live()?;
                let account = self.find(target()?)?;
                // These act as the saved session, so it must be this account's.
                if text("tool", "") != "profile"
                    && self.api.identify(&account.security_token).await?.user_id != account.user_id
                {
                    return Err("This saved session belongs to another account. Refresh the selected account's sign-in.".into());
                }
                let result = self
                    .api
                    .account_tool(
                        &account.security_token,
                        account.user_id,
                        &text("tool", ""),
                        &text("value", ""),
                    )
                    .await?;
                self.info(&format!(
                    "@{}: {} completed.",
                    account.username,
                    text("tool", "")
                ));
                Ok(result)
            }
            _ => Err("Unknown command.".into()),
        }
    }

    /// Removes accounts from the vault. Their browser windows and profiles
    /// belong to the UI host, which cleans them up after this succeeds.
    pub fn remove_accounts(&self, ids: &[Uuid]) -> Res<()> {
        {
            let mut g = self.lock();
            g.vault.change(|data| {
                if ids
                    .iter()
                    .any(|id| !data.accounts.iter().any(|a| a.id == *id))
                {
                    return Err("Account not found.".into());
                }
                data.accounts.retain(|a| !ids.contains(&a.id));
                Ok(())
            })?;
            for id in ids {
                if let Some(token) = g.relaunch.remove(id) {
                    token.cancel();
                }
            }
        }
        self.info("Removed selected accounts from Orbit.");
        Ok(())
    }

    pub fn cancel_relaunch(&self, id: Uuid) {
        if let Some(t) = self.lock().relaunch.remove(&id) {
            t.cancel();
        }
    }
}

pub fn ids(p: &Value) -> Res<Vec<Uuid>> {
    let list = p
        .get("ids")
        .and_then(Value::as_array)
        .ok_or("ids required")?;
    let mut out: Vec<Uuid> = vec![];
    for v in list {
        let id = Uuid::parse_str(v.as_str().unwrap_or(""))
            .map_err(|_| "Account not found.".to_string())?;
        if !out.contains(&id) {
            out.push(id);
        }
    }
    Ok(out)
}

fn edit_relaunch(a: &mut Account, mut target: crate::launch::LaunchTarget) -> Res<()> {
    if target.mode == "follow" {
        target.place_id = 0;
        target.job_id.clear();
    } else {
        target.user_id = 0;
    }
    if target.mode != "game" || target.place_id != 0 || !target.job_id.is_empty() {
        target.validate()?;
    }
    a.place_id = target.place_id;
    a.job_id = target.job_id;
    a.launch_mode = target.mode;
    a.follow_user_id = target.user_id;
    Ok(())
}

fn commit_session(
    vault: &mut Vault,
    identity: crate::roblox::Identity,
    cookie: String,
    expected_user: Option<i64>,
    cancel: &CancellationToken,
) -> Res<Account> {
    if cancel.is_cancelled() {
        return Err("Sign-in cancelled.".into());
    }
    if expected_user.is_some_and(|expected| expected != identity.user_id) {
        return Err("This login belongs to a different Roblox account. Choose the correct saved login; the selected account was not changed.".into());
    }
    let incoming = Account {
        user_id: identity.user_id,
        username: identity.username.clone(),
        display_name: identity.display_name.clone(),
        security_token: cookie,
        ..Account::default()
    };
    vault.change(|data| {
        Vault::merge_into(data, vec![incoming])?;
        let account = data
            .accounts
            .iter_mut()
            .find(|a| a.user_id == identity.user_id)
            .ok_or("Account was not saved.")?;
        account.username = identity.username;
        account.display_name = identity.display_name;
        account.rt.status = "Offline".into();
        account.rt.last_error.clear();
        Ok(account.clone())
    })
}

#[cfg(test)]
mod session_tests {
    use super::*;

    fn vault() -> Vault {
        Vault::new(&std::env::temp_dir().join(format!("orbit-session-test-{}", Uuid::new_v4())))
    }
    fn identity(id: i64) -> crate::roblox::Identity {
        crate::roblox::Identity {
            user_id: id,
            username: "synthetic-user".into(),
            display_name: "Synthetic".into(),
        }
    }

    #[test]
    fn editing_follow_target_as_public_clears_the_follow_id() {
        let mut a = Account {
            launch_mode: "follow".into(),
            follow_user_id: 42,
            ..Default::default()
        };
        edit_relaunch(
            &mut a,
            crate::launch::LaunchTarget {
                place_id: 123,
                job_id: "job".into(),
                mode: "game".into(),
                user_id: 42,
            },
        )
        .unwrap();
        assert_eq!(
            (a.launch_mode.as_str(), a.place_id, a.follow_user_id),
            ("game", 123, 0)
        );
        assert!(
            edit_relaunch(
                &mut a,
                crate::launch::LaunchTarget {
                    place_id: 123,
                    job_id: String::new(),
                    mode: "private".into(),
                    user_id: 0,
                }
            )
            .is_err()
        );
        assert_eq!(a.job_id, "job");
    }

    #[test]
    fn cancelled_validation_cannot_save_or_recreate_an_account() {
        let mut vault = vault();
        let cancel = CancellationToken::new();
        cancel.cancel();
        assert!(
            commit_session(
                &mut vault,
                identity(42),
                "fake-cookie-12345678901234567890".into(),
                Some(42),
                &cancel
            )
            .is_err()
        );
        assert!(vault.data.accounts.is_empty());
        assert!(!vault.file().exists());
    }

    #[test]
    fn validation_rejects_a_different_account_before_saving() {
        let mut vault = vault();
        assert!(
            commit_session(
                &mut vault,
                identity(99),
                "fake-cookie-12345678901234567890".into(),
                Some(42),
                &CancellationToken::new()
            )
            .is_err()
        );
        assert!(vault.data.accounts.is_empty());
        assert!(!vault.file().exists());
    }

    #[test]
    fn validated_session_keeps_alias_and_account_id() {
        let mut vault = vault();
        let original = Account {
            user_id: 42,
            username: "old-name".into(),
            alias: "Keep alias".into(),
            security_token: "old-fake-cookie-1234567890123456".into(),
            ..Default::default()
        };
        vault.merge(vec![original]).unwrap();
        let id = vault.data.accounts[0].id;
        let saved = commit_session(
            &mut vault,
            identity(42),
            "new-fake-cookie-1234567890123456".into(),
            Some(42),
            &CancellationToken::new(),
        )
        .unwrap();
        assert_eq!(saved.id, id);
        assert_eq!(saved.alias, "Keep alias");
        assert_eq!(saved.rt.status, "Offline");
        let mut reopened = Vault::new(&vault.dir);
        reopened.load().unwrap();
        assert_eq!(reopened.data.accounts[0].username, "synthetic-user");
    }
}
