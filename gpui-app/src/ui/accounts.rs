//! Accounts page: launch sidebar, group list and the account table.
use super::*;
use crate::{models::Account, store::Sort};
use std::{ops::Range, rc::Rc};

const MODES: [&str; 3] = ["Public experience", "Private server", "Follow a user"];
const SORTS: [&str; 3] = [
    Sort::Name.label(),
    Sort::Recent.label(),
    Sort::Robux.label(),
];

fn cell(width: f32) -> Div {
    row()
        .w(px(width))
        .h_full()
        .flex_shrink_0()
        .px(px(8.))
        .border_r_1()
        .border_color(rgb(LINE))
}

fn name_cell() -> Div {
    row()
        .flex_1()
        .min_w_0()
        .h_full()
        .px(px(8.))
        .border_r_1()
        .border_color(rgb(LINE))
}

fn check_cell() -> Div {
    cell(32.).px_0().justify_center()
}

fn last_used(a: &Account) -> String {
    let Some(at) = a.last_use else {
        return "Never".into();
    };
    let minutes = (chrono::Utc::now() - at).num_minutes().max(0);
    match minutes {
        0 => "Just now".into(),
        1..60 => format!("{minutes}m ago"),
        60..1440 => format!("{}h ago", minutes / 60),
        _ => format!("{}d ago", minutes / 1440),
    }
}

impl Dashboard {
    pub(super) fn display_name(&self, a: &Account) -> String {
        if self.store.data().settings.hide_usernames {
            let id = a.user_id.to_string();
            format!("Account {}", &id[id.len().saturating_sub(4)..])
        } else if a.display_name.is_empty() {
            a.username.clone()
        } else {
            a.display_name.clone()
        }
    }

    pub(super) fn handle(&self, a: &Account) -> String {
        if self.store.data().settings.hide_usernames {
            "Username hidden".into()
        } else {
            format!("@{}", a.username)
        }
    }

    pub(super) fn accounts_page(&self, cx: &mut Context<Self>) -> Div {
        row()
            .flex_1()
            .min_h_0()
            .items_stretch()
            .child(self.sidebar(cx))
            .child(self.accounts_panel(cx))
    }

    fn sidebar(&self, cx: &mut Context<Self>) -> Div {
        let scroll = col()
            .id("sidebar-scroll")
            .flex_1()
            .min_h_0()
            .overflow_y_scroll()
            .p(px(16.))
            .child(self.launch_controls(cx))
            .child(div().mt(px(20.)).h(px(1.)).flex_shrink_0().bg(rgb(BORDER)))
            .child(self.groups_section(cx));
        let caption = row()
            .h(px(42.))
            .flex_shrink_0()
            .px(px(16.))
            .gap(px(6.))
            .border_t_1()
            .border_color(rgb(BORDER))
            .child(icon("shield", 13., SUBTLE))
            .child(text("Encrypted on this Windows account", 12., SUBTLE));
        col()
            .w(px(270.))
            .flex_shrink_0()
            .border_r_1()
            .border_color(rgb(BORDER))
            .child(scroll)
            .child(caption)
    }

    fn launch_controls(&self, cx: &mut Context<Self>) -> Div {
        let count = self.store.selected.len();
        let label = if count > 0 {
            format!("Launch ({count})")
        } else {
            "Launch".into()
        };
        let note = match count {
            0 => "Select accounts in the table.".to_owned(),
            1 => "1 account selected".to_owned(),
            n => format!("{n} accounts selected"),
        };
        let delay = self.store.data().settings.launch_delay;
        col()
            .flex_shrink_0()
            .child(strong("Launch", 13., 0xd7d9de))
            .child(div().h(px(20.)))
            .child(self.launch_fields(cx))
            .child(
                button("launch", label, Some("play"), Tone::Primary(self.accent()))
                    .h(px(36.))
                    .mt(px(8.))
                    .on_click(self.unavailable(cx)),
            )
            .child(text(format!("{note} · {delay}s delay"), 12., MUTED).mt(px(9.)))
    }

