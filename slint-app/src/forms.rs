// the last biscuit was a sacrifice
use crate::{
    FormAction, FormField, NativeWindow, frontend,
    state::{Field, Form, FormKind, State, number, text},
};
use serde_json::{Value, json};
use slint::{ModelRc, VecModel};

pub fn show(
    ui: &NativeWindow,
    s: &mut State,
    kind: FormKind,
    title: &str,
    intro: impl Into<String>,
    fields: Vec<Field>,
    actions: Vec<(String, String)>,
    submit: &str,
    result: String,
) {
    s.form_serial += 1;
    let form = Form {
        generation: s.form_serial,
        kind,
        title: title.into(),
        intro: intro.into(),
        fields,
        actions,
        submit: submit.into(),
        result,
    };
    ui.set_form_title(form.title.clone().into());
    ui.set_form_intro(form.intro.clone().into());
    let fields: Vec<_> = form
        .fields
        .iter()
        .map(|f| FormField {
            label: f.label.clone().into(),
            value: f.value.clone().into(),
            secret: f.secret,
            multiline: f.multiline,
            toggle: f.toggle,
        })
        .collect();
    let actions: Vec<_> = form
        .actions
        .iter()
        .map(|(label, action)| FormAction {
            label: label.clone().into(),
            action: action.clone().into(),
        })
        .collect();
    ui.set_form_fields(ModelRc::new(VecModel::from(fields)));
    ui.set_form_actions(ModelRc::new(VecModel::from(actions)));
    ui.set_form_submit(form.submit.clone().into());
    ui.set_form_result(form.result.clone().into());
    ui.set_form_error("".into());
    ui.set_form_busy(false);
    s.form = Some(form);
    ui.invoke_open_form();
}
pub fn close(ui: &NativeWindow, s: &mut State) {
    s.form_serial += 1;
    s.form = None;
    ui.invoke_close_form();
    ui.set_form_fields(ModelRc::default());
    ui.set_form_actions(ModelRc::default());
    ui.set_form_result("".into());
    ui.set_form_error("".into());
    ui.set_form_busy(false);
}
fn menu(
    ui: &NativeWindow,
    s: &mut State,
    title: &str,
    intro: &str,
    actions: Vec<(String, String)>,
) {
    show(
        ui,
        s,
        FormKind::Menu,
        title,
        intro,
        vec![],
        actions,
        "",
        String::new(),
    );
}
pub fn result(ui: &NativeWindow, s: &mut State, title: &str, value: &Value) {
    show(
        ui,
        s,
        FormKind::Result,
        title,
        "",
        vec![],
        vec![],
        "",
        serde_json::to_string_pretty(value).unwrap_or_default(),
    );
}

