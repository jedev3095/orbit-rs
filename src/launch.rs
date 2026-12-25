use crate::app::{App, Res};
use crate::limits::*;
use crate::models::*;
use crate::platform;
use rand::RngExt;
use std::sync::Arc;
use std::time::Duration;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

pub struct LaunchTarget {
    pub place_id: i64,
    pub job_id: String,
    pub mode: String,
    pub user_id: i64,
}

fn enc(value: &str) -> String {
    url::form_urlencoded::byte_serialize(value.as_bytes()).collect()
}

#[derive(Debug, PartialEq)]
pub enum PrivateServerInput {
    Link(String),
    Share(String),
    Access(String),
}

pub struct PrivateServer {
    pub access_code: String,
    pub link_code: String,
}

impl PrivateServerInput {
    pub fn parse(input: &str, place: i64) -> Res<Self> {
        let input = input.trim();
        let prefixed;
        let input = if input.starts_with("www.roblox.com/") || input.starts_with("roblox.com/") {
            prefixed = format!("https://{input}");
            prefixed.as_str()
        } else {
            input
        };
        if input.contains("://") {
            let url = url::Url::parse(input).map_err(|_| "Invalid private-server link.")?;
            if url.scheme() != "https"
                || !matches!(
                    url.host_str(),
                    Some("www.roblox.com" | "web.roblox.com" | "roblox.com")
                )
                || !url.username().is_empty()
                || url.password().is_some()
                || url.port().is_some()
            {
                return Err("Use an HTTPS private-server link from roblox.com.".into());
            }
            let parts: Vec<_> = url.path_segments().into_iter().flatten().collect();
            let get = |key: &str| -> Res<Option<String>> {
                let values: Vec<_> = url
                    .query_pairs()
                    .filter(|(k, _)| k == key)
                    .map(|(_, v)| v.into_owned())
                    .collect();
                if values.len() > 1 {
                    return Err("The private-server link contains duplicate parameters.".into());
                }
                Ok(values.into_iter().next())
            };
            let embedded = if parts.first() == Some(&"games") {
                parts.get(1).and_then(|p| p.parse::<i64>().ok())
            } else {
                None
            };
            let embedded = embedded.or(get("placeId")?.and_then(|p| p.parse().ok()));
            if embedded.is_some_and(|p| p != place) {
                return Err(
                    "The private-server link belongs to a different place. Use its place ID."
                        .into(),
                );
            }
            if parts.as_slice() == ["share"] {
                if !get("type")?.is_some_and(|t| t.eq_ignore_ascii_case("Server")) {
                    return Err("This Roblox share link is not a private-server invite.".into());
                }
                let code = get("code")?.ok_or("The share link is missing its code.")?;
                if !share_code(&code) {
                    return Err("Invalid private-server share code.".into());
                }
                return Ok(Self::Share(code));
            }
            if parts.first() != Some(&"games") {
                return Err(
                    "Unsupported private-server link. Use the full Roblox server invite.".into(),
                );
            }
            if let Some(code) = get("accessCode")? {
                if code.len() != 36 || uuid::Uuid::parse_str(&code).is_err() {
                    return Err("Invalid private-server access code.".into());
                }
                return Ok(Self::Access(code));
            }
            let code = get("privateServerLinkCode")?
                .or(get("linkCode")?)
                .ok_or("The link does not contain a private-server code.")?;
            if !link_code(&code) {
                return Err("Invalid private-server link code.".into());
            }
            return Ok(Self::Link(code));
        }
        if input.len() == 36 && uuid::Uuid::parse_str(input).is_ok() {
            return Ok(Self::Access(input.into()));
        }
        if link_code(input) {
            return Ok(Self::Link(input.into()));
        }
        if share_code(input) {
            return Ok(Self::Share(input.into()));
        }
        Err(
            "Paste a full Roblox private-server invite, its numeric link code, or its share code."
                .into(),
        )
    }
}
fn link_code(value: &str) -> bool {
    (8..=128).contains(&value.len()) && value.bytes().all(|c| c.is_ascii_digit())
}
fn share_code(value: &str) -> bool {
    value.len() == 32 && value.bytes().all(|c| c.is_ascii_hexdigit())
}

