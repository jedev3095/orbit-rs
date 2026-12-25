use crate::app::{App, UserEvent};
use crate::limits::*;
use serde_json::{Value, json};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[derive(Default)]
pub struct RefreshState {
    pub running: bool,
    pub current: Option<Uuid>,
    pub total: usize,
    pub processed: usize,
    pub healthy: usize,
    pub refreshed: usize,
    pub skipped: usize,
    pub failed: usize,
    pub phase: String,
    pub batch: Option<CancellationToken>,
    pub current_token: Option<CancellationToken>,
}

impl RefreshState {
    pub fn state(&self) -> Value {
        json!({ "running": self.running, "currentAccountId": self.current, "total": self.total, "processed": self.processed, "healthy": self.healthy, "refreshed": self.refreshed, "skipped": self.skipped, "failed": self.failed, "phase": self.phase })
    }
}

impl App {
    pub fn refresh_running(&self) -> bool {
        self.lock().refresh.running
    }
    pub fn refresh_current(&self) -> Option<Uuid> {
        self.lock().refresh.current
    }
    pub fn skip_current(&self) {
        if let Some(t) = self.lock().refresh.current_token.as_ref() {
            t.cancel();
        }
    }
    pub fn stop_refresh(&self) {
        let mut g = self.lock();
        if g.refresh.running {
            g.refresh.phase = "Stopping".into();
            if let Some(b) = g.refresh.batch.as_ref() {
                b.cancel();
            }
        }
        drop(g);
        self.notify();
    }

    pub fn start_refresh(self: &Arc<Self>) -> Result<(), String> {
        if self.demo {
            return Err("Session refresh is unavailable in demo mode.".into());
        }
        let ids: Vec<Uuid> = {
            let mut g = self.lock();
            if g.refresh.running {
                return Ok(());
            }
            if !g.creds.available {
                return Err(
                    "Recover the local password vault before refreshing expired accounts.".into(),
                );
            }
            let ids: Vec<Uuid> = g.vault.data.accounts.iter().map(|a| a.id).collect();
            let batch = self.lifetime.child_token();
            g.refresh = RefreshState {
                running: true,
                total: ids.len(),
                phase: "Checking sessions".into(),
                batch: Some(batch),
                ..Default::default()
            };
            ids
        };
        self.notify();
        let app = self.clone();
        tokio::spawn(async move { app.run_refresh(ids).await });
        Ok(())
    }

