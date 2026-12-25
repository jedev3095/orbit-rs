//! Typed view of the backend's state snapshot, plus the dashboard's own
//! filter and selection. Accounts are always addressed by ID.
use chrono::{DateTime, Utc};
use serde::Deserialize;
use std::collections::{HashMap, HashSet};
use uuid::Uuid;

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Account {
    pub id: Uuid,
    pub user_id: i64,
    pub username: String,
    pub display_name: String,
    pub alias: String,
    pub description: String,
    pub group: String,
    pub fields: HashMap<String, String>,
    pub last_use: Option<DateTime<Utc>>,
    pub status: String,
    pub last_error: String,
    pub robux: Option<i64>,
    pub place_id: i64,
    pub job_id: String,
    pub launch_mode: String,
    pub follow_user_id: i64,
    pub auto_relaunch: bool,
    pub relaunch_seconds: i64,
    pub running: bool,
    pub connected: bool,
}

impl Account {
    pub fn online(&self) -> bool {
        matches!(
            self.status.as_str(),
            "Online" | "In game" | "In Studio" | "Running" | "Launching"
        )
    }
}

#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Game {
    pub place_id: i64,
    pub name: String,
    pub creator: String,
    pub favorite: bool,
    pub players: i64,
}

#[derive(Deserialize, Clone, Default, PartialEq)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    pub multi_instance: bool,
    pub launch_delay: i64,
    pub hide_usernames: bool,
    pub remember_windows: bool,
    pub close_previous: bool,
    pub api_enabled: bool,
    pub api_port: i64,
    pub accent: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Activity {
    pub time: DateTime<Utc>,
    pub kind: String,
    pub message: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Backups {
    pub enabled: bool,
    pub last_success: Option<DateTime<Utc>>,
    pub busy: bool,
    pub error: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct SessionRefresh {
    pub running: bool,
    pub current_account_id: Option<Uuid>,
    pub total: i64,
    pub processed: i64,
    pub healthy: i64,
    pub refreshed: i64,
    pub skipped: i64,
    pub failed: i64,
    pub phase: String,
}

#[derive(Deserialize, Clone, Default)]
#[serde(default)]
pub struct Passwords {
    pub count: i64,
    pub available: bool,
}

#[derive(Deserialize, Clone, Default)]
#[serde(rename_all = "camelCase", default)]
pub struct Snapshot {
    pub accounts: Vec<Account>,
    pub games: Vec<Game>,
    pub groups: Vec<String>,
    pub settings: Settings,
    pub activity: Vec<Activity>,
    pub version: String,
    pub api_running: bool,
    pub launching: bool,
    pub multi_instance_ready: bool,
    pub multi_instance_error: String,
    pub backups: Backups,
    pub session_refresh: SessionRefresh,
    pub passwords: Passwords,
}

impl Snapshot {
    pub fn account(&self, id: Uuid) -> Option<&Account> {
        self.accounts.iter().find(|a| a.id == id)
    }

    pub fn group_names(&self) -> Vec<String> {
        let mut names = self.groups.clone();
        names.extend(self.accounts.iter().map(|a| a.group.clone()));
        names.retain(|name| !name.is_empty());
        names.sort();
        names.dedup();
        names
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Default)]
pub enum Sort {
    #[default]
    Name,
    Recent,
    Robux,
}

impl Sort {
    pub const ALL: [Self; 3] = [Self::Name, Self::Recent, Self::Robux];

    pub const fn label(self) -> &'static str {
        match self {
            Self::Name => "Name ↑",
            Self::Recent => "Recently used",
            Self::Robux => "Robux ↓",
        }
    }
}

#[derive(Default)]
pub struct View {
    pub selected: HashSet<Uuid>,
    pub group: String,
    pub sort: Sort,
}

impl View {
    pub fn visible(&self, data: &Snapshot, query: &str) -> Vec<Uuid> {
        let query = query.trim().to_lowercase();
        let mut rows: Vec<&Account> = data
            .accounts
            .iter()
            .filter(|a| self.group.is_empty() || a.group == self.group)
            .filter(|a| matches(a, &query))
            .collect();
        self.order(&mut rows);
        rows.into_iter().map(|a| a.id).collect()
    }

    fn order(&self, rows: &mut [&Account]) {
        match self.sort {
            Sort::Name => rows.sort_by_key(|a| a.username.to_lowercase()),
            Sort::Recent => rows.sort_by_key(|a| std::cmp::Reverse(a.last_use)),
            Sort::Robux => rows.sort_by_key(|a| std::cmp::Reverse(a.robux.unwrap_or(0))),
        }
    }

    /// Every selected account, shown or not, in the table's sort order.
    pub fn selected_in_order(&self, data: &Snapshot) -> Vec<Uuid> {
        let mut rows: Vec<&Account> = data
            .accounts
            .iter()
            .filter(|a| self.selected.contains(&a.id))
            .collect();
        self.order(&mut rows);
        rows.into_iter().map(|a| a.id).collect()
    }

    pub fn toggle(&mut self, id: Uuid) {
        if !self.selected.remove(&id) {
            self.selected.insert(id);
        }
    }

    pub fn toggle_all(&mut self, ids: &[Uuid]) {
        if !ids.is_empty() && ids.iter().all(|id| self.selected.contains(id)) {
            self.selected.retain(|id| !ids.contains(id));
        } else {
            self.selected.extend(ids.iter().copied());
        }
    }

    /// Drops selections and filters that no longer exist in a new snapshot.
    pub fn reconcile(&mut self, data: &Snapshot) {
        self.selected.retain(|id| data.account(*id).is_some());
        if !self.group.is_empty() && !data.group_names().contains(&self.group) {
            self.group.clear();
        }
    }
}

fn matches(a: &Account, query: &str) -> bool {
    [&a.username, &a.display_name, &a.alias, &a.group]
        .iter()
        .any(|value| value.to_lowercase().contains(query))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data() -> Snapshot {
        let account = |name: &str, group: &str| Account {
            id: Uuid::new_v4(),
            username: name.into(),
            group: group.into(),
            ..Default::default()
        };
        Snapshot {
            accounts: vec![account("nova", "Main"), account("atlas", "Trading")],
            ..Default::default()
        }
    }

    #[test]
    fn filtering_and_sorting_leave_selection_alone() {
        let data = data();
        let mut view = View::default();
        view.toggle(data.accounts[0].id);
        assert!(view.visible(&data, "nothing matches").is_empty());
        view.sort = Sort::Recent;
        assert_eq!(view.visible(&data, "atlas"), [data.accounts[1].id]);
        assert_eq!(view.selected, HashSet::from([data.accounts[0].id]));
    }

    #[test]
    fn a_removed_account_cannot_stay_selected() {
        let mut data = data();
        let mut view = View::default();
        let ids = view.visible(&data, "");
        view.toggle_all(&ids);
        let removed = data.accounts.remove(0).id;
        view.reconcile(&data);
        assert!(!view.selected.contains(&removed));
        assert_eq!(view.selected.len(), 1);
    }

    #[test]
    fn a_deleted_group_stops_filtering() {
        let mut data = data();
        let mut view = View {
            group: "Main".into(),
            ..Default::default()
        };
        data.accounts.retain(|a| a.group != "Main");
        view.reconcile(&data);
        assert!(view.group.is_empty());
    }
}
