//! Import, export, backup schedule, token rotation and place dialogs.
use super::*;

const MIN_PASSWORD_LEN: usize = 12;

pub(super) struct Passwords {
    password: Entity<InputState>,
    confirm: Entity<InputState>,
}

impl Passwords {
    pub(super) fn first(&self) -> Entity<InputState> {
        self.password.clone()
    }
}

impl Passwords {
    fn new(w: &mut Window, cx: &mut App) -> Self {
        Self {
            password: secret_input(w, cx),
            confirm: secret_input(w, cx),
        }
    }

    fn checked(&self, cx: &App) -> Result<String, &'static str> {
        let password = read(&self.password, cx);
        if password.chars().count() < MIN_PASSWORD_LEN {
            return Err("Use at least 12 characters.");
        }
        if password != read(&self.confirm, cx) {
            return Err("The passwords do not match.");
        }
        Ok(password)
    }

    fn fields(&self, label: &'static str) -> Div {
        col()
            .gap(px(12.))
            .child(field(label, input(&self.password, 32.)))
            .child(field("Confirm password", input(&self.confirm, 32.)))
    }
}

#[derive(Default)]
pub(super) struct Servers {
    place: i64,
    rows: Vec<(String, String)>,
    cursor: String,
    loaded: bool,
}

fn server_rows(value: &Value) -> Vec<(String, String)> {
    let list = value["data"].as_array().cloned().unwrap_or_default();
    let describe = |server: &Value| {
        let id = server["id"].as_str()?.to_owned();
        let playing = server["playing"].as_i64().unwrap_or(0);
        let max = server["maxPlayers"].as_i64().unwrap_or(0);
        Some((id, format!("{playing}/{max} players")))
    };
    list.iter().filter_map(describe).collect()
}

impl Dashboard {
    pub(in crate::ui) fn open_import(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let password = secret_input(w, cx);
        self.show(Kind::Import(password), cx);
    }

    pub(in crate::ui) fn open_export(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let fields = Passwords::new(w, cx);
        self.show(Kind::Export(fields), cx);
    }

    pub(in crate::ui) fn open_backup_setup(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let fields = Passwords::new(w, cx);
        self.show(Kind::BackupSetup(fields), cx);
    }

    pub(in crate::ui) fn open_rotate_token(&mut self, cx: &mut Context<Self>) {
        self.show(Kind::RotateToken, cx);
    }

    pub(in crate::ui) fn open_add_place(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let input = line_input("4924922222", String::new(), w, cx);
        self.show(Kind::AddPlace(input), cx);
    }

    pub(in crate::ui) fn open_servers(&mut self, place: i64, cx: &mut Context<Self>) {
        let servers = Servers {
            place,
            ..Default::default()
        };
        self.show(Kind::Servers(servers), cx);
        self.load_servers(cx);
    }

