// life on mars?
use crate::{
    AccountRow, GameRow, GroupRow, NativeWindow, forms,
    state::{Pending, State, number, text},
};
use serde_json::{Value, json};
use slint::{ComponentHandle, Model, ModelRc, VecModel};
use std::{
    cell::RefCell,
    rc::Rc,
    sync::{Arc, Mutex},
};

pub type Shared = Arc<Mutex<State>>;
struct Models {
    accounts: Rc<VecModel<AccountRow>>,
    groups: Rc<VecModel<GroupRow>>,
    games: Rc<VecModel<GameRow>>,
    recent: Rc<VecModel<GameRow>>,
}
thread_local! {static MODELS:RefCell<Option<Models>>=const{RefCell::new(None)};}
pub fn bind(ui: &NativeWindow, s: &Shared) {
    MODELS.with(|slot| {
        let models = Models {
            accounts: Rc::new(VecModel::default()),
            groups: Rc::new(VecModel::default()),
            games: Rc::new(VecModel::default()),
            recent: Rc::new(VecModel::default()),
        };
        ui.set_accounts(ModelRc::from(models.accounts.clone()));
        ui.set_groups(ModelRc::from(models.groups.clone()));
        ui.set_games(ModelRc::from(models.games.clone()));
        ui.set_recent_games(ModelRc::from(models.recent.clone()));
        *slot.borrow_mut() = Some(models);
    });
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_action(move |action, param| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            if let Err(e) = action_ui(&ui, &mut s, &action, &param) {
                s.report(e.clone(), true);
                if s.form.is_some() {
                    ui.set_form_error(e.into());
                }
            }
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_select_account(move |id, checked| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            if checked {
                s.selected.insert(id.to_string());
            } else {
                s.selected.remove(id.as_str());
            }
            ui.set_launch_error("".into());
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_select_visible(move |checked| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            let ids: Vec<_> = s
                .visible()
                .iter()
                .map(|a| text(a, "id").to_string())
                .collect();
            for id in ids {
                if checked {
                    s.selected.insert(id);
                } else {
                    s.selected.remove(&id);
                }
            }
            ui.set_launch_error("".into());
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_search_accounts(move |query| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            s.query = query.to_string();
            ui.set_account_scroll_y(0.);
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_sort_accounts(move |sort| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            s.sort = sort;
            ui.set_account_scroll_y(0.);
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_choose_group(move |group| {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            s.group = group.to_string();
            ui.set_current_view(0);
            ui.set_account_scroll_y(0.);
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        ui.on_settings_edited(move || {
            let mut s = state.lock().unwrap();
            s.settings_dirty = true;
            s.settings_revision += 1;
        });
    }
    {
        let state = s.clone();
        ui.on_form_field_changed(move |index, value| {
            if let Some(form) = state.lock().unwrap().form.as_mut() {
                if let Some(field) = form.fields.get_mut(index as usize) {
                    field.value = value.to_string();
                }
            }
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_submit_form(move || {
            let ui = weak.unwrap();
            let mut s = state.lock().unwrap();
            ui.set_form_error("".into());
            if let Err(e) = forms::submit(&ui, &mut s) {
                ui.set_form_error(e.clone().into());
                s.report(e, true);
            }
            render(&ui, &s);
        });
    }
    {
        let state = s.clone();
        let weak = ui.as_weak();
        ui.on_cancel_form(move || {
            let ui = weak.unwrap();
            forms::close(&ui, &mut state.lock().unwrap());
        });
    }
}
fn replace_if_changed<T: Clone + PartialEq + 'static>(model: &VecModel<T>, rows: Vec<T>) {
    if model.row_count() != rows.len() {
        model.set_vec(rows);
        return;
    }
    for (index, row) in rows.into_iter().enumerate() {
        if model.row_data(index).as_ref() != Some(&row) {
            model.set_row_data(index, row);
        }
    }
}
pub fn render(ui: &NativeWindow, s: &State) {
    let visible = s.visible();
    let hide = s.snapshot["settings"]["hideUsernames"]
        .as_bool()
        .unwrap_or(false);
    let rows: Vec<_> = visible
        .iter()
        .map(|a| AccountRow {
            id: text(a, "id").into(),
            display: s.name(a).into(),
            username: if hide {
                "Username hidden".into()
            } else {
                format!("@{}", text(a, "username")).into()
            },
            group: if text(a, "group").is_empty() {
                "No group".into()
            } else {
                text(a, "group").into()
            },
            status: text(a, "status").into(),
            balance: a["robux"]
                .as_i64()
                .map(|n| format!("{n} R$"))
                .unwrap_or("—".into())
                .into(),
            last_use: ago(text(a, "lastUse")).into(),
            initials: s
                .name(a)
                .chars()
                .take(2)
                .collect::<String>()
                .to_uppercase()
                .into(),
            selected: s.selected.contains(text(a, "id")),
            error: !text(a, "lastError").is_empty() || text(a, "status") == "Needs login",
        })
        .collect();
    let names = s.groups();
    let mut groups = vec![GroupRow {
        value: "".into(),
        label: if names.is_empty() {
            "No group".into()
        } else {
            "All accounts".into()
        },
        count: s.accounts().len() as i32,
        active: s.group.is_empty(),
    }];
    for name in names.iter() {
        groups.push(GroupRow {
            value: name.clone().into(),
            label: name.clone().into(),
            count: s
                .accounts()
                .iter()
                .filter(|a| text(a, "group") == name)
                .count() as i32,
            active: s.group == *name,
        });
    }
    let ungrouped = s
        .accounts()
        .iter()
        .filter(|a| text(a, "group").is_empty())
        .count();
    if !names.is_empty() && ungrouped > 0 {
        groups.push(GroupRow {
            value: "@none".into(),
            label: "No group".into(),
            count: ungrouped as i32,
            active: s.group == "@none",
        });
    }
    let source = if s.showing_search {
        &s.search_games[..]
    } else {
        s.games()
    };
    let games: Vec<_> = source
        .iter()
        .map(|game| {
            let place = number(game, "placeId");
            let saved = s.games().iter().find(|g| number(g, "placeId") == place);
            GameRow {
                place: place.to_string().into(),
                name: text(game, "name").into(),
                detail: format!("{} / Place {}", text(game, "creator"), place).into(),
                saved: saved.is_some(),
                favorite: saved.is_some_and(|g| g["favorite"] == true),
            }
        })
        .collect();
    let recent: Vec<_> = s
        .games()
        .iter()
        .take(3)
        .map(|game| GameRow {
            place: number(game, "placeId").to_string().into(),
            name: text(game, "name").into(),
            detail: String::new().into(),
            saved: true,
            favorite: game["favorite"] == true,
        })
        .collect();
    let scroll = ui.get_account_scroll_y();
    MODELS.with(|slot| {
        if let Some(models) = slot.borrow().as_ref() {
            let same_ids = models.accounts.row_count() == rows.len()
                && rows.iter().enumerate().all(|(i, row)| {
                    models
                        .accounts
                        .row_data(i)
                        .is_some_and(|old| old.id == row.id)
                });
            if same_ids {
                replace_if_changed(models.accounts.as_ref(), rows);
            } else {
                models.accounts.set_vec(rows);
            }
            replace_if_changed(models.groups.as_ref(), groups);
            replace_if_changed(models.games.as_ref(), games);
            replace_if_changed(models.recent.as_ref(), recent);
        }
    });
    ui.set_account_scroll_y(scroll);
    ui.set_account_summary(
        format!(
            "{} shown of {}, {} online",
            visible.len(),
            s.accounts().len(),
            s.accounts().iter().filter(|a| a["running"] == true).count()
        )
        .into(),
    );
    ui.set_selected_count(s.selected.len() as i32);
    ui.set_all_selected(
        !visible.is_empty() && visible.iter().all(|a| s.selected.contains(text(a, "id"))),
    );
    ui.set_selection_summary(if s.selected.is_empty() {
        "No accounts selected".into()
    } else if s.selected.len() == 1 {
        s.account(s.selected.iter().next().unwrap())
            .map(|a| s.name(&a))
            .unwrap_or("Account selected".into())
            .into()
    } else {
        format!("{} accounts selected", s.selected.len()).into()
    });
    let launching =
        s.snapshot["launching"] == true || s.pending.values().any(|p| p.action == "launch");
    ui.set_launching(launching);
    let running = s.accounts().iter().filter(|a| a["running"] == true).count();
    let operation = if launching {
        format!("Launching / {running} instances active")
    } else {
        format!("{running} game instances active")
    };
    ui.set_operation(operation.into());
    ui.set_total_count(s.accounts().len() as i32);
    ui.set_running_count(running as i32);
    let refresh = &s.snapshot["sessionRefresh"];
    ui.set_refresh_running(refresh["running"] == true);
    ui.set_refresh_status(
        format!(
            "{} / {} of {} processed",
            text(refresh, "phase"),
            number(refresh, "processed"),
            number(refresh, "total")
        )
        .into(),
    );
    let connected = s
        .accounts()
        .iter()
        .filter(|a| a["connected"] == true)
        .count();
    let api = if s.snapshot["apiRunning"] == true {
        format!(
            "Local controls listening on port {} / {} Nexus clients connected",
            number(&s.snapshot["settings"], "apiPort"),
            connected
        )
    } else {
        "Local controls are off".into()
    };
    ui.set_api_status(api.clone().into());
    ui.set_password_status(if s.snapshot["passwords"]["available"] == false {
        "The password vault is unreadable. Open Saved logins to recover the previous copy.".into()
    } else {
        format!(
            "{} saved logins, encrypted for this Windows account.",
            number(&s.snapshot["passwords"], "count")
        )
        .into()
    });
    let backups = &s.snapshot["backups"];
    ui.set_backup_status(if backups["enabled"] == true {
        format!(
            "Daily encrypted backups enabled. {}",
            text(backups, "lastError")
        )
        .into()
    } else {
        "Scheduled backups are off.".into()
    });
    let log = s.snapshot["activity"]
        .as_array()
        .map(|entries| {
            entries
                .iter()
                .map(|e| {
                    format!(
                        "{}  [{}]  {}",
                        text(e, "time"),
                        text(e, "kind"),
                        text(e, "message")
                    )
                })
                .collect::<Vec<_>>()
                .join("\n\n")
        })
        .unwrap_or_default();
    if ui.get_activity_text().as_str() != log {
        ui.set_activity_text(log.into());
    }
    ui.set_places_more(!s.places_cursor.is_empty());
    ui.set_places_loading(
        s.pending
            .values()
            .any(|p| p.action == "searchPlaces" && p.search_generation == s.search_generation),
    );
    ui.set_places_status(if s.places_message.is_empty() {
        format!("{} saved places", s.games().len()).into()
    } else {
        s.places_message.clone().into()
    });
    ui.set_footer(if s.feedback.is_empty() {
        format!("Local vault loaded / {api}").into()
    } else {
        s.feedback.clone().into()
    });
    ui.set_footer_error(s.error);
    ui.set_verification(s.snapshot["demo"] == true);
    if !s.settings_dirty {
        let p = &s.snapshot["settings"];
        ui.set_pref_multi(p["multiInstance"] == true);
        ui.set_pref_hide(p["hideUsernames"] == true);
        ui.set_pref_windows(p["rememberWindows"] == true);
        ui.set_pref_close(p["closePrevious"] == true);
        ui.set_pref_api(p["apiEnabled"] == true);
        ui.set_pref_port(number(p, "apiPort").to_string().into());
        ui.set_pref_delay(number(p, "launchDelay").max(1).to_string().into());
        ui.set_violet(text(p, "accent") == "violet");
    }
}
fn ago(value: &str) -> String {
    if value.is_empty() {
        return "Never".into();
    }
    let Ok(date) = chrono::DateTime::parse_from_rfc3339(value) else {
        return value.into();
    };
    let days = (chrono::Utc::now() - date.with_timezone(&chrono::Utc)).num_days();
    if days <= 0 {
        "Today".into()
    } else {
        format!("{days}d ago")
    }
}

pub fn request(
    ui: &NativeWindow,
    s: &mut State,
    action: &str,
    payload: Value,
    from_form: bool,
) -> Result<(), String> {
    if !matches!(action, "state" | "searchPlaces") && s.pending.values().any(|p| p.action == action)
    {
        return Err("That operation is already running. Wait for it to finish.".into());
    }
    let client = s
        .client
        .clone()
        .ok_or("The background service is not ready.")?;
    s.serial += 1;
    let id = format!("native-{}", s.serial);
    let form = if from_form {
        s.form.as_ref().map(|f| f.generation)
    } else {
        None
    };
    let metadata = if matches!(action, "state" | "servers" | "searchPlaces") {
        payload.clone()
    } else {
        Value::Null
    };
    s.pending.insert(
        id.clone(),
        Pending {
            action: action.into(),
            payload: metadata,
            form,
            search_generation: s.search_generation,
            context: s.form_serial,
            settings_revision: s.settings_revision,
            view: ui.get_current_view(),
        },
    );
    if let Err(e) = client.send(&id, action, payload) {
        s.pending.remove(&id);
        return Err(e);
    }
    if from_form {
        ui.set_form_busy(true);
    }
    if action != "state" {
        s.report(
            match action {
                "launch" => "Starting launch queue",
                "refresh" => "Checking account sessions",
                "import" => "Opening account import",
                "export" => "Preparing encrypted export",
                "searchPlaces" => "Searching experiences",
                _ => "Applying changes",
            },
            false,
        );
    }
    Ok(())
}
fn positive(value: &str, label: &str) -> Result<i64, String> {
    value
        .trim()
        .parse::<i64>()
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| format!("Enter {label} greater than zero."))
}
pub fn action_ui(
    ui: &NativeWindow,
    s: &mut State,
    action: &str,
    param: &str,
) -> Result<(), String> {
    if action == "rowMenu" {
        s.account(param)?;
        s.selected.clear();
        s.selected.insert(param.into());
        forms::open(ui, s, "accountMenu", "")?;
        return Ok(());
    }
    if forms::open(ui, s, action, param)? {
        return Ok(());
    }
    if action == "formChoice" {
        if let Some(key) = param.strip_prefix("send:") {
            forms::close(ui, s);
            return request(ui, s, key, json!({}), false);
        }
        for (prefix, command) in [
            ("refreshLogin:", "refreshLogin"),
            ("browser:", "browser"),
            ("profile:", "openProfile"),
        ] {
            if let Some(id) = param.strip_prefix(prefix) {
                let id = id.to_string();
                forms::close(ui, s);
                return request(ui, s, command, json!({"id":id}), false);
            }
        }
        for (prefix, command) in [
            ("manageGroup:", "manageGroup"),
            ("deleteGroupForm:", "deleteGroupForm"),
            ("tools:", "tools"),
        ] {
            if let Some(value) = param.strip_prefix(prefix) {
                return action_ui(ui, s, command, value);
            }
        }
        if let Some(rest) = param.strip_prefix("tool:") {
            let (id, key) = rest.split_once(':').ok_or("Tool selection is invalid.")?;
            return forms::tool(ui, s, id, key);
        }
        if let Some(rest) = param.strip_prefix("server:") {
            let (place, job) = rest.split_once(':').ok_or("Server selection is invalid.")?;
            ui.set_place_id(place.into());
            ui.set_server_code(job.into());
            ui.set_mode_index(0);
            ui.set_current_view(0);
            forms::close(ui, s);
            s.report("Server selected. Choose accounts and launch.", false);
            return Ok(());
        }
        if let Some(rest) = param.strip_prefix("moreServers:") {
            let (place, cursor) = rest.split_once(':').ok_or("Server cursor is invalid.")?;
            return request(
                ui,
                s,
                "servers",
                json!({"placeId":positive(place,"a place ID")?,"cursor":cursor}),
                false,
            );
        }
        forms::close(ui, s);
        return action_ui(ui, s, param, "");
    }
    match action {
        "launch" => {
            if s.selected.is_empty() {
                ui.set_launch_error("Select accounts in the table first.".into());
                return Ok(());
            }
            let mode = ui.get_mode_index();
            let id = positive(
                if mode == 2 {
                    ui.get_follow_id()
                } else {
                    ui.get_place_id()
                }
                .as_str(),
                if mode == 2 { "a user ID" } else { "a place ID" },
            );
            let id = match id {
                Ok(v) => v,
                Err(e) => {
                    ui.set_launch_error(e.into());
                    return Ok(());
                }
            };
            if mode == 1 && ui.get_server_code().trim().is_empty() {
                ui.set_launch_error("Enter the private server code.".into());
                return Ok(());
            }
            ui.set_launch_error("".into());
            request(
                ui,
                s,
                "launch",
                json!({"ids":s.selected.iter().collect::<Vec<_>>(),"mode":match mode{1=>"private",2=>"follow",_=>"game"},"placeId":if mode==2{0}else{id},"userId":if mode==2{id}else{0},"jobId":ui.get_server_code().as_str()}),
                false,
            )?;
        }
        "refreshSelected" => {
            let ids = if s.selected.is_empty() {
                s.accounts()
                    .iter()
                    .map(|a| text(a, "id").to_string())
                    .collect()
            } else {
                s.selected.iter().cloned().collect::<Vec<_>>()
            };
            request(ui, s, "refresh", json!({"ids":ids}), false)?;
        }
        "browserSelected" => {
            let id = s.single()?;
            request(ui, s, "browser", json!({"id":id}), false)?;
        }
        "stop" => {
            if s.selected.is_empty() {
                return Err("Select accounts to stop.".into());
            }
            request(ui, s, "stop", s.selected_payload(), false)?;
        }
        "saveSettings" => {
            let delay = positive(ui.get_pref_delay().as_str(), "a launch delay")?;
            if delay > 60 {
                return Err("Launch delay must be between 1 and 60 seconds.".into());
            }
            let port = positive(ui.get_pref_port().as_str(), "a port")?;
            if !(1024..=65535).contains(&port) {
                return Err("Use a local port between 1024 and 65535.".into());
            }
            request(
                ui,
                s,
                "settings",
                json!({"multiInstance":ui.get_pref_multi(),"closePrevious":ui.get_pref_close(),"rememberWindows":ui.get_pref_windows(),"hideUsernames":ui.get_pref_hide(),"launchDelay":delay,"apiEnabled":ui.get_pref_api(),"apiPort":port,"accent":if ui.get_violet(){"violet"}else{"blue"}}),
                false,
            )?;
        }
        "searchPlaces" | "morePlaces" => {
            let more = action == "morePlaces";
            if !more {
                s.places_query = ui.get_places_query().trim().to_string();
                s.search_generation += 1;
                s.places_cursor.clear();
                s.places_session.clear();
                s.search_games.clear();
            }
            if s.places_query.chars().count() < 2 {
                return Err("Enter at least two characters to search experiences.".into());
            }
            s.showing_search = true;
            s.places_message = format!("Searching for {}", s.places_query);
            request(
                ui,
                s,
                "searchPlaces",
                json!({"query":s.places_query,"cursor":if more{&s.places_cursor}else{""},"session":s.places_session}),
                false,
            )?;
        }
        "savedPlaces" => {
            s.showing_search = false;
            s.places_message.clear();
            s.places_cursor.clear();
        }
        "usePlace" => {
            positive(param, "a place ID")?;
            ui.set_place_id(param.into());
            ui.set_server_code("".into());
            ui.set_mode_index(0);
            ui.set_current_view(0);
            s.report("Experience selected. Select accounts and launch.", false);
        }
        "saveGame" | "favoriteGame" | "servers" => {
            let place = positive(param, "a place ID")?;
            request(
                ui,
                s,
                match action {
                    "saveGame" => "addGame",
                    "favoriteGame" => "favorite",
                    _ => "servers",
                },
                json!({"placeId":place}),
                false,
            )?;
        }
        "nexusSend" => {
            if s.selected.is_empty() {
                return Err("Select connected accounts on the Accounts tab.".into());
            }
            request(
                ui,
                s,
                "nexusSend",
                json!({"ids":s.selected.iter().collect::<Vec<_>>(),"message":ui.get_nexus_text().as_str()}),
                false,
            )?;
        }
        "copyActivity" => {
            arboard::Clipboard::new()
                .and_then(|mut c| c.set_text(ui.get_activity_text().to_string()))
                .map_err(|e| format!("Activity could not be copied: {e}"))?;
            s.report("Activity copied.", false);
        }
        "refreshExpired" | "skipSessionRefresh" | "stopSessionRefresh" | "cancelLaunch"
        | "manageLogins" | "copyApiToken" | "backupNow" | "disableBackups" => {
            request(ui, s, action, json!({}), false)?;
        }
        _ => return Err(format!("Unknown action: {action}")),
    }
    Ok(())
}

pub fn message(ui: &NativeWindow, s: &mut State, message: Value) {
    match text(&message, "type") {
        "state" => {
            s.accept_snapshot(message["data"].clone());
            if !s.launch_initialised {
                s.feedback.clear();
                if let Some(place) = s.games().first() {
                    ui.set_place_id(number(place, "placeId").to_string().into());
                }
                s.launch_initialised = true;
            }
        }
        "accountAccepted" => {
            let _ = request(ui, s, "state", json!({"acceptedId":message["id"]}), false);
        }
        "auxiliaryVerified" => s.auxiliary_verified = true,
        "result" => {
            let Some(pending) = s.pending.remove(text(&message, "id")) else {
                return;
            };
            let active_form =
                pending.form.is_some() && s.form.as_ref().map(|f| f.generation) == pending.form;
            if active_form {
                ui.set_form_busy(false);
            }
            if message["ok"] == true
                && pending.action == "settings"
                && pending.settings_revision == s.settings_revision
            {
                s.settings_dirty = false;
            }
            if message["ok"] != true {
                let error = text(&message, "error").to_string();
                s.report(error.clone(), true);
                if active_form {
                    ui.set_form_error(error.into());
                }
                if pending.action == "settings" {
                    let _ = request(ui, s, "state", json!({}), false);
                }
                render(ui, s);
                return;
            }
            let data = &message["data"];
            if pending.action == "state" {
                s.accept_snapshot(data.clone());
                if let Some(id) = pending.payload["acceptedId"].as_str() {
                    if s.account(id).is_ok() {
                        s.selected.clear();
                        s.selected.insert(id.into());
                        s.group.clear();
                        s.query.clear();
                        ui.set_account_query("".into());
                        ui.set_current_view(0);
                    }
                }
            } else if pending.action == "searchPlaces" {
                if pending.search_generation == s.search_generation {
                    if let Some(games) = data["games"].as_array() {
                        s.search_games.extend(games.iter().cloned());
                    }
                    s.places_cursor = text(data, "nextPageToken").into();
                    s.places_session = text(data, "sessionId").into();
                    s.places_message =
                        format!("{} results for {}", s.search_games.len(), s.places_query);
                }
            } else if pending.action == "servers"
                && pending.context == s.form_serial
                && pending.view == ui.get_current_view()
            {
                let place = number(&pending.payload, "placeId");
                let mut choices: Vec<_> = data["data"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|server| {
                        let id = text(server, "id");
                        if id.is_empty() {
                            None
                        } else {
                            Some((
                                format!(
                                    "{} / {} players, {} ms ping",
                                    number(server, "playing"),
                                    number(server, "maxPlayers"),
                                    number(server, "ping")
                                ),
                                format!("server:{place}:{id}"),
                            ))
                        }
                    })
                    .collect();
                let cursor = text(data, "nextPageCursor");
                if !cursor.is_empty() {
                    choices.push((
                        "More servers".into(),
                        format!("moreServers:{place}:{cursor}"),
                    ));
                }
                forms::show(
                    ui,
                    s,
                    crate::state::FormKind::Menu,
                    "Public servers",
                    if choices.is_empty() {
                        "No available public servers were returned."
                    } else {
                        "Choose a server. This fills launch settings without starting a client."
                    },
                    vec![],
                    choices,
                    "",
                    String::new(),
                );
            } else {
                if active_form {
                    forms::close(ui, s);
                }
                if pending.action == "accountTool" && active_form {
                    forms::result(ui, s, "Account tool result", data);
                }
                if pending.action == "launch" && number(data, "failed") > 0 {
                    s.report(
                        format!(
                            "{} launches failed. Open account options for details.",
                            number(data, "failed")
                        ),
                        true,
                    );
                } else {
                    s.report(match pending.action.as_str(){"settings"=>"Settings saved.","editAccount"=>"Account saved.","remove"=>"Accounts removed.","import"=>"Import finished or cancelled. Check Activity for details.","export"=>"Backup dialogue finished. Check Activity for the saved-file confirmation.","launch"=>"Launch queue finished.","createGroup"=>"Group created.","renameGroup"=>"Group renamed.","deleteGroup"=>"Group deleted. Accounts kept.","setGroup"=>"Accounts moved.","browser"=>"Account browser requested.",_=>"Operation finished."},false);
                }
                let _ = request(ui, s, "state", json!({}), false);
            }
        }
        _ => {}
    }
    render(ui, s);
}