impl LaunchTarget {
    pub fn validate(&self) -> Res<()> {
        if !matches!(self.mode.as_str(), "game" | "private" | "follow") {
            return Err("Unknown launch mode.".into());
        }
        if self.mode == "follow" {
            if self.user_id <= 0 || self.place_id != 0 {
                return Err("Follow requires userId; omit placeId.".into());
            }
        } else if self.place_id <= 0 || self.user_id != 0 {
            return Err("Game and private launches require placeId; omit userId.".into());
        }
        if self.mode == "private" {
            PrivateServerInput::parse(&self.job_id, self.place_id)?;
        }
        Ok(())
    }

    pub fn query(&self, tracker: &str) -> Res<String> {
        self.query_with_private(tracker, None)
    }

    pub fn query_with_private(
        &self,
        tracker: &str,
        private: Option<&PrivateServer>,
    ) -> Res<String> {
        self.validate()?;
        let job = self.job_id.trim().is_empty();
        Ok(match self.mode.as_str() {
            "follow" => format!("request=RequestFollowUser&userId={}", self.user_id),
            "private" => {
                let server =
                    private.ok_or("Resolve the private-server invite before launching.")?;
                format!(
                    "request=RequestPrivateGame&placeId={}&browserTrackerId={}&accessCode={}&linkCode={}",
                    self.place_id,
                    enc(tracker),
                    enc(&server.access_code),
                    enc(&server.link_code)
                )
            }
            _ => format!(
                "request=RequestGame{}&placeId={}&browserTrackerId={tracker}&isPlayTogetherGame=false{}",
                if job { "" } else { "Job" },
                self.place_id,
                if job {
                    String::new()
                } else {
                    format!("&gameId={}", enc(&self.job_id))
                }
            ),
        })
    }
}

