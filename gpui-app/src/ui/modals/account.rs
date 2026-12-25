//! Account options, account tools, failure details and removal.
use super::*;
use std::collections::HashMap;

const MODES: [&str; 3] = ["Public experience", "Private server", "Follow a user"];
const MODE_KEYS: [&str; 3] = ["game", "private", "follow"];
const TOOLS: [&str; 8] = [
    "Read public profile",
    "Read Robux balance",
    "Read blocked users",
    "Change display name",
    "Send friend request",
    "Block user",
    "Unblock user",
    "Authorize quick login code",
];
const TOOL_KEYS: [&str; 8] = [
    "profile",
    "balance",
    "blocked",
    "displayName",
    "friend",
    "block",
    "unblock",
    "quickLogin",
];
const READ_ONLY_TOOLS: usize = 3;

pub(super) struct EditDraft {
    id: Uuid,
    alias: Entity<InputState>,
    group: Entity<InputState>,
    notes: Entity<TextareaState>,
    advanced: bool,
    mode: usize,
    place: Entity<InputState>,
    delay: Entity<InputState>,
    job: Entity<InputState>,
    user: Entity<InputState>,
    fields: Entity<TextareaState>,
    auto: bool,
}

pub(super) struct ToolDraft {
    id: Uuid,
    tool: usize,
    value: Entity<InputState>,
    result: String,
}

fn number_text(n: i64) -> String {
    if n > 0 { n.to_string() } else { String::new() }
}

fn optional_number(input: &Entity<InputState>, cx: &App) -> Result<i64, String> {
    let value = read(input, cx);
    let value = value.trim();
    if value.is_empty() {
        return Ok(0);
    }
    let parsed = value.parse::<i64>().ok().filter(|n| *n >= 0);
    parsed.ok_or_else(|| "IDs and delays must be whole numbers.".into())
}

impl EditDraft {
    fn new(a: &crate::state::Account, w: &mut Window, cx: &mut App) -> Self {
        let fields = serde_json::to_string_pretty(&a.fields).unwrap_or_else(|_| "{}".into());
        let mode = MODE_KEYS.iter().position(|k| *k == a.launch_mode);
        let mut line = |value: String| line_input("", value, w, cx);
        Self {
            id: a.id,
            alias: line(a.alias.clone()),
            group: line(a.group.clone()),
            place: line(number_text(a.place_id)),
            delay: line(a.relaunch_seconds.to_string()),
            job: line(a.job_id.clone()),
            user: line(number_text(a.follow_user_id)),
            notes: cx.new(|cx| TextareaState::new(w, cx).default_value(a.description.clone())),
            fields: cx.new(|cx| TextareaState::new(w, cx).default_value(fields)),
            advanced: false,
            mode: mode.unwrap_or(0),
            auto: a.auto_relaunch,
        }
    }

    fn payload(&self, cx: &App) -> Result<Value, String> {
        let text = self.fields.read(cx).value();
        let text = if text.trim().is_empty() { "{}" } else { &text };
        let fields: HashMap<String, String> = serde_json::from_str(text)
            .map_err(|_| "Custom fields must be a JSON object with text values.")?;
        let follow = MODE_KEYS[self.mode] == "follow";
        Ok(json!({
            "id": self.id,
            "alias": read(&self.alias, cx),
            "group": read(&self.group, cx),
            "description": self.notes.read(cx).value().to_string(),
            "fields": fields,
            "autoRelaunch": self.auto,
            "relaunchSeconds": optional_number(&self.delay, cx)?,
            "launchMode": MODE_KEYS[self.mode],
            "followUserId": if follow { optional_number(&self.user, cx)? } else { 0 },
            "placeId": if follow { 0 } else { optional_number(&self.place, cx)? },
            "jobId": if follow { String::new() } else { read(&self.job, cx) },
        }))
    }
}

impl Dashboard {
    pub(in crate::ui) fn open_edit(&mut self, id: Uuid, w: &mut Window, cx: &mut Context<Self>) {
        let Some(account) = self.data.account(id).cloned() else {
            return;
        };
        let draft = EditDraft::new(&account, w, cx);
        self.show(Kind::Edit(Box::new(draft)), cx);
    }

    pub(in crate::ui) fn open_failure(&mut self, id: Uuid, cx: &mut Context<Self>) {
        self.show(Kind::Failure(id), cx);
    }

    /// The IDs are captured now, so what is removed is what was confirmed.
    pub(in crate::ui) fn open_remove(&mut self, cx: &mut Context<Self>) {
        let ids = self.view.selected_in_order(&self.data);
        self.show(Kind::Remove(ids), cx);
    }