    fn launch_fields(&self, cx: &mut Context<Self>) -> Div {
        let pick: Pick = |this, i| this.launch_mode = i;
        let mode = self.select_box(Menu::LaunchMode, &MODES, self.launch_mode, 32., pick, cx);
        let (target, job) = match self.launch_mode {
            1 => ("Place ID", "Private server link or code"),
            2 => ("User ID to follow", "Server / job ID"),
            _ => ("Place ID", "Server / job ID"),
        };
        let need = if self.launch_mode == 1 {
            "required"
        } else {
            "optional"
        };
        let job_label = row()
            .justify_between()
            .child(text(job, 12., MUTED))
            .child(text(need, 12., MUTED));
        let job_field = col()
            .gap(px(5.))
            .child(job_label)
            .child(input(&self.inputs.job, 32.));
        col()
            .gap(px(16.))
            .child(field(target, input(&self.inputs.place, 32.)))
            .child(job_field)
            .child(field("Launch mode", mode))
    }

    fn groups_section(&self, cx: &mut Context<Self>) -> Div {
        let names = crate::groups::names(self.store.data());
        let all = if names.is_empty() {
            "No group"
        } else {
            "All accounts"
        };
        let title = row()
            .justify_between()
            .h(px(28.))
            .child(strong("Groups", 13., 0xd7d9de))
            .child(
                icon_button("new-group", icon("plus", 15., MUTED))
                    .on_click(cx.listener(|this, _, w, cx| this.open_new_group(w, cx))),
            );
        let mut list =
            col()
                .mt(px(9.))
                .gap(px(2.))
                .child(self.group_row(0, String::new(), all.into(), cx));
        for (i, name) in names.into_iter().enumerate() {
            list = list.child(self.group_row(i + 1, name.clone(), name, cx));
        }
        col()
            .flex_shrink_0()
            .pt(px(14.))
            .child(title)
            .child(list)
            .child(self.stats())
    }