impl App {
    #[allow(clippy::too_many_arguments)]
    pub async fn launch(
        self: &Arc<Self>,
        ids: Vec<Uuid>,
        place_id: i64,
        job_id: String,
        mode: String,
        user_id: i64,
        automatic: bool,
        cancel: CancellationToken,
    ) -> Res<LaunchResult> {
        self.require_live()?;
        let target = LaunchTarget {
            place_id,
            job_id: job_id.clone(),
            mode: mode.clone(),
            user_id,
        };
        target.validate()?;
        if ids.is_empty() {
            return Err("Select accounts to launch.".into());
        }
        if ids.len() > 1 && !self.lock().vault.data.settings.multi_instance {
            return Err("Enable Multiple Roblox instances in Settings first.".into());
        }
        if !automatic {
            for id in &ids {
                self.cancel_relaunch(*id);
                self.find(*id)?;
                self.update_account(*id, |a| a.rt.relaunch_attempts = 0);
            }
        }
        // Taken before queueing: a later Stop removes that account from this request.
        let stops: Vec<u64> = ids.iter().map(|id| self.stop_count(*id)).collect();
        let _permit = tokio::select! {
            p = self.queue.acquire() => p.map_err(|_| "Orbit is shutting down.".to_string())?,
            _ = cancel.cancelled() => return Err("Launch cancelled.".into()),
            _ = self.lifetime.cancelled() => return Err("Orbit is shutting down.".into()),
        };
        let active = cancel.child_token();
        *self.active_launch.lock().unwrap() = Some(active.clone());
        self.lock().launching = true;
        self.notify();
        let (mut launched, mut failed, mut cancelled) = (0usize, 0usize, false);
        'queue: for (id, stops) in ids.iter().zip(stops) {
            if self.stop_count(*id) != stops {
                continue;
            }
            if active.is_cancelled() || self.lifetime.is_cancelled() {
                cancelled = true;
                break;
            }
            let Ok(account) = self.find(*id) else {
                failed += 1;
                continue;
            };
            let mut ticket = String::new();
            let outcome: Result<String, (String, bool)> = async {
                self.update_account(*id, |a| a.rt.last_error.clear());
                self.ensure_multi().map_err(|e| (e, false))?;
                let private = if mode=="private" {
                    let input=PrivateServerInput::parse(&job_id,place_id).map_err(|e|(e,false))?;
                    Some(tokio::select! {
                        p=self.api.private_server(&account.security_token, account.user_id,place_id,&input)=>p.map_err(|e|(e.message.clone(),e.requires_login()))?,
                        _=active.cancelled()=>return Err(("cancelled".to_string(),false)),
                    })
                } else {None};
                ticket = tokio::select! {
                    t = self.api.ticket(&account.security_token, account.user_id) => t.map_err(|e| (e.message.clone(), e.requires_login()))?,
                    _ = active.cancelled() => return Err(("cancelled".to_string(), false)),
                };
                if self.find(*id).is_err() { return Err(("The account was removed.".to_string(), false)); }
                if self.lock().vault.data.settings.close_previous {
                    self.stop_process(*id).map_err(|e| (e, false))?;
                }
                let tracker = rand::rng().random_range(MIN_TRACKER..MAX_TRACKER).to_string();
                let query = target.query_with_private(&tracker,private.as_ref()).map_err(|e| (e, false))?;
                let launcher = format!("https://assetgame.roblox.com/game/PlaceLauncher.ashx?{query}");
                let url = format!("roblox-player:1+launchmode:play+gameinfo:{ticket}+launchtime:{}+placelauncherurl:{}+browsertrackerid:{tracker}+robloxLocale:en_us+gameLocale:en_us+channel:+LaunchExp:InApp", chrono::Utc::now().timestamp_millis(), enc(&launcher));
                // Recorded before dispatch so a Stop during the call has something to act on.
                let previous = {
                    let mut g = self.lock();
                    if active.is_cancelled() {
                        return Err(("cancelled".to_string(), false));
                    }
                    if g.stop_requests.get(id).copied().unwrap_or(0) != stops {
                        return Err(("stopped".to_string(), false));
                    }
                    let Some(a) = g.vault.data.accounts.iter_mut().find(|a| a.id == *id) else {
                        return Err(("The account was removed.".to_string(), false));
                    };
                    std::mem::replace(&mut a.rt.tracker, tracker.clone())
                };
                if let Err(error) = platform::start_protocol(&url) {
                    self.update_account(*id, |a| {
                        if a.rt.tracker == tracker {
                            a.rt.tracker = previous;
                        }
                    });
                    self.lock().stopped_launches.remove(&tracker);
                    return Err((error, false));
                }
                Ok(tracker)
            }.await;
            match outcome {
                Ok(tracker) => {
                    launched += 1;
                    self.info(&format!("Launching @{}.", account.username));
                    let saved = {
                        let mut g = self.lock();
                        // A different tracker means it was stopped during dispatch.
                        let current = g.vault.data.accounts.iter_mut().find(|a| a.id == *id);
                        if let Some(a) = current.filter(|a| a.rt.tracker == tracker) {
                            a.rt.process_id = None;
                            a.rt.process_started = None;
                            a.rt.process_name.clear();
                            a.rt.status = "Launching".into();
                        }
                        g.vault.change(|data| record_launch(data, *id, &target))
                    };
                    if let Err(error) = saved {
                        self.log(&format!("Could not save launch history: {error}"), "error");
                    }
                    let app = self.clone();
                    let id = *id;
                    tokio::spawn(async move { app.associate(id, tracker).await });
                }
                Err((message, _)) if message == "stopped" => {}
                Err((message, _)) if message == "cancelled" => {
                    cancelled = true;
                    break 'queue;
                }
                Err((message, requires_login)) => {
                    failed += 1;
                    self.set_failure(*id, &message, &ticket, requires_login, "Launch failed");
                    let shown = self.find(*id).map(|a| a.rt.last_error).unwrap_or(message);
                    self.log(&format!("@{}: {shown}", account.username), "error");
                }
            }
            if Some(id) != ids.last() {
                let seconds = self.lock().vault.data.settings.launch_delay.max(1) as u64;
                tokio::select! { _ = tokio::time::sleep(Duration::from_secs(seconds)) => {}, _ = active.cancelled() => { cancelled = true; break; } }
            }
        }
        if cancelled {
            self.info("Launch queue cancelled.");
        }
        *self.active_launch.lock().unwrap() = None;
        self.lock().launching = false;
        self.notify();
        Ok(LaunchResult {
            requested: ids.len(),
            launched,
            failed,
            cancelled,
        })
    }

    async fn associate(self: Arc<Self>, id: Uuid, tracker: String) {
        for _ in 0..ASSOCIATE_TRIES {
            tokio::select! { _ = tokio::time::sleep(Duration::from_secs(1)) => {}, _ = self.lifetime.cancelled() => return }
            {
                let g = self.lock();
                let current = g
                    .vault
                    .data
                    .accounts
                    .iter()
                    .any(|a| a.id == id && a.rt.tracker == tracker);
                if !current && !g.stopped_launches.contains(&tracker) {
                    return;
                }
            }
            let t = tracker.clone();
            let Ok(Some(identity)) = tokio::task::spawn_blocking(move || platform::find(&t)).await
            else {
                continue;
            };
            let window = {
                // One lock for this check and publishing the process, so Stop cannot slip between.
                let mut g = self.lock();
                if g.stopped_launches.remove(&tracker) {
                    drop(g);
                    let (pid, started) = (Some(identity.id), Some(identity.started));
                    if !platform::stop(pid, started, &identity.name) {
                        self.log("A client that was stopped while starting is still running.", "warning");
                    }
                    return;
                }
                let remember = g.vault.data.settings.remember_windows;
                let Some(account) = g.vault.data.accounts.iter_mut().find(|a| a.id == id) else {
                    return;
                };
                if !associate_if_current(account, &tracker, &identity) {
                    return;
                }
                remember
                    .then(|| account.fields.get("Orbit.Window").cloned())
                    .flatten()
            };
            if let Some(text) = window {
                platform::restore_window(identity.id, &text);
            }
            self.notify();
            return;
        }
        self.lock().stopped_launches.remove(&tracker);
        let message = "The client launch was requested, but its process could not be verified. Automatic retries are paused to avoid opening extra clients.";
        let name = self.update_account(id, |a| {
            (a.rt.tracker == tracker).then(|| {
                a.rt.status = "Launch unverified".into();
                a.rt.last_error = message.into();
                a.username.clone()
            })
        });
        if let Some(name) = name.flatten() {
            self.log(&format!("@{name}: {message}"), "warning");
        }
    }

    fn stop_process(&self, id: Uuid) -> Res<()> {
        if self.demo {
            return self.find(id).map(drop);
        }
        // Marking a pending launch and clearing its tracker happen under one lock.
        let mut g = self.lock();
        let inner = &mut *g;
        let a = inner
            .vault
            .data
            .accounts
            .iter_mut()
            .find(|a| a.id == id)
            .ok_or("Account not found.")?;
        let tracker = a.rt.tracker.clone();
        // A client that already exited counts as stopped.
        stop_tracked(a, |pid, started, name| {
            platform::stop(pid, started, name) || !platform::is_running(pid, started, name)
        })?;
        // A newer launch may still be starting beside the process just stopped.
        if !tracker.is_empty() {
            inner.stopped_launches.insert(tracker);
        }
        Ok(())
    }

    fn stop_count(&self, id: Uuid) -> u64 {
        self.lock().stop_requests.get(&id).copied().unwrap_or(0)
    }

    pub fn stop_account(&self, a: &Account) -> Res<()> {
        *self.lock().stop_requests.entry(a.id).or_default() += 1;
        self.cancel_relaunch(a.id);
        self.stop_process(a.id)?;
        self.info(&format!("Stopped tracking @{}.", a.username));
        Ok(())
    }

    pub fn watch(self: &Arc<Self>) {
        if self.demo {
            return;
        }
        let accounts = self.lock().vault.data.accounts.clone();
        let remember = self.lock().vault.data.settings.remember_windows;
        for a in accounts {
            if !a.auto_relaunch {
                self.cancel_relaunch(a.id);
            }
            if App::is_running(&a) {
                if remember {
                    if let Some(pid) = a.rt.process_id {
                        if let Some(rect) = platform::capture_window(pid) {
                            self.update_account(a.id, |x| {
                                x.fields.insert("Orbit.Window".into(), rect);
                            });
                        }
                    }
                }
                continue;
            }
            if a.rt.process_id.is_none() {
                continue;
            }
            let closed = self.update_account(a.id, |x| {
                if x.rt.process_id != a.rt.process_id
                    || x.rt.process_started != a.rt.process_started
                    || x.rt.tracker != a.rt.tracker
                {
                    return false;
                }
                x.rt.process_id = None;
                x.rt.process_started = None;
                x.rt.process_name.clear();
                x.rt.status = "Closed".into();
                x.auto_relaunch
            });
            if closed == Some(true) {
                self.schedule_relaunch(a.id);
            }
        }
        self.notify();
    }

    fn schedule_relaunch(self: &Arc<Self>, id: Uuid) {
        let token = self.lifetime.child_token();
        {
            let mut g = self.lock();
            if g.relaunch.contains_key(&id) {
                return;
            }
            let Some(a) = g.vault.data.accounts.iter().find(|a| a.id == id) else {
                return;
            };
            if a.rt.relaunch_attempts >= RETRY_LIMIT {
                drop(g);
                self.give_up(id);
                return;
            }
            g.relaunch.insert(id, token.clone());
        }
        let app = self.clone();
        tokio::spawn(async move {
            app.retry(id, token.clone()).await;
            let mut g = app.lock();
            if g.relaunch
                .get(&id)
                .is_some_and(|t| t.is_cancelled() == token.is_cancelled())
            {
                g.relaunch.remove(&id);
            }
        });
    }

    async fn retry(self: &Arc<Self>, id: Uuid, token: CancellationToken) {
        loop {
            if token.is_cancelled() {
                return self.clear_queued(id);
            }
            let Ok(mut account) = self.find(id) else {
                return;
            };
            if account.rt.relaunch_attempts >= RETRY_LIMIT {
                break;
            }
            let attempts = self
                .update_account(id, |a| {
                    a.rt.relaunch_attempts += 1;
                    a.rt.status =
                        format!("Relaunch queued ({}/{RETRY_LIMIT})", a.rt.relaunch_attempts);
                    a.rt.relaunch_attempts
                })
                .unwrap_or(RETRY_LIMIT);
            self.notify();
            let wait = (account.relaunch_seconds.max(1) as f64) * 2f64.powi(attempts as i32 - 1);
            tokio::select! { _ = tokio::time::sleep(Duration::from_secs_f64(wait)) => {}, _ = token.cancelled() => return self.clear_queued(id) }
            let Ok(fresh) = self.find(id) else { return };
            account = fresh;
            if !account.auto_relaunch || App::is_running(&account) {
                return self.clear_queued(id);
            }
            match self
                .launch(
                    vec![id],
                    account.place_id,
                    account.job_id.clone(),
                    account.launch_mode.clone(),
                    account.follow_user_id,
                    true,
                    token.clone(),
                )
                .await
            {
                Ok(r) if r.cancelled => return self.clear_queued(id),
                Ok(r) if r.launched > 0 => return,
                Ok(_) => {}
                Err(_) if token.is_cancelled() => return self.clear_queued(id),
                Err(_) => break,
            }
        }
        if !token.is_cancelled() {
            self.give_up(id);
        }
    }

    /// A cancelled relaunch must not keep showing as queued.
    fn clear_queued(&self, id: Uuid) {
        self.update_account(id, |a| {
            if a.rt.status.starts_with("Relaunch queued") {
                a.rt.status = "Closed".into();
            }
        });
    }

    fn give_up(&self, id: Uuid) {
        let Some((name, message)) = self.update_account(id, |a| {
            a.rt.status = "Relaunch gave up".into();
            a.rt.last_error = format!(
                "Automatic relaunch stopped after {} attempts. Launch manually to reset. {}",
                a.rt.relaunch_attempts, a.rt.last_error
            );
            (a.username.clone(), a.rt.last_error.clone())
        }) else {
            return;
        };
        self.log(&format!("@{name}: {message}"), "warning");
    }
}