    fn open_tools(&mut self, id: Uuid, w: &mut Window, cx: &mut Context<Self>) {
        let draft = ToolDraft {
            id,
            tool: 0,
            value: line_input("", String::new(), w, cx),
            result: String::new(),
        };
        self.show(Kind::Tools(draft), cx);
    }

    fn save_edit(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Edit(draft),
            ..
        }) = &self.modal
        else {
            return;
        };
        match draft.payload(cx) {
            Ok(payload) => self.submit("editAccount", payload, "Account saved.", cx),
            Err(message) => self.fail(message, cx),
        }
    }

    fn edit_draft(&mut self) -> Option<&mut EditDraft> {
        match &mut self.modal.as_mut()?.kind {
            Kind::Edit(draft) => Some(draft),
            _ => None,
        }
    }

    fn edit_tools(&self, id: Uuid, cx: &mut Context<Self>) -> Div {
        let browser = kit::button("edit-browser", "Open browser", Some("globe"), Tone::Plain)
            .on_click(cx.listener(move |this, _, _, cx| {
                this.dismiss(cx);
                this.account_action("browser", id, cx)
            }));
        let refresh = kit::button(
            "edit-refresh",
            "Refresh sign-in",
            Some("refresh"),
            Tone::Plain,
        )
        .on_click(cx.listener(move |this, _, _, cx| {
            this.dismiss(cx);
            this.account_action("refreshLogin", id, cx)
        }));
        let tools = kit::button("edit-tools", "Tools", Some("sliders"), Tone::Plain)
            .on_click(cx.listener(move |this, _, w, cx| this.open_tools(id, w, cx)));
        let profile = kit::button("edit-profile", "Profile", None, Tone::Plain).on_click(
            cx.listener(move |this, _, _, cx| this.account_action("openProfile", id, cx)),
        );
        row()
            .gap(px(10.))
            .child(browser)
            .child(refresh)
            .child(tools)
            .child(profile)
    }

    fn relaunch_target(&self, draft: &EditDraft) -> Div {
        match MODE_KEYS[draft.mode] {
            "follow" => field("User ID to follow", input(&draft.user, 32.)),
            "private" => field("Private server link or code", input(&draft.job, 32.)),
            _ => field("Relaunch server / job ID", input(&draft.job, 32.)),
        }
    }

    fn relaunch_body(&self, draft: &EditDraft, cx: &mut Context<Self>) -> Div {
        let pick: Pick = |this, i| {
            if let Some(draft) = this.edit_draft() {
                draft.mode = i;
            }
        };
        let mode = self.select_box(Menu::RelaunchMode, &MODES, draft.mode, 32., pick, cx);
        let numbers = row()
            .gap(px(12.))
            .when(MODE_KEYS[draft.mode] != "follow", |el| {
                el.child(field("Relaunch place ID", input(&draft.place, 32.)))
            })
            .child(field("Relaunch delay (seconds)", input(&draft.delay, 32.)));
        let auto = row()
            .id("edit-auto")
            .gap(px(8.))
            .cursor_pointer()
            .child(checkbox(draft.auto, self.accent()))
            .child(text("Auto-relaunch tracked sessions", 12., INK))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(draft) = this.edit_draft() {
                    draft.auto = !draft.auto;
                }
                cx.notify();
            }));
        col()
            .gap(px(12.))
            .child(field("Relaunch mode", mode))
            .child(numbers)
            .child(self.relaunch_target(draft))
            .child(auto)
            .child(field(
                "Custom fields (JSON object)",
                textarea(&draft.fields, 84.),
            ))
    }

    pub(super) fn edit_body(&self, draft: &EditDraft, cx: &mut Context<Self>) -> Div {
        let who = self
            .data
            .account(draft.id)
            .map(|a| format!("{} · {}", self.display_name(a), self.handle(a)));
        let caret = if draft.advanced { "▾" } else { "▸" };
        let advanced = row()
            .id("advanced")
            .pt(px(12.))
            .border_t_1()
            .border_color(rgb(BORDER))
            .cursor_pointer()
            .child(text(
                format!("{caret}  Relaunch and custom fields"),
                12.,
                INK,
            ))
            .on_click(cx.listener(|this, _, _, cx| {
                if let Some(draft) = this.edit_draft() {
                    draft.advanced = !draft.advanced;
                }
                cx.notify();
            }));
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
            .when(draft.advanced, |el| el.child(self.relaunch_body(draft, cx)))
            .child(self.edit_tools(draft.id, cx))
            .child(self.actions("Save account", save, Self::save_edit, cx))
    }

    pub(super) fn failure_body(&self, id: Uuid, cx: &mut Context<Self>) -> Div {
        let Some(a) = self.data.account(id) else {
            return col().child(text("This account no longer exists.", 12., INK));
        };
        let detail = if a.last_error.is_empty() {
            "Open Activity for the error details.".to_owned()
        } else {
            a.last_error.clone()
        };
        let activity = kit::button("view-activity", "View activity", None, Tone::Plain).on_click(
            cx.listener(|this, _, _, cx| {
                this.dismiss(cx);
                this.go(Page::Activity, cx)
            }),
        );
        let mut buttons = row().justify_end().gap(px(8.)).child(activity);
        if a.status == "Needs login" {
            let tone = Tone::Primary(self.accent());
            buttons = buttons.child(
                kit::button("failure-refresh", "Refresh sign-in", Some("refresh"), tone).on_click(
                    cx.listener(move |this, _, _, cx| {
                        this.dismiss(cx);
                        this.account_action("refreshLogin", id, cx)
                    }),
                ),
            );
        }
        col()
            .gap(px(14.))
            .child(text(
                format!("{} · {}", self.display_name(a), self.handle(a)),
                12.,
                INK,
            ))
            .child(text(detail, 12., 0xf0a0a0))
            .child(buttons)
    }

    fn remove_accounts(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Remove(ids),
            ..
        }) = &self.modal
        else {
            return;
        };
        let payload = json!({ "ids": ids });
        self.submit("remove", payload, "Accounts removed from Orbit.", cx);
    }

    pub(super) fn remove_body(&self, ids: &[Uuid], cx: &mut Context<Self>) -> Div {
        let question = format!(
            "Remove {} account(s) from Orbit’s vault, along with their browser profiles? This does not delete your Roblox accounts.",
            ids.len()
        );
        col()
            .gap(px(14.))
            .child(text(question, 12., INK))
            .child(text(self.removal_list(ids, cx), 12., MUTED))
            .child(self.actions("Remove accounts", Tone::Danger, Self::remove_accounts, cx))
    }

    fn removal_list(&self, ids: &[Uuid], cx: &App) -> String {
        const SHOWN: usize = 8;
        let shown = self.view.visible(&self.data, &self.inputs.search.read(cx).value());
        let hidden = ids.iter().filter(|id| !shown.contains(id)).count();
        let names = ids.iter().filter_map(|id| self.data.account(*id));
        let mut list = names
            .take(SHOWN)
            .map(|a| self.display_name(a))
            .collect::<Vec<_>>()
            .join(", ");
        if ids.len() > SHOWN {
            list.push_str(&format!(" and {} more", ids.len() - SHOWN));
        }
        if hidden > 0 {
            list.push_str(&format!(". {hidden} of these are hidden by the current filter."));
        }
        list
    }

    fn run_tool(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Tools(draft),
            serial,
            ..
        }) = &self.modal
        else {
            return;
        };
        let serial = *serial;
        let value = read(&draft.value, cx);
        if draft.tool >= READ_ONLY_TOOLS && value.trim().is_empty() {
            return self.fail("Enter the required value.", cx);
        }
        let payload = json!({ "id": draft.id, "tool": TOOL_KEYS[draft.tool], "value": value });
        self.request("accountTool", payload, cx, move |this, result, cx| {
            let Some(modal) = this.modal.as_mut().filter(|m| m.serial == serial) else {
                if let Err(message) = result {
                    this.say(message, cx);
                }
                return;
            };
            match (result, &mut modal.kind) {
                (Ok(value), Kind::Tools(draft)) => {
                    draft.result = serde_json::to_string_pretty(&value).unwrap_or_default();
                    modal.error.clear();
                }
                (Err(message), _) => modal.error = message,
                _ => {}
            }
            cx.notify();
        });
    }

    pub(super) fn tools_body(&self, draft: &ToolDraft, cx: &mut Context<Self>) -> Div {
        let pick: Pick = |this, i| {
            if let Some(Modal {
                kind: Kind::Tools(draft),
                ..
            }) = &mut this.modal
            {
                draft.tool = i;
                draft.result.clear();
            }
        };
        let tool = self.select_box(Menu::Tool, &TOOLS, draft.tool, 32., pick, cx);
        let name = self.data.account(draft.id).map(|a| self.display_name(a));
        let intro = format!(
            "Actions run on {}. Roblox may require additional verification or reject unsupported operations.",
            name.unwrap_or_else(|| "this account".into())
        );
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(field("Action", tool))
            .child(field("Value / user ID / code", input(&draft.value, 32.)))
            .when(!draft.result.is_empty(), |el| {
                el.child(text(draft.result.clone(), 11., INK).font_family("Consolas"))
            })
            .child(self.actions(
                "Run action",
                Tone::Primary(self.accent()),
                Self::run_tool,
                cx,
            ))
    }
}