    fn group_row(
        &self,
        index: usize,
        value: String,
        label: String,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let accent = self.accent();
        let active = self.store.group == value;
        let accounts = &self.store.data().accounts;
        let count = accounts
            .iter()
            .filter(|a| value.is_empty() || a.group == value)
            .count();
        let ink = if active { 0xdce7f7 } else { MUTED };
        row()
            .id(("group", index))
            .h(px(28.))
            .px(px(7.))
            .gap(px(8.))
            .rounded(px(4.))
            .border_1()
            .border_color(rgb(if active { accent.tint_edge } else { BG }))
            .bg(rgb(if active { accent.tint } else { BG }))
            .cursor_pointer()
            .child(dot(if active { accent.fill } else { SUBTLE }))
            .child(text(label, 12., ink).flex_1().min_w_0().truncate())
            .child(text(count.to_string(), 12., ink))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.store.group = value.clone();
                cx.notify();
            }))
    }

    fn stats(&self) -> Div {
        let count = self.store.data().accounts.len().to_string();
        row()
            .mt(px(10.))
            .gap(px(5.))
            .child(strong(count, 12., INK))
            .child(text("accounts", 12., MUTED))
            .child(strong("0", 12., INK).ml(px(11.)))
            .child(text("online", 12., MUTED))
    }

    fn accounts_panel(&self, cx: &mut Context<Self>) -> Div {
        let ids = Rc::new(self.store.visible(&self.inputs.search.read(cx).value()));
        let body = if ids.is_empty() {
            self.empty_table().into_any_element()
        } else {
            self.table_rows(ids.clone(), cx).into_any_element()
        };
        let table = col()
            .flex_1()
            .min_h_0()
            .border_l_1()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(self.table_head(ids.clone(), cx))
            .child(body);
        col()
            .flex_1()
            .min_w_0()
            .px(px(18.))
            .child(self.panel_heading(ids.len(), cx))
            .child(self.table_tools(cx))
            .child(table)
            .child(self.table_bottom(ids.len(), cx))
    }

    fn panel_heading(&self, shown: usize, cx: &mut Context<Self>) -> Div {
        let title = if self.store.group.is_empty() {
            "Accounts".to_owned()
        } else {
            self.store.group.clone()
        };
        let total = self.store.data().accounts.len();
        let summary = format!("{shown} shown of {total}, 0 online");
        let add = button(
            "add",
            "Add account",
            Some("plus"),
            Tone::Primary(self.accent()),
        )
        .on_click(cx.listener(|this, _, _, cx| this.open_add(cx)));
        let import = button("import", "Import accounts", Some("download"), Tone::Plain)
            .on_click(self.unavailable(cx));
        let export = button("export", "Export accounts", Some("download"), Tone::Plain)
            .on_click(self.unavailable(cx));
        let titles = col()
            .flex_1()
            .min_w_0()
            .gap(px(2.))
            .child(strong(title, 14., INK).truncate())
            .child(text(summary, 12., MUTED).truncate());
        row()
            .h(px(60.))
            .flex_shrink_0()
            .gap(px(8.))
            .child(titles)
            .child(add)
            .child(import)
            .child(export)
    }

    fn table_tools(&self, cx: &mut Context<Self>) -> Div {
        let pick: Pick = |this, i| this.store.sort = Sort::ALL[i];
        let current = Sort::ALL.iter().position(|s| *s == self.store.sort);
        let sort = self.select_box(Menu::Sort, &SORTS, current.unwrap_or(0), 30., pick, cx);
        let check = button("check", "Check statuses", Some("refresh"), Tone::Plain)
            .on_click(self.unavailable(cx));
        let expired = button("expired", "Refresh expired", Some("refresh"), Tone::Plain)
            .on_click(self.unavailable(cx));
        row()
            .h(px(42.))
            .pb(px(12.))
            .flex_shrink_0()
            .gap(px(8.))
            .child(icon("search", 14., SUBTLE))
            .child(input(&self.inputs.search, 30.).w(px(280.)).flex_shrink(1.))
            .child(div().ml(px(4.)).w(px(110.)).flex_shrink_0().child(sort))
            .child(div().flex_1())
            .child(check)
            .child(expired)
    }

    fn table_head(&self, ids: Rc<Vec<Uuid>>, cx: &mut Context<Self>) -> Div {
        let all = !ids.is_empty() && ids.iter().all(|id| self.store.selected.contains(id));
        let head = |label: &'static str| text(label, 12., HEAD_INK).font_weight(FontWeight::MEDIUM);
        let select_all = check_cell()
            .id("select-all")
            .cursor_pointer()
            .child(checkbox(all, self.accent()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.store.toggle_all(&ids);
                cx.notify();
            }));
        row()
            .h(px(41.))
            .flex_shrink_0()
            .bg(rgb(HEAD))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(select_all)
            .child(name_cell().child(head("Account")))
            .child(cell(137.).child(head("Status")))
            .child(cell(129.).child(head("Group")))
            .child(cell(88.).justify_end().child(head("Robux")))
            .child(cell(129.).child(head("Last used")))
            .child(cell(32.))
    }

    fn table_rows(&self, ids: Rc<Vec<Uuid>>, cx: &mut Context<Self>) -> impl IntoElement {
        let count = ids.len();
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            ids[range]
                .iter()
                .filter_map(|id| this.store.account(*id).map(|a| this.account_row(a, cx)))
                .collect::<Vec<_>>()
        });
        uniform_list("accounts", count, rows).w_full().flex_1()
    }

    fn identity(&self, a: &Account, cx: &mut Context<Self>) -> Div {
        let id = a.id;
        let name = self.display_name(a);
        let title = row()
            .id(SharedString::from(format!("name-{id}")))
            .gap(px(6.))
            .cursor_pointer()
            .child(text(name.clone(), 12., INK).truncate())
            .when(!a.alias.is_empty(), |el| {
                el.child(text(a.alias.clone(), 11., self.accent().fill).truncate())
            })
            .on_click(cx.listener(move |this, _, w, cx| this.open_edit(id, w, cx)));
        let lines = col()
            .flex_1()
            .min_w_0()
            .child(title)
            .child(text(self.handle(a), 12., SUBTLE).truncate());
        name_cell().gap(px(8.)).child(avatar(&name)).child(lines)
    }

    fn row_check(&self, id: Uuid, cx: &mut Context<Self>) -> Stateful<Div> {
        check_cell()
            .id(SharedString::from(format!("check-{id}")))
            .cursor_pointer()
            .child(checkbox(self.store.selected.contains(&id), self.accent()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.store.toggle(id);
                cx.notify();
            }))
    }

    fn account_row(&self, a: &Account, cx: &mut Context<Self>) -> Div {
        let id = a.id;
        let group = if a.group.is_empty() {
            "No group".to_owned()
        } else {
            a.group.clone()
        };
        let robux = a.rt.robux.map_or("—".to_owned(), |n| n.to_string());
        let more_id = SharedString::from(format!("more-{id}"));
        let more = icon_button(more_id, text("···", 16., MUTED))
            .on_click(cx.listener(move |this, _, w, cx| this.open_edit(id, w, cx)));
        let status =
            row()
                .gap(px(6.))
                .child(dot(0x68707d))
                .child(text(a.rt.status.clone(), 12., SUBTLE));
        let selected = self.store.selected.contains(&id);
        row()
            .w_full()
            .h(px(43.))
            .border_b_1()
            .border_color(rgb(LINE))
            .when(selected, |el| el.bg(rgb(self.accent().row)))
            .hover(|s| s.bg(rgb(0x212429)))
            .child(self.row_check(id, cx))
            .child(self.identity(a, cx))
            .child(cell(137.).child(status))
            .child(cell(129.).child(text(group, 12., MUTED).truncate()))
            .child(cell(88.).justify_end().child(text(robux, 12., 0xcbd0d8)))
            .child(cell(129.).child(text(last_used(a), 12., SUBTLE)))
            .child(cell(32.).px_0().justify_center().child(more))
    }

    fn empty_table(&self) -> Div {
        let (title, hint) = if self.store.data().accounts.is_empty() {
            (
                "No accounts added",
                "Add an account or import an existing account file.",
            )
        } else {
            ("No matching accounts", "Try another search or group.")
        };
        col()
            .flex_1()
            .items_center()
            .pt(px(70.))
            .gap(px(10.))
            .child(icon("users", 26., SUBTLE))
            .child(strong(title, 14., INK))
            .child(text(hint, 12., MUTED))
    }

    fn single_actions(&self, id: Uuid, cx: &mut Context<Self>) -> [Stateful<Div>; 2] {
        [
            button("edit-selected", "Edit account", None, Tone::Plain)
                .on_click(cx.listener(move |this, _, w, cx| this.open_edit(id, w, cx))),
            button(
                "browser-selected",
                "Open browser",
                Some("globe"),
                Tone::Plain,
            )
            .on_click(cx.listener(move |this, _, _, cx| this.open_browser(id, cx))),
        ]
    }

    fn table_bottom(&self, shown: usize, cx: &mut Context<Self>) -> Div {
        let count = self.store.selected.len();
        let label = match (count, shown) {
            (0, 1) => "1 account".to_owned(),
            (0, n) => format!("{n} accounts"),
            (n, _) => format!("{n} selected"),
        };
        let mut bar = row()
            .h(px(42.))
            .flex_shrink_0()
            .gap(px(7.))
            .child(text(label, 12., MUTED))
            .child(div().flex_1());
        if let (1, Some(id)) = (count, self.store.selected.iter().next()) {
            bar = bar.children(self.single_actions(*id, cx));
        }
        if count == 0 {
            return bar;
        }
        bar.child(
            button("stop", "Stop selected", Some("stop"), Tone::Plain)
                .on_click(self.unavailable(cx)),
        )
        .child(
            button("remove", "Remove from Orbit", None, Tone::Danger)
                .ml(px(16.))
                .on_click(cx.listener(|this, _, _, cx| this.open_remove(cx))),
        )
    }
}