fn record_launch(data: &mut Database, id: Uuid, target: &LaunchTarget) -> Res<()> {
    let a = data
        .accounts
        .iter_mut()
        .find(|a| a.id == id)
        .ok_or("Account not found.")?;
    let now = chrono::Utc::now();
    a.last_use = Some(now);
    a.place_id = target.place_id;
    a.job_id = if target.mode == "follow" {
        String::new()
    } else {
        target.job_id.clone()
    };
    a.launch_mode = target.mode.clone();
    a.follow_user_id = target.user_id;
    if target.mode != "follow" {
        if let Some(game) = data
            .games
            .iter_mut()
            .find(|game| game.place_id == target.place_id)
        {
            game.last_played = now;
        }
    }
    Ok(())
}

fn stop_tracked(
    a: &mut Account,
    stop: impl FnOnce(Option<u32>, Option<u64>, &str) -> bool,
) -> Res<()> {
    if a.rt.process_id.is_some() {
        if !stop(a.rt.process_id, a.rt.process_started, &a.rt.process_name) {
            return Err(format!(
                "Could not confirm that @{} stopped. Kept process tracking.",
                a.username
            ));
        }
        a.rt.process_id = None;
        a.rt.process_started = None;
        a.rt.process_name.clear();
    }
    a.rt.tracker.clear();
    a.rt.status = "Stopped".into();
    Ok(())
}

