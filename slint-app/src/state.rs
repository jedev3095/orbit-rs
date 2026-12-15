// somebody has been feeding the pigeons again
use crate::bridge::Client;
use serde_json::{Value, json};
use std::collections::{BTreeSet, HashMap};
use zeroize::Zeroize;

#[derive(Clone)]
pub struct Field {
    pub label: String,
    pub value: String,
    pub secret: bool,
    pub multiline: bool,
    pub toggle: bool,
}
impl Field {
    pub fn text(label: &str, value: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            value: value.into(),
            secret: false,
            multiline: false,
            toggle: false,
        }
    }
    pub fn password(label: &str) -> Self {
        let mut field = Self::text(label, "");
        field.secret = true;
        field
    }
    pub fn long(label: &str, value: impl Into<String>) -> Self {
        let mut field = Self::text(label, value);
        field.multiline = true;
        field
    }
    pub fn flag(label: &str, value: bool) -> Self {
        let mut field = Self::text(label, value.to_string());
        field.toggle = true;
        field
    }
}
impl Drop for Field {
    fn drop(&mut self) {
        if self.secret {
            self.value.zeroize();
        }
    }
}

#[derive(Clone)]
pub enum FormKind {
    Menu,
    AddCookie,
    Import,
    Export,
    Backup,
    Edit { account: Value },
    Groups,
    RenameGroup(String),
    DeleteGroup(String),
    MoveGroup,
    Remove(Vec<String>),
    AddGame,
    RemoveGame(i64),
    RotateToken,
    Tool { account: String, tool: String },
    Result,
}
pub struct Form {
    pub generation: u64,
    pub kind: FormKind,
    pub title: String,
    pub intro: String,
    pub fields: Vec<Field>,
    pub actions: Vec<(String, String)>,
    pub submit: String,
    pub result: String,
}
pub struct Pending {
    pub action: String,
    pub payload: Value,
    pub form: Option<u64>,
    pub search_generation: u64,
    pub context: u64,
    pub settings_revision: u64,
    pub view: i32,
}
pub struct State {
    pub snapshot: Value,
    pub selected: BTreeSet<String>,
    pub query: String,
    pub group: String,
    pub sort: i32,
    pub client: Option<Client>,
    pub serial: u64,
    pub pending: HashMap<String, Pending>,
    pub form: Option<Form>,
    pub form_serial: u64,
    pub feedback: String,
    pub error: bool,
    pub settings_dirty: bool,
    pub settings_revision: u64,
    pub launch_initialised: bool,
    pub search_games: Vec<Value>,
    pub showing_search: bool,
    pub places_query: String,
    pub places_cursor: String,
    pub places_session: String,
    pub search_generation: u64,
    pub places_message: String,
    pub auxiliary_verified: bool,
}
impl Default for State {
    fn default() -> Self {
        Self {
            snapshot: json!({"accounts":[],"games":[],"groups":[],"settings":{},"activity":[]}),
            selected: BTreeSet::new(),
            query: String::new(),
            group: String::new(),
            sort: 0,
            client: None,
            serial: 0,
            pending: HashMap::new(),
            form: None,
            form_serial: 0,
            feedback: "Opening local vault".into(),
            error: false,
            settings_dirty: false,
            settings_revision: 0,
            launch_initialised: false,
            search_games: vec![],
            showing_search: false,
            places_query: String::new(),
            places_cursor: String::new(),
            places_session: String::new(),
            search_generation: 0,
            places_message: String::new(),
            auxiliary_verified: false,
        }
    }
}
impl State {
    pub fn accounts(&self) -> &[Value] {
        self.snapshot["accounts"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    pub fn games(&self) -> &[Value] {
        self.snapshot["games"]
            .as_array()
            .map(Vec::as_slice)
            .unwrap_or(&[])
    }
    pub fn groups(&self) -> Vec<String> {
        let mut names: BTreeSet<String> = self.snapshot["groups"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_string)
            .collect();
        names.extend(
            self.accounts()
                .iter()
                .filter_map(|a| a["group"].as_str())
                .filter(|s| !s.is_empty())
                .map(str::to_string),
        );
        names.into_iter().collect()
    }
    pub fn name(&self, a: &Value) -> String {
        if self.snapshot["settings"]["hideUsernames"]
            .as_bool()
            .unwrap_or(false)
        {
            let id = a["userId"].as_i64().unwrap_or(0).to_string();
            format!("Account {}", &id[id.len().saturating_sub(4)..])
        } else {
            ["alias", "displayName", "username"]
                .iter()
                .filter_map(|key| a[*key].as_str())
                .find(|s| !s.is_empty())
                .unwrap_or("Account")
                .into()
        }
    }
    pub fn visible(&self) -> Vec<&Value> {
        let query = self.query.to_lowercase();
        let mut rows: Vec<_> = self
            .accounts()
            .iter()
            .filter(|a| {
                let group = a["group"].as_str().unwrap_or("");
                (self.group.is_empty()
                    || if self.group == "@none" {
                        group.is_empty()
                    } else {
                        group == self.group
                    })
                    && ["username", "displayName", "alias", "group"]
                        .iter()
                        .any(|key| {
                            a[*key]
                                .as_str()
                                .unwrap_or("")
                                .to_lowercase()
                                .contains(&query)
                        })
            })
            .collect();
        rows.sort_by(|a, b| match self.sort {
            1 => b["lastUse"]
                .as_str()
                .unwrap_or("")
                .cmp(a["lastUse"].as_str().unwrap_or("")),
            2 => b["robux"].as_i64().cmp(&a["robux"].as_i64()),
            _ => self
                .name(a)
                .to_lowercase()
                .cmp(&self.name(b).to_lowercase())
                .then(text(a, "id").cmp(text(b, "id"))),
        });
        rows
    }
    pub fn accept_snapshot(&mut self, value: Value) {
        self.snapshot = value;
        let ids: BTreeSet<_> = self
            .accounts()
            .iter()
            .filter_map(|a| a["id"].as_str())
            .map(str::to_string)
            .collect();
        self.selected.retain(|id| ids.contains(id));
        if !self.group.is_empty() && self.group != "@none" && !self.groups().contains(&self.group) {
            self.group.clear();
        }
    }
    pub fn single(&self) -> Result<String, String> {
        if self.selected.len() == 1 {
            Ok(self.selected.iter().next().unwrap().clone())
        } else {
            Err("Select one account first.".into())
        }
    }
    pub fn selected_payload(&self) -> Value {
        json!({"ids":self.selected.iter().collect::<Vec<_>>()})
    }
    pub fn account(&self, id: &str) -> Result<Value, String> {
        self.accounts()
            .iter()
            .find(|a| text(a, "id") == id)
            .cloned()
            .ok_or("Account no longer exists.".into())
    }
    pub fn form_values(&self) -> Vec<String> {
        self.form
            .as_ref()
            .map(|f| f.fields.iter().map(|v| v.value.clone()).collect())
            .unwrap_or_default()
    }
    pub fn report(&mut self, text: impl Into<String>, error: bool) {
        self.feedback = text.into();
        self.error = error;
    }
}
pub fn text<'a>(value: &'a Value, key: &str) -> &'a str {
    value[key].as_str().unwrap_or("")
}
pub fn number(value: &Value, key: &str) -> i64 {
    value[key].as_i64().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn state() -> State {
        let mut s = State::default();
        s.accept_snapshot(json!({"accounts":[{"id":"a","userId":12345,"username":"sample_a","displayName":"First","group":"","robux":null},{"id":"b","userId":67890,"username":"sample_b","displayName":"Second","group":"Building","robux":0}],"settings":{}}));
        s
    }
    #[test]
    fn snapshots_preserve_valid_selection_and_query() {
        let mut s = state();
        s.selected.insert("a".into());
        s.query = "First".into();
        s.accept_snapshot(s.snapshot.clone());
        assert!(s.selected.contains("a"));
        assert_eq!(s.visible().len(), 1);
    }
    #[test]
    fn deleted_accounts_are_unselected() {
        let mut s = state();
        s.selected.insert("missing".into());
        s.accept_snapshot(s.snapshot.clone());
        assert!(s.selected.is_empty());
    }
    #[test]
    fn no_implicit_default_group() {
        let s = state();
        assert_eq!(s.groups(), vec!["Building"]);
    }
    #[test]
    fn zero_is_not_unknown() {
        let mut s = state();
        s.sort = 2;
        assert_eq!(text(s.visible()[0], "id"), "b");
    }
    #[test]
    fn privacy_applies_to_account_names() {
        let mut s = state();
        s.snapshot["settings"]["hideUsernames"] = json!(true);
        assert_eq!(s.name(&s.accounts()[0]), "Account 2345");
    }
}
