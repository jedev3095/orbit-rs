use crate::{app::Res, models::Database};
use uuid::Uuid;

pub fn names(data: &Database) -> Vec<String> {
    let mut names = data.groups.clone();
    names.extend(data.accounts.iter().map(|a| a.group.clone()));
    names.retain(|name| !name.is_empty());
    names.sort();
    names.dedup();
    names
}

fn valid_name(name: &str) -> Res<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 80 || name.chars().any(char::is_control) {
        return Err(
            "Use a group name between 1 and 80 characters, without control characters.".into(),
        );
    }
    Ok(name.to_owned())
}

pub fn create(data: &mut Database, name: &str) -> Res<()> {
    let name = valid_name(name)?;
    if names(data).contains(&name) {
        return Err("A group with that name already exists.".into());
    }
    data.groups.push(name);
    Ok(())
}

pub fn rename(data: &mut Database, old: &str, name: &str) -> Res<()> {
    let name = valid_name(name)?;
    let existing = names(data);
    if !existing.iter().any(|value| value == old) {
        return Err("Group not found.".into());
    }
    if old != name && existing.contains(&name) {
        return Err("A group with that name already exists.".into());
    }
    data.groups.retain(|value| value != old);
    data.groups.push(name.clone());
    for account in &mut data.accounts {
        if account.group == old {
            account.group = name.clone();
        }
    }
    Ok(())
}

pub fn remove(data: &mut Database, name: &str) -> Res<()> {
    if !names(data).iter().any(|value| value == name) {
        return Err("Group not found.".into());
    }
    data.groups.retain(|value| value != name);
    for account in &mut data.accounts {
        if account.group == name {
            account.group.clear();
        }
    }
    Ok(())
}

pub fn assign(data: &mut Database, ids: &[Uuid], name: &str) -> Res<()> {
    if !name.is_empty() && !names(data).iter().any(|value| value == name) {
        return Err("Group not found.".into());
    }
    if ids.is_empty()
        || ids
            .iter()
            .any(|id| !data.accounts.iter().any(|a| a.id == *id))
    {
        return Err("Select existing accounts to move.".into());
    }
    for account in &mut data.accounts {
        if ids.contains(&account.id) {
            account.group = name.into();
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::Account;

    #[test]
    fn groups_persist_even_without_accounts_and_old_vaults_still_load() {
        let mut data: Database = serde_json::from_str("{}").unwrap();
        create(&mut data, " Trading ").unwrap();
        let copy: Database = serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        assert_eq!(names(&copy), ["Trading"]);
        assert!(create(&mut data, "Trading").is_err());
        assert!(create(&mut data, " \n ").is_err());
    }

    #[test]
    fn rename_and_delete_keep_accounts_and_other_fields() {
        let account = Account {
            group: "Old".into(),
            alias: "Keep me".into(),
            ..Default::default()
        };
        let mut data = Database::default();
        data.accounts.push(account);
        rename(&mut data, "Old", "New").unwrap();
        assert_eq!(data.accounts[0].group, "New");
        remove(&mut data, "New").unwrap();
        assert_eq!(data.accounts.len(), 1);
        assert!(data.accounts[0].group.is_empty());
        assert_eq!(data.accounts[0].alias, "Keep me");
    }

    #[test]
    fn deleting_default_does_not_recreate_a_group_after_reload() {
        let mut data = Database::default();
        data.groups.push("Default".into());
        data.accounts.push(Account {
            group: "Default".into(),
            ..Default::default()
        });
        remove(&mut data, "Default").unwrap();
        let mut reloaded: Database =
            serde_json::from_slice(&serde_json::to_vec(&data).unwrap()).unwrap();
        reloaded.accounts.push(Account::default());
        assert!(names(&reloaded).is_empty());
        assert_eq!(reloaded.accounts.len(), 2);
        assert!(reloaded.accounts.iter().all(|a| a.group.is_empty()));
        create(&mut reloaded, "Trading").unwrap();
        let id = reloaded.accounts[0].id;
        assign(&mut reloaded, &[id], "Trading").unwrap();
        assign(&mut reloaded, &[id], "").unwrap();
        assert!(reloaded.accounts[0].group.is_empty());
    }

    #[test]
    fn bulk_move_validates_before_changing_any_account() {
        let mut data = Database::default();
        data.accounts = vec![Account::default(), Account::default()];
        create(&mut data, "Trading").unwrap();
        let first = data.accounts[0].id;
        assert!(assign(&mut data, &[first, Uuid::new_v4()], "Trading").is_err());
        assert!(data.accounts[0].group.is_empty());
        let ids: Vec<_> = data.accounts.iter().map(|a| a.id).collect();
        assign(&mut data, &ids, "Trading").unwrap();
        assert!(data.accounts.iter().all(|a| a.group == "Trading"));
        assert!(rename(&mut data, "Trading", "Default").is_ok());
    }
}