pub fn open(ui: &NativeWindow, s: &mut State, action: &str, param: &str) -> Result<bool, String> {
    match action {
        "add" => menu(
            ui,
            s,
            "Add an account",
            "Choose where to sign in. Passwords are never entered into this dashboard.",
            vec![
                (
                    "Default browser / Quick Login".into(),
                    "send:loginExternal".into(),
                ),
                ("Account browser window".into(), "send:login".into()),
                ("Use a saved local login".into(), "send:savedLogin".into()),
                ("Add a session cookie".into(), "cookieForm".into()),
            ],
        ),
        "cookieForm" => show(
            ui,
            s,
            FormKind::AddCookie,
            "Add a session cookie",
            "Paste a session cookie for an account you own. It will be validated with Roblox and saved in the encrypted vault.",
            vec![Field::password("Roblox session cookie")],
            vec![],
            "Validate and add",
            String::new(),
        ),
        "accountMenu" => {
            let mut actions = vec![
                ("Refresh account sessions".into(), "refreshSelected".into()),
                (
                    "Refresh expired accounts".into(),
                    "send:refreshExpired".into(),
                ),
                (
                    "Move selected accounts to a group".into(),
                    "moveForm".into(),
                ),
                (
                    "Export encrypted account backup".into(),
                    "exportForm".into(),
                ),
                (
                    "Manage saved logins / CSV import".into(),
                    "send:manageLogins".into(),
                ),
            ];
            if let Ok(id) = s.single() {
                actions.extend([
                    ("Edit selected account".into(), "editSelected".into()),
                    ("Open account browser".into(), format!("browser:{id}")),
                    ("Stop selected account".into(), "stop".into()),
                    ("Remove selected account".into(), "removeForm".into()),
                    (
                        "Refresh selected account sign-in".into(),
                        format!("refreshLogin:{id}"),
                    ),
                    (
                        "Open selected account profile".into(),
                        format!("profile:{id}"),
                    ),
                    ("Selected account tools".into(), format!("tools:{id}")),
                ]);
            }
            menu(
                ui,
                s,
                "Account tools",
                "Select accounts in the table to choose which accounts an action applies to.",
                actions,
            );
        }
        "importForm" => show(
            ui,
            s,
            FormKind::Import,
            "Import accounts",
            "Choose an account file after continuing. Leave the password empty for unencrypted files. Saved-login CSV import is available in Saved logins.",
            vec![Field::password("File password (if encrypted)")],
            vec![],
            "Choose account file",
            String::new(),
        ),
        "exportForm" => show(
            ui,
            s,
            FormKind::Export,
            "Export encrypted backup",
            "This exports the account vault. Saved passwords have their own encrypted export in Saved logins.",
            vec![
                Field::password("Backup password (12 characters minimum)"),
                Field::password("Confirm password"),
            ],
            vec![],
            "Choose backup file",
            String::new(),
        ),
        "backupForm" => show(
            ui,
            s,
            FormKind::Backup,
            "Daily encrypted backups",
            "Choose a folder after continuing. Scheduled backups are opt-in and use a password protected export.",
            vec![
                Field::password("Backup password (12 characters minimum)"),
                Field::password("Confirm password"),
            ],
            vec![],
            "Choose backup folder",
            String::new(),
        ),
        "edit" | "editSelected" => {
            let id = if action == "editSelected" {
                s.single()?
            } else {
                param.into()
            };
            let a = s.account(&id)?;
            let intro = if text(&a, "lastError").is_empty() {
                if s.snapshot["settings"]["hideUsernames"] == true {
                    s.name(&a)
                } else {
                    format!("{} / @{}", s.name(&a), text(&a, "username"))
                }
            } else {
                format!("{}\n{}", s.name(&a), text(&a, "lastError"))
            };
            let fields = vec![
                Field::text("Alias", text(&a, "alias")),
                Field::text("Group (blank for No group)", text(&a, "group")),
                Field::long("Notes", text(&a, "description")),
                Field::flag(
                    "Automatically relaunch tracked sessions",
                    a["autoRelaunch"].as_bool().unwrap_or(false),
                ),
                Field::text(
                    "Relaunch place ID (0 to leave unset)",
                    number(&a, "placeId").to_string(),
                ),
                Field::text("Relaunch server / job ID", text(&a, "jobId")),
                Field::text(
                    "Relaunch delay in seconds",
                    number(&a, "relaunchSeconds").max(30).to_string(),
                ),
                Field::long(
                    "Custom fields (JSON object)",
                    serde_json::to_string_pretty(&a["fields"]).unwrap_or("{}".into()),
                ),
            ];
            let choices = vec![
                ("Refresh sign-in".into(), format!("refreshLogin:{id}")),
                ("Open account browser".into(), format!("browser:{id}")),
                ("Open Roblox profile".into(), format!("profile:{id}")),
                ("Account tools".into(), format!("tools:{id}")),
            ];
            show(
                ui,
                s,
                FormKind::Edit { account: a },
                "Account options",
                intro,
                fields,
                choices,
                "Save account",
                String::new(),
            );
        }
        "groups" => {
            let actions = s
                .groups()
                .into_iter()
                .map(|g| (format!("Manage {g}"), format!("manageGroup:{g}")))
                .collect();
            show(
                ui,
                s,
                FormKind::Groups,
                "Groups",
                "Create a group or manage one below. Deleting a group never deletes its accounts.",
                vec![Field::text("New group name", "")],
                actions,
                "Create group",
                String::new(),
            );
        }
        "manageGroup" => show(
            ui,
            s,
            FormKind::RenameGroup(param.into()),
            "Manage group",
            "Renaming updates every account in the group.",
            vec![Field::text("Group name", param)],
            vec![(
                "Delete this group".into(),
                format!("deleteGroupForm:{param}"),
            )],
            "Save name",
            String::new(),
        ),
        "deleteGroupForm" => show(
            ui,
            s,
            FormKind::DeleteGroup(param.into()),
            "Delete group?",
            format!(
                "Delete {param}? Its accounts will have no group. No accounts will be removed."
            ),
            vec![],
            vec![],
            "Delete group",
            String::new(),
        ),
        "moveForm" => {
            if s.selected.is_empty() {
                return Err("Select accounts to move.".into());
            }
            show(
                ui,
                s,
                FormKind::MoveGroup,
                "Move selected accounts",
                format!(
                    "Enter an existing group name, or leave blank for No group. Existing groups: {}.",
                    s.groups().join(", ")
                ),
                vec![Field::text("Group name", "")],
                vec![],
                "Move accounts",
                String::new(),
            );
        }
        "removeForm" => {
            if s.selected.is_empty() {
                return Err("Select accounts to remove.".into());
            }
            let ids = s.selected.iter().cloned().collect();
            show(
                ui,
                s,
                FormKind::Remove(ids),
                "Remove accounts?",
                format!(
                    "Remove {} selected accounts and their browser profiles from this manager? This does not delete the Roblox accounts. Export a backup first if you may need these sessions later.",
                    s.selected.len()
                ),
                vec![],
                vec![],
                "Remove accounts",
                String::new(),
            );
        }
        "addGameForm" => show(
            ui,
            s,
            FormKind::AddGame,
            "Add a place",
            "Enter a Roblox place ID. Orbit will fetch its name and details.",
            vec![Field::text("Place ID", "")],
            vec![],
            "Add place",
            String::new(),
        ),
        "removeGameForm" => show(
            ui,
            s,
            FormKind::RemoveGame(param.parse().map_err(|_| "Place ID is invalid.")?),
            "Remove saved place?",
            "The saved place will leave your library. Your accounts and Roblox game are not removed.",
            vec![],
            vec![],
            "Remove place",
            String::new(),
        ),
        "rotateTokenForm" => show(
            ui,
            s,
            FormKind::RotateToken,
            "Regenerate local API token?",
            "Existing Nexus clients will be disconnected and must use the new token.",
            vec![],
            vec![],
            "Regenerate token",
            String::new(),
        ),
        "tools" => {
            let id = if param.is_empty() {
                s.single()?
            } else {
                param.into()
            };
            s.account(&id)?;
            menu(
                ui,
                s,
                "Selected account tools",
                "These operations contact Roblox for the selected account.",
                [
                    ("Check balance", "balance"),
                    ("Read profile", "profile"),
                    ("Read blocked users", "blocked"),
                    ("Change display name", "displayName"),
                    ("Block user ID", "block"),
                    ("Unblock user ID", "unblock"),
                    ("Send friend request to user ID", "friend"),
                    ("Approve Quick Login code", "quickLogin"),
                ]
                .iter()
                .map(|(label, key)| (label.to_string(), format!("tool:{id}:{key}")))
                .collect(),
            );
        }
        _ => return Ok(false),
    }
    Ok(true)
}

