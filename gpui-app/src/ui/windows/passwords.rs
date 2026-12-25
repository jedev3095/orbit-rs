//! Local password manager window.
use super::*;
use std::collections::HashMap;
use gpui_component::input::{InputEvent, InputState};
use serde::Deserialize;
use serde_json::json;
use std::ops::Range;

#[derive(Deserialize, Clone)]
struct Entry {
    id: String,
    name: String,
    username: String,
    website: String,
    added: String,
}

#[derive(Deserialize)]
struct Listing {
    entries: Vec<Entry>,
    pick: bool,
    #[serde(rename = "match")]
    matched: Option<String>,
    summary: String,
}

struct LoginForm {
    /// `None` while adding a new login.
    id: Option<String>,
    name: Entity<InputState>,
    username: Entity<InputState>,
    password: Entity<InputState>,
}

enum Dialog {
    Login(LoginForm),
    Export(Entity<InputState>, Entity<InputState>),
    Restore(Entity<InputState>),
    /// Holds the ID that was selected when the question was asked.
    Delete(String),
    Recover,
}

pub(super) struct Passwords {
    port: Port,
    accent: Accent,
    search: Entity<InputState>,
    entries: Vec<Entry>,
    pick: bool,
    summary: String,
    selected: Option<String>,
    editing: Option<String>,
    dialog: Option<Dialog>,
    /// Which dialog is open, and which one sent each request still running.
    serial: u64,
    sent: HashMap<String, u64>,
    focused: u64,
    error: String,
    toast: Toast,
    _listener: Task<()>,
}

fn field_input(value: &str, masked: bool, w: &mut Window, cx: &mut App) -> Entity<InputState> {
    let value = value.to_owned();
    cx.new(|cx| InputState::new(w, cx).masked(masked).default_value(value))
}