    fn import_accounts(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Import(password),
            ..
        }) = &self.modal
        else {
            return;
        };
        let payload = json!({ "password": read(password, cx) });
        self.submit("import", payload, "", cx);
    }

    fn export_accounts(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Export(fields),
            ..
        }) = &self.modal
        else {
            return;
        };
        match fields.checked(cx) {
            Ok(password) => self.submit("export", json!({ "password": password }), "", cx),
            Err(message) => self.fail(message, cx),
        }
    }

    fn configure_backups(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::BackupSetup(fields),
            ..
        }) = &self.modal
        else {
            return;
        };
        match fields.checked(cx) {
            Ok(password) => {
                let payload = json!({ "password": password });
                self.submit("configureBackups", payload, "", cx)
            }
            Err(message) => self.fail(message, cx),
        }
    }

    fn rotate_token(&mut self, cx: &mut Context<Self>) {
        let message = "Token regenerated. Copy the new token from Settings.";
        self.submit("rotateApiToken", json!({}), message, cx);
    }

    fn save_place(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::AddPlace(input),
            ..
        }) = &self.modal
        else {
            return;
        };
        let Ok(place @ 1..) = read(input, cx).trim().parse::<i64>() else {
            return self.fail("Enter a valid numeric place ID.", cx);
        };
        self.submit("addGame", json!({ "placeId": place }), "Place saved.", cx);
    }

    fn load_servers(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Servers(servers),
            serial,
            ..
        }) = &self.modal
        else {
            return;
        };
        let serial = *serial;
        let payload = json!({ "placeId": servers.place, "cursor": servers.cursor });
        let sent = self.request("servers", payload, cx, move |this, result, cx| {
            let Some(modal) = this.modal.as_mut().filter(|m| m.serial == serial) else {
                return;
            };
            match (result, &mut modal.kind) {
                (Ok(value), Kind::Servers(servers)) => {
                    servers.rows.extend(server_rows(&value));
                    servers.cursor = value["nextPageCursor"].as_str().unwrap_or("").to_owned();
                    servers.loaded = true;
                    modal.error.clear();
                }
                (Err(message), Kind::Servers(servers)) => {
                    servers.loaded = true;
                    modal.error = message;
                }
                _ => {}
            }
            cx.notify();
        });
        if let Some(modal) = self.modal.as_mut().filter(|_| !sent) {
            // A refused "More servers" only needs the toast.
            if let Kind::Servers(servers) = &mut modal.kind
                && !servers.loaded
            {
                servers.loaded = true;
                modal.error = "A server list is still loading. Reopen this in a moment.".into();
            }
        }
    }

    pub(super) fn import_body(&self, password: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let intro = "Choose an Orbit backup or a Roblox Account Manager file next. Enter its password if it has one. Saved passwords are shown for review before anything is imported.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(field("File password (if any)", input(password, 32.)))
            .child(self.actions(
                "Choose file",
                Tone::Primary(self.accent()),
                Self::import_accounts,
                cx,
            ))
    }

    pub(super) fn export_body(&self, fields: &Passwords, cx: &mut Context<Self>) -> Div {
        let intro = "The export is encrypted with this password. Keep it somewhere safe: the file cannot be opened without it.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(fields.fields("Export password"))
            .child(self.actions(
                "Choose where to save",
                Tone::Primary(self.accent()),
                Self::export_accounts,
                cx,
            ))
    }

    pub(super) fn backup_body(&self, fields: &Passwords, cx: &mut Context<Self>) -> Div {
        let intro = "Choose a folder next. Orbit saves a backup daily while open and keeps the latest seven. Your backup password is protected for your Windows account; keep your own copy for recovery.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(fields.fields("Backup password"))
            .child(self.actions(
                "Choose backup folder",
                Tone::Primary(self.accent()),
                Self::configure_backups,
                cx,
            ))
    }

    pub(super) fn rotate_body(&self, cx: &mut Context<Self>) -> Div {
        let intro = "Existing API clients must use the new token. Connected Nexus clients will be disconnected.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(self.actions(
                "Regenerate token",
                Tone::Primary(self.accent()),
                Self::rotate_token,
                cx,
            ))
    }

    pub(super) fn add_place_body(&self, place: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let intro = "Find the place ID in a Roblox experience URL, just after /games/.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(field("Place ID", input(place, 32.)))
            .child(self.actions(
                "Add to library",
                Tone::Primary(self.accent()),
                Self::save_place,
                cx,
            ))
    }

    fn server_row(
        &self,
        place: i64,
        i: usize,
        id: &str,
        label: &str,
        cx: &mut Context<Self>,
    ) -> Div {
        let job = id.to_owned();
        let pick = kit::button(("pick-server", i), "Use server", None, Tone::Plain)
            .on_click(cx.listener(move |this, _, w, cx| this.use_place(place, &job, w, cx)));
        let short: String = id.chars().take(8).collect();
        row()
            .gap(px(10.))
            .child(text(short, 12., MUTED).font_family("Consolas"))
            .child(text(label.to_owned(), 12., INK).flex_1())
            .child(pick)
    }

    pub(super) fn servers_body(&self, servers: &Servers, cx: &mut Context<Self>) -> Div {
        let rows: Vec<Div> = servers
            .rows
            .iter()
            .enumerate()
            .map(|(i, (id, label))| self.server_row(servers.place, i, id, label, cx))
            .collect();
        let status = if !servers.loaded {
            Some("Loading servers…")
        } else if servers.rows.is_empty() && self.modal.as_ref().is_some_and(|m| m.error.is_empty()) {
            Some("No public servers with free slots.")
        } else {
            None
        };
        let more = kit::button("more-servers", "More servers", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.load_servers(cx)));
        col()
            .gap(px(8.))
            .children(status.map(|s| text(s, 12., MUTED)))
            .children(rows)
            .when(!servers.cursor.is_empty(), |el| el.child(row().child(more)))
    }
}
