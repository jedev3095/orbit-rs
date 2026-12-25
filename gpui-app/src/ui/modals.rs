//! Dialog frame and shared dialog plumbing. An open dialog owns its drafts and
//! the IDs it acts on, so nothing outside it can retarget or overwrite them.
mod account;
mod add;
mod data;
mod groups;

use super::*;
use crate::kit;

enum Kind {
    Add,
    Cookie(Entity<InputState>),
    Edit(Box<account::EditDraft>),
    Failure(Uuid),
    Tools(account::ToolDraft),
    Remove(Vec<Uuid>),
    NewGroup(Entity<InputState>),
    ManageGroup(String, Entity<InputState>),
    DeleteGroup(String),
    Import(Entity<InputState>),
    Export(data::Passwords),
    BackupSetup(data::Passwords),
    RotateToken,
    AddPlace(Entity<InputState>),
    Servers(data::Servers),
}

pub(super) struct Modal {
    /// Distinguishes this dialog from a later one, for late replies.
    serial: u64,
    kind: Kind,
    error: String,
}

type Act = fn(&mut Dashboard, &mut Context<Dashboard>);

fn error_line(error: &str) -> Option<Div> {
    (!error.is_empty()).then(|| text(error.to_owned(), 12., 0xf0a0a0))
}

fn read(input: &Entity<InputState>, cx: &App) -> String {
    input.read(cx).value().to_string()
}

impl Dashboard {
    fn show(&mut self, kind: Kind, cx: &mut Context<Self>) {
        self.next_modal += 1;
        self.modal = Some(Modal {
            serial: self.next_modal,
            kind,
            error: String::new(),
        });
        self.menu = None;
        cx.notify();
    }

    /// Moves the keyboard into a newly opened dialog, so typing or pasting a
    /// secret cannot land in the field behind it.
    pub(super) fn focus_modal(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let Some(modal) = &self.modal else {
            return;
        };
        if modal.serial == self.focused_modal {
            return;
        }
        self.focused_modal = modal.serial;
        let input = match &modal.kind {
            Kind::Cookie(input)
            | Kind::NewGroup(input)
            | Kind::ManageGroup(_, input)
            | Kind::Import(input)
            | Kind::AddPlace(input) => Some(input.clone()),
            Kind::Export(fields) | Kind::BackupSetup(fields) => Some(fields.first()),
            _ => None,
        };
        match input {
            Some(input) => input.update(cx, |state, cx| state.focus(w, cx)),
            None => w.blur(cx),
        }
    }

    fn dismiss(&mut self, cx: &mut Context<Self>) {
        self.modal = None;
        self.menu = None;
        cx.notify();
    }

    fn fail(&mut self, message: impl Into<String>, cx: &mut Context<Self>) {
        if let Some(modal) = &mut self.modal {
            modal.error = message.into();
        }
        cx.notify();
    }

    /// Sends a dialog's action. The reply closes or annotates that dialog only:
    /// if it was dismissed meanwhile, a failure becomes a toast.
    fn submit(
        &mut self,
        action: &'static str,
        payload: Value,
        success: &'static str,
        cx: &mut Context<Self>,
    ) {
        let Some(serial) = self.modal.as_ref().map(|m| m.serial) else {
            return;
        };
        self.fail("", cx);
        self.request(action, payload, cx, move |this, result, cx| {
            let same = this.modal.as_ref().is_some_and(|m| m.serial == serial);
            match result {
                Ok(_) => {
                    if same {
                        this.dismiss(cx);
                    }
                    if !success.is_empty() {
                        this.say(success, cx);
                    }
                }
                Err(message) if same => this.fail(message, cx),
                Err(message) => this.say(message, cx),
            }
        });
    }

    fn actions(&self, label: &'static str, tone: Tone, act: Act, cx: &mut Context<Self>) -> Div {
        let cancel = kit::button("modal-cancel", "Cancel", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx)));
        let confirm = kit::button("modal-confirm", label, None, tone)
            .h(px(32.))
            .on_click(cx.listener(move |this, _, _, cx| act(this, cx)));
        row().justify_end().gap(px(8.)).child(cancel).child(confirm)
    }

    fn modal_content(&self, kind: &Kind, cx: &mut Context<Self>) -> (&'static str, Div) {
        match kind {
            Kind::Add => ("Add a Roblox account", self.add_body(cx)),
            Kind::Cookie(input) => ("Add a session cookie", self.cookie_body(input, cx)),
            Kind::Edit(draft) => ("Account options", self.edit_body(draft, cx)),
            Kind::Failure(id) => ("Account action failed", self.failure_body(*id, cx)),
            Kind::Tools(draft) => ("Account tools", self.tools_body(draft, cx)),
            Kind::Remove(ids) => ("Remove selected accounts?", self.remove_body(ids, cx)),
            Kind::NewGroup(name) => ("Create group", self.new_group_body(name, cx)),
            Kind::ManageGroup(_, name) => ("Manage group", self.manage_body(name, cx)),
            Kind::DeleteGroup(name) => ("Delete group?", self.delete_group_body(name, cx)),
            Kind::Import(password) => ("Import accounts", self.import_body(password, cx)),
            Kind::Export(fields) => ("Export accounts", self.export_body(fields, cx)),
            Kind::BackupSetup(fields) => ("Daily encrypted backups", self.backup_body(fields, cx)),
            Kind::RotateToken => ("Regenerate API token", self.rotate_body(cx)),
            Kind::AddPlace(input) => ("Add an experience", self.add_place_body(input, cx)),
            Kind::Servers(servers) => ("Public servers", self.servers_body(servers, cx)),
        }
    }

    pub(super) fn modal_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let modal = self.modal.as_ref()?;
        let (title, body) = self.modal_content(&modal.kind, cx);
        let close = icon_button("modal-close", icon("close", 14., INK))
            .on_click(cx.listener(|this, _, _, cx| this.dismiss(cx)));
        let head = row()
            .h(px(57.))
            .flex_shrink_0()
            .px(px(18.))
            .justify_between()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(strong(title, 14., INK))
            .child(close);
        let content = col()
            .id("modal-body")
            .min_h_0()
            .overflow_y_scroll()
            .p(px(18.))
            .gap(px(12.))
            .child(body)
            .children(error_line(&modal.error));
        let card = col()
            .w(px(470.))
            .max_h(relative(0.92))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .child(head)
            .child(content);
        // Starts below the header, so the window can still be moved or closed.
        let backdrop = row().absolute().inset_0().top(px(54.)).justify_center();
        Some(backdrop.bg(rgba(0x00000066)).occlude().child(card))
    }
}