pub fn tool(ui: &NativeWindow, s: &mut State, id: &str, key: &str) -> Result<(), String> {
    s.account(id)?;
    let label = match key {
        "displayName" => "New display name",
        "block" | "unblock" | "friend" => "Roblox user ID",
        "quickLogin" => "Quick Login code",
        _ => "",
    };
    let fields = if label.is_empty() {
        vec![]
    } else {
        vec![Field::text(label, "")]
    };
    show(
        ui,
        s,
        FormKind::Tool {
            account: id.into(),
            tool: key.into(),
        },
        "Run account tool",
        format!("Operation: {key}. This acts on the selected real account when confirmed."),
        fields,
        vec![],
        "Run tool",
        String::new(),
    );
    Ok(())
}
fn integer(value: &str, label: &str, minimum: i64) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|n| *n >= minimum)
        .ok_or_else(|| format!("Enter {label} as a number of at least {minimum}."))
}
pub fn submit(ui: &NativeWindow, s: &mut State) -> Result<(), String> {
    let kind = s.form.as_ref().ok_or("The form is closed.")?.kind.clone();
    let values = s.form_values();
    let v = |n: usize| values.get(n).map(String::as_str).unwrap_or("");
    let (action, payload) = match kind {
        FormKind::AddCookie => {
            if v(0).trim().is_empty() {
                return Err("Paste the session cookie first.".into());
            }
            ("addCookie", json!({"cookie":v(0)}))
        }
        FormKind::Import => ("import", json!({"password":v(0)})),
        FormKind::Export | FormKind::Backup => {
            if v(0).chars().count() < crate::limits::MIN_PASSWORD_LEN {
                return Err("Use a backup password with at least 12 characters.".into());
            }
            if v(0) != v(1) {
                return Err("The backup passwords do not match.".into());
            }
            (
                if matches!(kind, FormKind::Backup) {
                    "configureBackups"
                } else {
                    "export"
                },
                json!({"password":v(0)}),
            )
        }
        FormKind::Groups => {
            if v(0).trim().is_empty() {
                return Err("Enter a group name.".into());
            }
            ("createGroup", json!({"name":v(0).trim()}))
        }
        FormKind::RenameGroup(name) => ("renameGroup", json!({"oldName":name,"name":v(0).trim()})),
        FormKind::DeleteGroup(name) => ("deleteGroup", json!({"name":name})),
        FormKind::MoveGroup => (
            "setGroup",
            json!({"ids":s.selected.iter().collect::<Vec<_>>(),"name":v(0).trim()}),
        ),
        FormKind::Remove(ids) => ("remove", json!({"ids":ids})),
        FormKind::AddGame => (
            "addGame",
            json!({"placeId":integer(v(0),"the place ID",1)?}),
        ),
        FormKind::RemoveGame(id) => ("removeGame", json!({"placeId":id})),
        FormKind::RotateToken => ("rotateApiToken", json!({})),
        FormKind::Tool { account, tool } => (
            "accountTool",
            json!({"id":account,"tool":tool,"value":v(0)}),
        ),
        FormKind::Edit { account } => {
            let fields: Value =
                serde_json::from_str(if v(7).trim().is_empty() { "{}" } else { v(7) })
                    .map_err(|_| "Custom fields must be a valid JSON object.")?;
            if !fields.is_object() || fields.as_object().unwrap().values().any(|v| !v.is_string()) {
                return Err("Custom fields must be a JSON object with text values.".into());
            }
            let place = integer(v(4), "the relaunch place ID", 0)?;
            let delay = integer(v(6), "the relaunch delay", crate::limits::MIN_RELAUNCH)?;
            if delay > crate::limits::MAX_RELAUNCH {
                return Err(format!(
                    "Relaunch delay must be at most {} seconds.",
                    crate::limits::MAX_RELAUNCH
                ));
            }
            if v(3) == "true" && place == 0 {
                return Err("Set a relaunch place ID before enabling auto-relaunch.".into());
            }
            (
                "editAccount",
                json!({"id":account["id"],"alias":v(0),"group":v(1),"description":v(2),"autoRelaunch":v(3)=="true","placeId":place,"jobId":v(5),"relaunchSeconds":delay,"fields":fields}),
            )
        }
        FormKind::Menu | FormKind::Result => return Ok(()),
    };
    frontend::request(ui, s, action, payload, true)
}