fn value(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

impl Page for Passwords {
    fn port(&mut self) -> &mut Port {
        &mut self.port
    }

    fn receive(&mut self, incoming: Incoming, w: &mut Window, cx: &mut Context<Self>) {
        match incoming {
            Incoming::Push(message) if message["type"] == "changed" => self.reload(),
            Incoming::Push(_) => {}
            Incoming::Reply(action, Err(message)) => self.failed(action, message, cx),
            Incoming::Reply(action, Ok(data)) => self.succeeded(action, data, w, cx),
        }
    }
}

impl Passwords {
    pub(super) fn new(
        port: Port,
        events: Receiver<Event>,
        accent: Accent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let search = cx.new(|cx| InputState::new(w, cx).placeholder("Search saved logins"));
        cx.subscribe(&search, |_, _, event: &InputEvent, cx| {
            if matches!(event, InputEvent::Change) {
                cx.notify()
            }
        })
        .detach();
        let mut this = Self {
            _listener: listen(events, w, cx),
            port,
            accent,
            search,
            entries: Vec::new(),
            pick: false,
            summary: String::new(),
            selected: None,
            editing: None,
            dialog: None,
            serial: 0,
            sent: HashMap::new(),
            focused: 0,
            error: String::new(),
            toast: Toast::default(),
        };
        this.reload();
        this
    }

    fn reload(&mut self) {
        // A list already on its way will include whatever just changed.
        let _ = self.port.call("list", json!({}));
    }

    fn say(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast
            .say(message, |this: &mut Self| &mut this.toast, cx);
    }

    /// Returns whether the request was accepted.
    fn send(&mut self, action: &'static str, payload: Value, cx: &mut Context<Self>) -> bool {
        self.error.clear();
        match self.port.call(action, payload) {
            Ok(_) => true,
            Err(message) => {
                self.say(message, cx);
                false
            }
        }
    }

    fn failed(&mut self, action: &str, message: String, cx: &mut Context<Self>) {
        let in_dialog = matches!(action, "save" | "export" | "restore");
        if in_dialog && self.dialog.is_some() && self.sent.get(action) == Some(&self.serial) {
            self.error = message;
        } else {
            self.say(message, cx);
        }
    }

    fn succeeded(&mut self, action: &str, data: Value, w: &mut Window, cx: &mut Context<Self>) {
        match action {
            "list" => return self.listed(data, cx),
            "get" => return self.edit_loaded(&data, w, cx),
            "save" | "export" => self.close_sent(action),
            "restore" => {
                self.close_sent(action);
                if let Some(added) = data["added"].as_u64() {
                    self.say(format!("Restored {added} logins."), cx);
                }
            }
            "importCsv" => {
                if let Some(added) = data["added"].as_u64() {
                    let message =
                        format!("Imported {added} logins. Original CSV is still plaintext.");
                    self.say(message, cx);
                }
            }
            "delete" => self.selected = None,
            _ => {}
        }
        self.reload();
    }

    /// A late reply must not close a dialog opened since.
    fn close_sent(&mut self, action: &str) {
        if self.sent.get(action) == Some(&self.serial) {
            self.dialog = None;
        }
    }

    fn listed(&mut self, data: Value, cx: &mut Context<Self>) {
        let Ok(listing) = serde_json::from_value::<Listing>(data) else {
            return self.say("The saved logins could not be read.", cx);
        };
        self.entries = listing.entries;
        self.pick = listing.pick;
        self.summary = listing.summary;
        let entries = &self.entries;
        self.selected = self
            .selected
            .take()
            .filter(|id| entries.iter().any(|e| e.id == *id))
            .or(listing.matched);
    }

    /// The selection, if the search has not hidden it.
    fn need_selection(&mut self, cx: &mut Context<Self>) -> Option<String> {
        let shown = self.visible(cx);
        let selected = self
            .selected
            .clone()
            .filter(|id| shown.iter().any(|e| e.id == *id));
        if selected.is_none() {
            self.say("Select a saved login first.", cx);
        }
        selected
    }

    fn show(&mut self, dialog: Option<Dialog>, cx: &mut Context<Self>) {
        self.dialog = dialog;
        self.serial += 1;
        self.error.clear();
        cx.notify();
    }

    fn edit(&mut self, cx: &mut Context<Self>) {
        let Some(id) = self.need_selection(cx) else {
            return;
        };
        // Only once accepted: a refused second request must not retarget the first.
        self.error.clear();
        match self.port.call("get", json!({ "id": id })) {
            Ok(_) => self.editing = Some(id),
            Err(message) => self.say(message, cx),
        }
    }

    fn edit_loaded(&mut self, data: &Value, w: &mut Window, cx: &mut Context<Self>) {
        let Some(id) = self.editing.take() else {
            return;
        };
        let text = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
        let form = LoginForm {
            id: Some(id),
            name: field_input(&text("name"), false, w, cx),
            username: field_input(&text("username"), false, w, cx),
            password: field_input(&text("password"), true, w, cx),
        };
        self.show(Some(Dialog::Login(form)), cx);
    }

    fn add(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let form = LoginForm {
            id: None,
            name: field_input("Roblox", false, w, cx),
            username: field_input("", false, w, cx),
            password: field_input("", true, w, cx),
        };
        self.show(Some(Dialog::Login(form)), cx);
    }

    fn use_login(&mut self, cx: &mut Context<Self>) {
        if let Some(id) = self.need_selection(cx) {
            self.send("use", json!({ "id": id }), cx);
        }
    }

    fn confirm(&mut self, cx: &mut Context<Self>) {
        let (action, payload) = match &self.dialog {
            None => return,
            Some(Dialog::Login(form)) => {
                let mut payload = json!({
                    "name": value(&form.name, cx),
                    "username": value(&form.username, cx),
                    "password": value(&form.password, cx),
                });
                if let Some(id) = &form.id {
                    payload["id"] = json!(id);
                }
                ("save", payload)
            }
            Some(Dialog::Export(password, again)) => {
                let password = value(password, cx);
                if password.chars().count() < 12 || password != value(again, cx) {
                    self.error = "Use at least 12 characters and matching passwords.".into();
                    return cx.notify();
                }
                ("export", json!({ "password": password }))
            }
            Some(Dialog::Restore(password)) => {
                ("restore", json!({ "password": value(password, cx) }))
            }
            Some(Dialog::Delete(id)) => ("delete", json!({ "id": id })),
            Some(Dialog::Recover) => ("recover", json!({})),
        };
        if matches!(action, "delete" | "recover") {
            self.dialog = None;
        }
        if self.send(action, payload, cx) {
            self.sent.insert(action.to_owned(), self.serial);
        }
        cx.notify();
    }

    fn visible(&self, cx: &App) -> Vec<Entry> {
        let query = value(&self.search, cx).to_lowercase();
        let matches = |e: &&Entry| {
            format!("{} {}", e.name, e.username)
                .to_lowercase()
                .contains(&query)
        };
        self.entries.iter().filter(matches).cloned().collect()
    }

    fn toolbar(&self, cx: &mut Context<Self>) -> Div {
        let add = button("pm-add", "Add login", Some("plus"), Tone::Plain)
            .on_click(cx.listener(|this, _, w, cx| this.add(w, cx)));
        let edit = button("pm-edit", "Edit", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.edit(cx)));
        let delete = button("pm-delete", "Delete", None, Tone::Plain).on_click(cx.listener(
            |this, _, _, cx| {
                if let Some(id) = this.need_selection(cx) {
                    this.show(Some(Dialog::Delete(id)), cx)
                }
            },
        ));
        let fill = button("pm-use", "Fill & sign in", None, Tone::Primary(self.accent))
            .on_click(cx.listener(|this, _, _, cx| this.use_login(cx)));
        row()
            .p(px(12.))
            .pb(px(8.))
            .gap(px(8.))
            .child(input(&self.search, 30.).w(px(280.)).flex_shrink(1.))
            .child(add)
            .child(edit)
            .child(delete)
            .when(self.pick, |el| el.child(fill))
    }

    fn file_buttons(&self, cx: &mut Context<Self>) -> Div {
        let csv = button("pm-csv", "Import CSV", Some("download"), Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| {
                this.send("importCsv", json!({}), cx);
            }));
        let export = button("pm-export", "Encrypted export", None, Tone::Plain).on_click(
            cx.listener(|this, _, w, cx| {
                let dialog =
                    Dialog::Export(field_input("", true, w, cx), field_input("", true, w, cx));
                this.show(Some(dialog), cx)
            }),
        );
        let restore =
            button("pm-restore", "Restore export", None, Tone::Plain).on_click(cx.listener(
                |this, _, w, cx| this.show(Some(Dialog::Restore(field_input("", true, w, cx))), cx),
            ));
        let recover = button("pm-recover", "Recover previous", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.show(Some(Dialog::Recover), cx)));
        row()
            .px(px(12.))
            .pb(px(10.))
            .gap(px(8.))
            .child(csv)
            .child(export)
            .child(restore)
            .child(recover)
    }

    fn head(&self) -> Div {
        let cell = |label: &'static str| strong(label, 12., HEAD_INK).px(px(12.));
        row()
            .h(px(33.))
            .flex_shrink_0()
            .bg(rgb(HEAD))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(cell("Name").w(relative(0.2)))
            .child(cell("Username / email").w(relative(0.38)))
            .child(cell("Website").w(relative(0.22)))
            .child(cell("Added").w(relative(0.2)))
    }

    fn entry_row(&self, index: usize, entry: Entry, cx: &mut Context<Self>) -> Stateful<Div> {
        let cell = |value: String| text(value, 12., INK).px(px(12.)).truncate();
        let selected = self.selected.as_ref() == Some(&entry.id);
        let id = entry.id;
        row()
            .id(("login", index))
            .w_full()
            .h(px(36.))
            .border_b_1()
            .border_color(rgb(LINE))
            .cursor_pointer()
            .when(selected, |el| el.bg(rgb(self.accent.tint)))
            .child(cell(entry.name).w(relative(0.2)))
            .child(cell(entry.username).w(relative(0.38)))
            .child(cell(entry.website).w(relative(0.22)))
            .child(cell(entry.added).w(relative(0.2)))
            .on_click(cx.listener(move |this, event: &ClickEvent, _, cx| {
                this.selected = Some(id.clone());
                match (event.click_count(), this.pick) {
                    (2, true) => this.use_login(cx),
                    (2, false) => this.edit(cx),
                    _ => {}
                }
                cx.notify();
            }))
    }

    fn table(&self, cx: &mut Context<Self>) -> Div {
        let entries = self.visible(cx);
        let count = entries.len();
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            range
                .map(|i| this.entry_row(i, entries[i].clone(), cx))
                .collect::<Vec<_>>()
        });
        col()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(self.head())
            .child(uniform_list("logins", count, rows).flex_1())
    }

    fn dialog_content(&self, dialog: &Dialog) -> (&'static str, &'static str, Div) {
        let body = col().gap(px(12.));
        match dialog {
            Dialog::Login(form) => {
                let title = if form.id.is_some() {
                    "Edit Roblox login"
                } else {
                    "Add Roblox login"
                };
                let body = body
                    .child(field("Name", input(&form.name, 32.)))
                    .child(field("Username or email", input(&form.username, 32.)))
                    .child(field("Password", input(&form.password, 32.)));
                (title, "Save encrypted", body)
            }
            Dialog::Export(password, again) => {
                let body = body
                    .child(field(
                        "Export password (at least 12 characters)",
                        input(password, 32.),
                    ))
                    .child(field("Confirm password", input(again, 32.)));
                ("Encrypt password export", "Continue", body)
            }
            Dialog::Restore(password) => {
                let body = body.child(field("Export password", input(password, 32.)));
                ("Unlock password export", "Choose file", body)
            }
            Dialog::Delete(id) => {
                let entry = self.entries.iter().find(|e| e.id == *id);
                let name = entry.map(|e| format!("{} ({})", e.name, e.username));
                let warning = format!(
                    "Remove the saved password for {}? Its Roblox session and historical encrypted backups will remain.",
                    name.unwrap_or_else(|| "this login".into())
                );
                (
                    "Delete saved login?",
                    "Delete",
                    body.child(text(warning, 12., INK)),
                )
            }
            Dialog::Recover => {
                let warning = "Restore the previous encrypted local password vault? The current file will be preserved.";
                (
                    "Recover previous vault?",
                    "Restore",
                    body.child(text(warning, 12., INK)),
                )
            }
        }
    }

    /// Keeps typing and pasting inside a newly opened dialog.
    fn focus_dialog(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        if self.focused == self.serial {
            return;
        }
        self.focused = self.serial;
        let input = match &self.dialog {
            Some(Dialog::Login(form)) => Some(form.name.clone()),
            Some(Dialog::Export(password, _) | Dialog::Restore(password)) => Some(password.clone()),
            Some(_) => None,
            None => return,
        };
        match input {
            Some(input) => input.update(cx, |state, cx| state.focus(w, cx)),
            None => w.blur(cx),
        }
    }

    fn dialog_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let dialog = self.dialog.as_ref()?;
        let (title, label, body) = self.dialog_content(dialog);
        let tone = if matches!(dialog, Dialog::Delete(_)) {
            Tone::Danger
        } else {
            Tone::Primary(self.accent)
        };
        let cancel = button("pm-cancel", "Cancel", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.show(None, cx)));
        let confirm = button("pm-confirm", label, None, tone)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.confirm(cx)));
        let card = col()
            .w(px(440.))
            .p(px(18.))
            .gap(px(14.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .child(strong(title, 14., INK))
            .child(body)
            .when(!self.error.is_empty(), |el| {
                el.child(text(self.error.clone(), 12., 0xf0a0a0))
            })
            .child(row().justify_end().gap(px(8.)).child(cancel).child(confirm));
        let backdrop = row().absolute().inset_0().justify_center();
        Some(backdrop.bg(rgba(0x00000066)).occlude().child(card))
    }
}

impl Render for Passwords {
    fn render(&mut self, w: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        self.focus_dialog(w, cx);
        page_root()
            .child(self.toolbar(cx))
            .child(self.file_buttons(cx))
            .child(
                text(self.summary.clone(), 12., MUTED)
                    .px(px(12.))
                    .pb(px(10.)),
            )
            .child(self.table(cx))
            .children(self.dialog_view(cx))
            .children(self.toast.view())
    }
}