fn associate_if_current(
    account: &mut Account,
    tracker: &str,
    process: &platform::ProcessIdentity,
) -> bool {
    if account.rt.tracker != tracker {
        return false;
    }
    account.rt.process_id = Some(process.id);
    account.rt.process_started = Some(process.started);
    account.rt.process_name = process.name.clone();
    account.rt.status = "Running".into();
    true
}

#[cfg(test)]
mod association_tests {
    use super::*;

    #[test]
    fn failed_stop_preserves_identity_and_tracker() {
        let mut a = Account::default();
        a.rt.process_id = Some(10);
        a.rt.process_started = Some(20);
        a.rt.process_name = platform::PLAYER.into();
        a.rt.tracker = "active".into();
        assert!(stop_tracked(&mut a, |_, _, _| false).is_err());
        assert_eq!(a.rt.process_id, Some(10));
        assert_eq!(a.rt.process_started, Some(20));
        assert_eq!(a.rt.process_name, platform::PLAYER);
        assert_eq!(a.rt.tracker, "active");
        stop_tracked(&mut a, |_, _, _| true).unwrap();
        assert!(a.rt.process_id.is_none() && a.rt.tracker.is_empty());
    }

    #[test]
    fn history_records_only_matching_launched_games() {
        let mut db = Database::default();
        db.accounts.push(Account::default());
        db.games.push(Game {
            place_id: 123,
            last_played: chrono::DateTime::UNIX_EPOCH,
            ..Game::default()
        });
        let id = db.accounts[0].id;
        let target = LaunchTarget {
            place_id: 123,
            job_id: String::new(),
            mode: "game".into(),
            user_id: 0,
        };
        assert!(record_launch(&mut db, Uuid::new_v4(), &target).is_err());
        assert_eq!(db.games[0].last_played, chrono::DateTime::UNIX_EPOCH);
        record_launch(&mut db, id, &target).unwrap();
        assert_eq!(Some(db.games[0].last_played), db.accounts[0].last_use);
    }

    #[test]
    fn old_lookup_does_not_undo_stop_or_replace_a_newer_process() {
        let mut account = Account::default();
        let process = platform::ProcessIdentity {
            id: 10,
            started: 100,
            name: platform::PLAYER.into(),
        };
        assert!(!associate_if_current(&mut account, "old-tracker", &process));
        assert!(account.rt.process_id.is_none());
        account.rt.tracker = "new-tracker".into();
        account.rt.process_id = Some(20);
        assert!(!associate_if_current(&mut account, "old-tracker", &process));
        assert_eq!(account.rt.process_id, Some(20));
        assert!(associate_if_current(&mut account, "new-tracker", &process));
        assert_eq!(account.rt.process_id, Some(10));
        assert_eq!(account.rt.process_started, Some(100));
    }
}
