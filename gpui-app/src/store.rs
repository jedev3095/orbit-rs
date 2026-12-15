//! Account list state. Everything is addressed by account ID, never by row
//! or vector position, so filtering, sorting and removal can't retarget an edit.
use crate::{app::Res, groups, limits, models::*, vault::Vault};
use std::{collections::HashSet, path::Path};
use uuid::Uuid;

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Sort {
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

pub struct AccountEdit {
    pub alias: String,
    pub group: String,
    pub description: String,
}

pub struct Store {
    vault: Vault,
    pub selected: HashSet<Uuid>,
    pub group: String,
    pub sort: Sort,
}

impl Store {
    pub fn open(dir: &Path) -> Res<Self> {
        let mut vault = Vault::new(dir);
        let fresh = !vault.file().exists();
        vault.load()?;
        if fresh {
            vault.change(seed)?;
        }
        Ok(Self {
            vault,
            selected: HashSet::new(),
            group: String::new(),
            sort: Sort::Name,
        })
    }

    pub fn data(&self) -> &Database {
        &self.vault.data
    }

    pub fn account(&self, id: Uuid) -> Option<&Account> {
        self.data().accounts.iter().find(|a| a.id == id)
    }

    pub fn visible(&self, query: &str) -> Vec<Uuid> {
        let query = query.trim().to_lowercase();
        let mut rows: Vec<&Account> = self
            .data()
            .accounts
            .iter()
            .filter(|a| self.group.is_empty() || a.group == self.group)
            .filter(|a| matches(a, &query))
            .collect();
        match self.sort {
            Sort::Name => rows.sort_by_key(|a| a.username.to_lowercase()),
            Sort::Recent => rows.sort_by_key(|a| std::cmp::Reverse(a.last_use)),
            Sort::Robux => rows.sort_by_key(|a| std::cmp::Reverse(a.rt.robux.unwrap_or(0))),
        }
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

    pub fn save_account(&mut self, id: Uuid, edit: AccountEdit) -> Res<()> {
        let alias = edit.alias.trim().to_owned();
        let group = edit.group.trim().to_owned();
        if alias.chars().count() > limits::MAX_ALIAS_LEN {
            return Err("Alias is too long.".into());
        }
        if edit.description.chars().count() > limits::MAX_NOTES_LEN {
            return Err("Notes are too long.".into());
        }
        self.vault.change(|data| {
            if !group.is_empty() && !groups::names(data).contains(&group) {
                groups::create(data, &group)?;
            }
            let account = data.accounts.iter_mut().find(|a| a.id == id);
            let account = account.ok_or("This account no longer exists.")?;
            account.alias = alias;
            account.group = group;
            account.description = edit.description;
            Ok(())
        })
    }

    pub fn remove_selected(&mut self) -> Res<usize> {
        let ids = &self.selected;
        let removed = self.vault.change(|data| {
            let before = data.accounts.len();
            data.accounts.retain(|a| !ids.contains(&a.id));
            Ok(before - data.accounts.len())
        })?;
        self.selected.clear();
        Ok(removed)
    }

    pub fn create_group(&mut self, name: &str) -> Res<()> {
        self.vault.change(|data| groups::create(data, name))
    }

    pub fn rename_group(&mut self, old: &str, name: &str) -> Res<()> {
        self.vault.change(|data| groups::rename(data, old, name))?;
        if self.group == old {
            self.group = name.trim().to_owned();
        }
        Ok(())
    }

    pub fn remove_group(&mut self, name: &str) -> Res<()> {
        self.vault.change(|data| groups::remove(data, name))?;
        if self.group == name {
            self.group.clear();
        }
        Ok(())
    }

    pub fn save_settings(&mut self, settings: Settings) -> Res<()> {
        self.vault.change(|data| {
            data.settings = settings;
            Ok(())
        })
    }
}

fn matches(a: &Account, query: &str) -> bool {
    [&a.username, &a.display_name, &a.alias, &a.group]
        .iter()
        .any(|value| value.to_lowercase().contains(query))
}

fn seed(data: &mut Database) -> Res<()> {
    const GROUPS: [&str; 3] = ["Main", "Trading", "Testing"];
    const NAMES: [&str; 12] = [
        "Atlas", "Nova", "Cedar", "Juno", "Reef", "Comet", "Sora", "Echo", "Orion", "Flint",
        "Aspen", "Lyra",
    ];
    data.groups = GROUPS.map(str::to_owned).to_vec();
    for i in 0..120 {
        let name = NAMES[i % NAMES.len()];
        data.accounts.push(Account {
            user_id: 10001 + i as i64,
            username: format!("{}_{:03}", name.to_lowercase(), i + 1),
            display_name: format!("{} {:02}", name, i / NAMES.len() + 1),
            group: GROUPS[(i + i / 12) % 3].into(),
            ..Default::default()
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Scratch(std::path::PathBuf);

    impl Scratch {
        fn new() -> Self {
            Self(std::env::temp_dir().join(format!("orbit-gpui-test-{}", Uuid::new_v4())))
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    fn edit(alias: &str, group: &str) -> AccountEdit {
        AccountEdit {
            alias: alias.into(),
            group: group.into(),
            description: String::new(),
        }
    }

    #[test]
    fn edits_persist_after_restart() {
        let dir = Scratch::new();
        let mut store = Store::open(&dir.0).unwrap();
        let id = store.visible("")[0];
        store.save_account(id, edit("Selected", "Trading")).unwrap();
        let loaded = Store::open(&dir.0).unwrap();
        let account = loaded.account(id).unwrap();
        assert_eq!(account.alias, "Selected");
        assert_eq!(account.group, "Trading");
        assert!(account.security_token.is_empty());
    }

    #[test]
    fn filtering_and_sorting_leave_selection_alone() {
        let dir = Scratch::new();
        let mut store = Store::open(&dir.0).unwrap();
        let id = store.visible("")[5];
        store.toggle(id);
        store.visible("nothing matches this");
        store.sort = Sort::Recent;
        store.group = "Testing".into();
        store.visible("atlas");
        assert_eq!(store.selected, HashSet::from([id]));
    }

    #[test]
    fn save_targets_the_same_account_after_earlier_rows_are_removed() {
        let dir = Scratch::new();
        let mut store = Store::open(&dir.0).unwrap();
        let ids = store.visible("");
        store.toggle(ids[0]);
        assert_eq!(store.remove_selected().unwrap(), 1);
        store
            .save_account(ids[5], edit("Right one", "Main"))
            .unwrap();
        let renamed: Vec<_> = store
            .data()
            .accounts
            .iter()
            .filter(|a| !a.alias.is_empty())
            .collect();
        assert_eq!(renamed.len(), 1);
        assert_eq!(renamed[0].id, ids[5]);
    }

    #[test]
    fn saving_a_removed_account_fails_without_touching_another() {
        let dir = Scratch::new();
        let mut store = Store::open(&dir.0).unwrap();
        let id = store.visible("")[0];
        store.toggle(id);
        store.remove_selected().unwrap();
        assert!(store.save_account(id, edit("Ghost", "New group")).is_err());
        assert!(store.data().accounts.iter().all(|a| a.alias.is_empty()));
        assert!(!groups::names(store.data()).contains(&"New group".to_owned()));
    }

    #[test]
    fn an_emptied_vault_opens_and_stays_empty() {
        let dir = Scratch::new();
        let mut store = Store::open(&dir.0).unwrap();
        let all = store.visible("");
        store.toggle_all(&all);
        assert_eq!(store.remove_selected().unwrap(), 120);
        assert!(Store::open(&dir.0).unwrap().visible("").is_empty());
    }
}
