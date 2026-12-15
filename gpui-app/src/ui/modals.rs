//! Dialogs. An open dialog owns its drafts and the ID it is editing, so
//! searching, sorting or selecting can't overwrite what is being typed.
use super::*;
use crate::{kit, store::AccountEdit};

pub(super) enum Modal {
    Add,
    Edit(EditDraft),
    NewGroup(NameDraft),
    ManageGroup(String, NameDraft),
    Remove(String),
}

pub(super) struct EditDraft {
    id: Uuid,
    alias: Entity<InputState>,
    group: Entity<InputState>,
    notes: Entity<TextareaState>,
    error: String,
}

pub(super) struct NameDraft {
    name: Entity<InputState>,
    error: String,
}

impl NameDraft {
    fn new(value: String, w: &mut Window, cx: &mut App) -> Self {
        Self {
            name: line_input("", value, w, cx),
            error: String::new(),
        }
    }
}

type Act = fn(&mut Dashboard, &mut Context<Dashboard>);

fn error_line(error: &str) -> Option<Div> {
    (!error.is_empty()).then(|| text(error.to_owned(), 12., 0xf0a0a0))
}

impl Dashboard {
    fn show(&mut self, modal: Option<Modal>, cx: &mut Context<Self>) {
        self.modal = modal;
        self.menu = None;
        cx.notify();
    }

    pub(super) fn open_add(&mut self, cx: &mut Context<Self>) {
        self.show(Some(Modal::Add), cx);
    }

    pub(super) fn open_remove(&mut self, cx: &mut Context<Self>) {
        self.show(Some(Modal::Remove(String::new())), cx);
    }

    pub(super) fn open_new_group(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        let draft = NameDraft::new(String::new(), w, cx);
        self.show(Some(Modal::NewGroup(draft)), cx);
    }

    fn open_manage_group(&mut self, group: String, w: &mut Window, cx: &mut Context<Self>) {
        let draft = NameDraft::new(group.clone(), w, cx);
        self.show(Some(Modal::ManageGroup(group, draft)), cx);
    }

    pub(super) fn open_edit(&mut self, id: Uuid, w: &mut Window, cx: &mut Context<Self>) {
        let Some(a) = self.store.account(id).cloned() else {
            return;
        };
        let notes = cx.new(|cx| TextareaState::new(w, cx).default_value(a.description));
        let draft = EditDraft {
            id,
            alias: line_input("", a.alias, w, cx),
            group: line_input("", a.group, w, cx),
            notes,
            error: String::new(),
        };
        self.show(Some(Modal::Edit(draft)), cx);
    }