    async fn run_refresh(self: Arc<Self>, ids: Vec<Uuid>) {
        let stop = self.lock().refresh.batch.clone().unwrap_or_default();
        let mut rate_limited = false;
        'all: for id in ids {
            if stop.is_cancelled() {
                break;
            }
            let Ok(account) = self.find(id) else {
                let mut g = self.lock();
                g.refresh.skipped += 1;
                g.refresh.processed += 1;
                continue;
            };
            let token = stop.child_token();
            {
                let mut g = self.lock();
                g.refresh.current_token = Some(token.clone());
                g.refresh.current = Some(id);
                g.refresh.phase = "Checking session".into();
            }
            self.notify();
            let timer = token.clone();
            let timeout = tokio::spawn(async move {
                tokio::time::sleep(Duration::from_secs(REFRESH_TIMEOUT_SECS)).await;
                timer.cancel();
            });
            let outcome = self.refresh_one(&account, &token).await;
            timeout.abort();
            match outcome {
                Outcome::Healthy => self.lock().refresh.healthy += 1,
                Outcome::Refreshed => self.lock().refresh.refreshed += 1,
                Outcome::Skipped => self.lock().refresh.skipped += 1,
                Outcome::SkippedNoLogin => {
                    self.lock().refresh.skipped += 1;
                    self.log(&format!("Skipped session refresh for @{}: no unambiguous saved login. Choose Refresh sign-in to select or add one.", account.username), "warning");
                }
                Outcome::TimedOut => {
                    self.lock().refresh.skipped += 1;
                    self.log(&format!("Skipped session refresh for @{}; it was skipped or reached the five-minute time limit.", account.username), "warning");
                }
                Outcome::Stopped => {
                    self.lock().refresh.skipped += 1;
                    self.lock().refresh.processed += 1;
                    break 'all;
                }
                Outcome::RateLimited => {
                    {
                        let mut g = self.lock();
                        g.refresh.failed += 1;
                        g.refresh.processed += 1;
                    }
                    rate_limited = true;
                    self.log("Session refresh stopped because Roblox is rate limiting requests. Try again later.", "warning");
                    break 'all;
                }
                Outcome::Failed => {
                    self.lock().refresh.failed += 1;
                    self.log(&format!("Could not refresh @{}. Its saved details were kept; check the session or saved login and retry.", account.username), "warning");
                }
            }
            {
                let mut g = self.lock();
                g.refresh.processed += 1;
                g.refresh.current_token = None;
            }
            self.notify();
        }
        let summary = {
            let mut g = self.lock();
            let r = &mut g.refresh;
            r.current = None;
            r.current_token = None;
            r.running = false;
            r.phase = if stop.is_cancelled() {
                "Stopped".into()
            } else if rate_limited {
                "Rate limited — try again later".into()
            } else {
                "Finished".into()
            };
            format!(
                "Session refresh {}: {} refreshed, {} valid, {} skipped, {} failed.",
                r.phase.to_lowercase(),
                r.refreshed,
                r.healthy,
                r.skipped,
                r.failed
            )
        };
        self.info(&summary);
    }

    async fn refresh_one(
        self: &Arc<Self>,
        account: &crate::models::Account,
        token: &CancellationToken,
    ) -> Outcome {
        let mut expired = account.rt.status == "Needs login";
        if !expired {
            let identity = tokio::select! { r = self.api.identify(&account.security_token) => r, _ = token.cancelled() => return self.cancelled(token) };
            let current = self.find(account.id);
            if current.is_ok_and(|a| a.security_token != account.security_token) {
                return Outcome::Healthy;
            }
            match identity {
                Ok(i) => expired = i.user_id != account.user_id,
                Err(e) if e.requires_login() => expired = true,
                Err(e) if e.rate_limited() => return Outcome::RateLimited,
                Err(_) => return Outcome::Failed,
            }
        }
        if token.is_cancelled() {
            return self.cancelled(token);
        }
        if !expired {
            self.update_account(account.id, |a| {
                if a.rt.status == "Unchecked" {
                    a.rt.status = "Offline".into();
                    a.rt.last_error.clear();
                }
            });
            return Outcome::Healthy;
        }
        self.update_account(account.id, |a| {
            a.rt.status = "Needs login".into();
            a.rt.last_error = "Session expired. Sign in again to refresh this account.".into();
        });
        let Some(login) = self.lock().creds.for_account(account) else {
            return Outcome::SkippedNoLogin;
        };
        self.lock().refresh.phase = "Waiting for sign-in".into();
        self.notify();
        let (tx, mut rx) = oneshot::channel();
        if self
            .proxy
            .send_event(UserEvent::QueuedSignIn {
                account: account.id,
                login: login.id,
                done: tx,
                cancel: token.clone(),
            })
            .is_err()
        {
            return Outcome::Failed;
        }
        let saved = tokio::select! {
            result = &mut rx => result.unwrap_or(false),
            _ = token.cancelled() => { let _ = rx.await; return self.cancelled(token); }
        };
        if saved {
            Outcome::Refreshed
        } else if token.is_cancelled() {
            self.cancelled(token)
        } else {
            Outcome::Skipped
        }
    }

    fn cancelled(&self, token: &CancellationToken) -> Outcome {
        let batch_stopped = self
            .lock()
            .refresh
            .batch
            .as_ref()
            .is_some_and(|b| b.is_cancelled());
        let _ = token;
        if batch_stopped {
            Outcome::Stopped
        } else {
            Outcome::TimedOut
        }
    }
}

enum Outcome {
    Healthy,
    Refreshed,
    Skipped,
    SkippedNoLogin,
    TimedOut,
    Stopped,
    RateLimited,
    Failed,
}