    fn finish(&mut self, result: Result<String, String>, cx: &mut Context<Self>) {
        match result {
            Ok(message) => {
                self.log(message.clone());
                self.show(None, cx);
                self.say(message, cx);
            }
            Err(message) => self.modal_error(message, cx),
        }
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::Edit(draft)) = &self.modal else {
            return;
        };
        let edit = AccountEdit {
            alias: draft.alias.read(cx).value().to_string(),
            group: draft.group.read(cx).value().to_string(),
            description: draft.notes.read(cx).value().to_string(),
        };
        let result = self.store.save_account(draft.id, edit);
        self.finish(result.map(|_| "Account saved.".into()), cx);
    }

    fn create_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::NewGroup(draft)) = &self.modal else {
            return;
        };
        let name = draft.name.read(cx).value().to_string();
        let result = self.store.create_group(&name);
        self.finish(
            result.map(|_| format!("Created group {}.", name.trim())),
            cx,
        );
    }

    fn rename_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::ManageGroup(old, draft)) = &self.modal else {
            return;
        };
        let (old, name) = (old.clone(), draft.name.read(cx).value().to_string());
        let result = self.store.rename_group(&old, &name);
        self.finish(result.map(|_| format!("Saved group {}.", name.trim())), cx);
    }

    fn delete_group(&mut self, cx: &mut Context<Self>) {
        let Some(Modal::ManageGroup(old, _)) = &self.modal else {
            return;
        };
        let old = old.clone();
        let result = self.store.remove_group(&old);
        self.finish(result.map(|_| format!("Deleted group {old}.")), cx);
    }

    fn remove_accounts(&mut self, cx: &mut Context<Self>) {
        let result = self.store.remove_selected();
        self.finish(
            result.map(|n| format!("Removed {n} sample account(s).")),
            cx,
        );
    }

    fn modal_error(&mut self, message: String, cx: &mut Context<Self>) {
        match &mut self.modal {
            Some(Modal::Edit(draft)) => draft.error = message,
            Some(Modal::NewGroup(draft) | Modal::ManageGroup(_, draft)) => draft.error = message,
            Some(Modal::Remove(error)) => *error = message,
            Some(Modal::Add) | None => {}
        }
        cx.notify();
    }

    fn actions(&self, label: &'static str, tone: Tone, act: Act, cx: &mut Context<Self>) -> Div {
        let cancel = kit::button("modal-cancel", "Cancel", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.show(None, cx)));
        let confirm = kit::button("modal-confirm", label, None, tone)
            .h(px(32.))
            .on_click(cx.listener(move |this, _, _, cx| act(this, cx)));
        row().justify_end().gap(px(8.)).child(cancel).child(confirm)
    }

    pub(super) fn modal_view(&self, cx: &mut Context<Self>) -> Option<Div> {
        let (title, body) = match self.modal.as_ref()? {
            Modal::Add => ("Add a Roblox account", self.add_body(cx)),
            Modal::Edit(draft) => ("Account options", self.edit_body(draft, cx)),
            Modal::NewGroup(draft) => ("Create group", self.new_group_body(draft, cx)),
            Modal::ManageGroup(_, draft) => ("Manage group", self.manage_body(draft, cx)),
            Modal::Remove(error) => ("Remove from Orbit", self.remove_body(error, cx)),
        };
        let close = icon_button("modal-close", icon("close", 14., INK))
            .on_click(cx.listener(|this, _, _, cx| this.show(None, cx)));
        let head = row()
            .h(px(57.))
            .px(px(18.))
            .justify_between()
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(strong(title, 14., INK))
            .child(close);
        let card = col()
            .w(px(470.))
            .rounded(px(8.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(SURFACE))
            .child(head)
            .child(body.p(px(18.)));
        let backdrop = row().absolute().inset_0().justify_center();
        Some(backdrop.bg(rgba(0x00000066)).occlude().child(card))
    }

    fn choice(
        &self,
        glyph: &'static str,
        title: &'static str,
        hint: &'static str,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let words = col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(strong(title, 12., INK))
            .child(text(hint, 12., MUTED));
        row()
            .id(title)
            .h(px(65.))
            .px(px(12.))
            .gap(px(12.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(EDGE))
            .bg(rgb(CONTROL))
            .cursor_pointer()
            .hover(|s| s.opacity(0.88))
            .child(icon(glyph, 14., INK))
            .child(words)
            .child(icon("arrow", 14., INK))
            .on_click(cx.listener(|this, _, _, cx| {
                this.show(None, cx);
                this.say(NOT_YET, cx);
            }))
    }

    fn add_body(&self, cx: &mut Context<Self>) -> Div {
        const CHOICES: [(&str, &str, &str); 4] = [
            (
                "shield",
                "Saved local login",
                "Use an encrypted password stored on this PC, or import a CSV",
            ),
            (
                "globe",
                "Default browser tab",
                "Use your usual browser, then approve Orbit’s Quick Login code",
            ),
            (
                "globe",
                "Orbit browser window",
                "Sign in in a separate window, then choose Use this account",
            ),
            (
                "shield",
                "Add a session cookie",
                "Use a session token you already have",
            ),
        ];
        let choices = CHOICES.map(|(glyph, title, hint)| self.choice(glyph, title, hint, cx));
        col()
            .gap(px(10.))
            .child(text("Choose where to sign in.", 12., INK).mb(px(5.)))
            .children(choices)
            .child(div().h(px(6.)))
    }

    fn edit_tools(&self, id: Uuid, cx: &mut Context<Self>) -> Div {
        let browser = kit::button("edit-browser", "Open browser", Some("globe"), Tone::Plain)
            .on_click(cx.listener(move |this, _, _, cx| this.open_browser(id, cx)));
        let refresh = kit::button(
            "edit-refresh",
            "Refresh sign-in",
            Some("refresh"),
            Tone::Plain,
        )
        .on_click(self.unavailable(cx));
        let tools = kit::button("edit-tools", "Tools", Some("sliders"), Tone::Plain)
            .on_click(self.unavailable(cx));
        let profile = kit::button("edit-profile", "Profile", None, Tone::Plain)
            .on_click(self.unavailable(cx));
        row()
            .gap(px(10.))
            .child(browser)
            .child(refresh)
            .child(tools)
            .child(profile)
    }

    fn edit_body(&self, draft: &EditDraft, cx: &mut Context<Self>) -> Div {
        let who = self
            .store
            .account(draft.id)
            .map(|a| format!("{} · {}", self.display_name(a), self.handle(a)));
        let advanced = row()
            .id("advanced")
            .pt(px(12.))
            .border_t_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .child(text("▸  Relaunch and custom fields", 12., INK))
            .on_click(self.unavailable(cx));
        let names = row()
            .gap(px(12.))
            .child(field("Alias", input(&draft.alias, 32.)))
            .child(field("Group", input(&draft.group, 32.)));
        let save = Tone::Primary(self.accent());
        col()
            .gap(px(15.))
            .child(text(who.unwrap_or_default(), 12., INK))
            .child(names)
            .child(field("Notes", textarea(&draft.notes, 84.)))
            .child(advanced)
            .child(self.edit_tools(draft.id, cx))
            .children(error_line(&draft.error))
            .child(self.actions("Save account", save, Self::save_edit, cx))
    }

    fn group_list(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let existing = crate::groups::names(self.store.data()).into_iter();
        let rows = existing.enumerate().map(|(i, name)| {
            let target = name.clone();
            let manage = kit::button(("manage", i), "Manage", None, Tone::Plain).on_click(
                cx.listener(move |this, _, w, cx| this.open_manage_group(target.clone(), w, cx)),
            );
            row()
                .justify_between()
                .child(text(name, 12., INK))
                .child(manage)
        });
        col()
            .id("group-list")
            .max_h(px(230.))
            .overflow_y_scroll()
            .gap(px(8.))
            .children(rows.collect::<Vec<_>>())
    }

    fn new_group_body(&self, draft: &NameDraft, cx: &mut Context<Self>) -> Div {
        let hint = "Groups can be empty. Set an account’s group in its account options.";
        let save = Tone::Primary(self.accent());
        col()
            .gap(px(14.))
            .child(self.group_list(cx))
            .child(field("Group name", input(&draft.name, 34.)))
            .child(text(hint, 12., MUTED))
            .children(error_line(&draft.error))
            .child(self.actions("Create group", save, Self::create_group, cx))
    }

    fn manage_body(&self, draft: &NameDraft, cx: &mut Context<Self>) -> Div {
        let hint = "Deleting a group keeps its accounts and leaves them ungrouped.";
        let delete = kit::button("delete-group", "Delete group", None, Tone::Danger)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.delete_group(cx)));
        let save = Tone::Primary(self.accent());
        let buttons = row().justify_between().child(delete).child(self.actions(
            "Save group",
            save,
            Self::rename_group,
            cx,
        ));
        col()
            .gap(px(14.))
            .child(field("Group name", input(&draft.name, 34.)))
            .child(text(hint, 12., MUTED))
            .children(error_line(&draft.error))
            .child(buttons)
    }

    fn remove_body(&self, error: &str, cx: &mut Context<Self>) -> Div {
        let count = self.store.selected.len();
        let question =
            format!("Remove {count} selected account(s) from the preview’s sample vault?");
        col()
            .gap(px(14.))
            .child(text(question, 12., INK))
            .children(error_line(error))
            .child(self.actions("Remove", Tone::Danger, Self::remove_accounts, cx))
    }
}
