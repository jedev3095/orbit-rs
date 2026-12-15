//! Places, Account control and Activity pages.
use super::*;
use std::ops::Range;

pub(super) fn heading(eyebrow: &'static str, title: &'static str, sub: &'static str) -> Div {
    col()
        .flex_1()
        .min_w_0()
        .child(text(eyebrow, 12., 0xf2f3f5))
        .child(strong(title, 14., INK))
        .child(text(sub, 12., MUTED).mt(px(5.)))
}

fn empty(glyph: &'static str, title: &'static str, hint: &'static str) -> Div {
    col()
        .items_center()
        .py(px(100.))
        .gap(px(12.))
        .child(icon(glyph, 26., SUBTLE))
        .child(strong(title, 14., INK))
        .child(text(hint, 12., MUTED))
}

pub(super) fn page(id: &'static str) -> Stateful<Div> {
    col()
        .id(id)
        .flex_1()
        .min_h_0()
        .overflow_y_scroll()
        .px(px(28.))
        .py(px(25.))
}

impl Dashboard {
    fn browse_places(&self, cx: &mut Context<Self>) -> Div {
        let tone = Tone::Primary(self.accent());
        let search = button("search-places", "Search", Some("search"), tone)
            .h(px(32.))
            .on_click(self.unavailable(cx));
        let bar = row()
            .mt(px(13.))
            .gap(px(8.))
            .child(icon("search", 14., SUBTLE))
            .child(input(&self.inputs.place_query, 30.).w(px(320.)))
            .child(div().flex_1())
            .child(search);
        let hint = "Search by name. Orbit fills in the place ID for you.";
        col()
            .px(px(18.))
            .py(px(32.))
            .child(strong("Browse Roblox", 14., INK))
            .child(bar)
            .child(text(hint, 12., MUTED).mt(px(18.)))
    }

    pub(super) fn places_page(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let add = button("add-place", "Add by ID", Some("plus"), Tone::Plain)
            .h(px(32.))
            .on_click(self.unavailable(cx));
        let top = heading(
            "YOUR WORKSPACE",
            "Places",
            "Find an experience by name, then choose it for your accounts.",
        );
        page("places")
            .child(row().child(top).child(add))
            .child(self.browse_places(cx))
            .child(strong("Your saved places", 14., INK).mt(px(20.)))
            .child(empty(
                "game",
                "No saved places yet",
                "Search above and save an experience for next time.",
            ))
    }

    fn activity_rows(&self) -> Div {
        col()
            .mt(px(24.))
            .children(self.activity.iter().map(|(time, message)| {
                row()
                    .h(px(42.))
                    .gap(px(14.))
                    .border_b_1()
                    .border_color(rgb(LINE))
                    .child(text(time.clone(), 12., SUBTLE))
                    .child(dot(self.accent().fill))
                    .child(text(message.clone(), 12., INK))
            }))
    }

    pub(super) fn activity_page(&self) -> Stateful<Div> {
        let body = if self.activity.is_empty() {
            empty(
                "wave",
                "A quiet workspace",
                "Account actions will appear here as you use Orbit.",
            )
        } else {
            self.activity_rows()
        };
        page("activity")
            .child(row().child(heading(
                "WORKSPACE HISTORY",
                "Activity",
                "Account actions from the current session.",
            )))
            .child(body)
    }

    pub(super) fn control_page(&self, cx: &mut Context<Self>) -> Div {
        let label = "Local control settings";
        let settings = button("local-settings", label, Some("settings"), Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.go(Page::Settings, cx)));
        let top = heading(
            "YOUR WORKSPACE",
            "Account control",
            "Keep connected clients and running sessions in view.",
        );
        let columns = row()
            .flex_1()
            .min_h_0()
            .mt(px(25.))
            .items_stretch()
            .gap(px(40.))
            .child(self.sessions(cx))
            .child(self.nexus(cx));
        col()
            .flex_1()
            .min_h_0()
            .px(px(28.))
            .pt(px(25.))
            .child(row().child(top).child(settings))
            .child(columns)
    }

    fn sessions(&self, cx: &mut Context<Self>) -> Div {
        let ids: Vec<Uuid> = self.store.data().accounts.iter().map(|a| a.id).collect();
        let count = ids.len();
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            range
                .map(|i| this.session_row(ids[i], cx))
                .collect::<Vec<_>>()
        });
        let head = row()
            .h(px(41.))
            .gap(px(8.))
            .border_b_1()
            .border_color(rgb(BORDER))
            .child(strong("Sessions", 13., INK))
            .child(text(count.to_string(), 12., MUTED))
            .child(div().flex_1())
            .child(text("Nexus and desktop", 12., MUTED));
        col()
            .flex_1()
            .min_w_0()
            .child(head)
            .child(uniform_list("sessions", count, rows).flex_1())
    }

    fn session_check(&self, id: Uuid, cx: &mut Context<Self>) -> Stateful<Div> {
        div()
            .id(SharedString::from(format!("session-check-{id}")))
            .cursor_pointer()
            .child(checkbox(self.store.selected.contains(&id), self.accent()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.store.toggle(id);
                cx.notify();
            }))
    }

    fn session_row(&self, id: Uuid, cx: &mut Context<Self>) -> Div {
        let Some(a) = self.store.account(id) else {
            return div();
        };
        let name = self.display_name(a);
        let edit_id = SharedString::from(format!("session-edit-{id}"));
        let edit = icon_button(edit_id, icon("sliders", 15., MUTED))
            .on_click(cx.listener(move |this, _, w, cx| this.open_edit(id, w, cx)));
        let words = col()
            .flex_1()
            .min_w_0()
            .child(text(name.clone(), 12., INK).truncate())
            .child(text("No connected session", 12., SUBTLE));
        row()
            .w_full()
            .h(px(55.))
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(self.session_check(id, cx))
            .child(avatar(&name))
            .child(words)
            .child(dot(0x68707d))
            .child(text("Offline", 12., SUBTLE))
            .child(edit)
    }

    fn nexus_buttons(&self, cx: &mut Context<Self>) -> Div {
        let tone = Tone::Primary(self.accent());
        let send = button("nexus-send", "Send to selected", Some("arrow"), tone);
        let stop = button("nexus-stop", "Stop selected", Some("stop"), Tone::Plain);
        row()
            .mt(px(4.))
            .gap(px(3.))
            .child(send.h(px(32.)).on_click(self.unavailable(cx)))
            .child(stop.h(px(32.)).on_click(self.unavailable(cx)))
    }

    fn nexus(&self, cx: &mut Context<Self>) -> Div {
        let count = self.store.selected.len();
        let intro = "Send text to selected, authenticated Nexus clients. Orbit does not install a client into Roblox.";
        let relaunch = "Open an account’s options to set its place ID, server, and auto-relaunch delay. Orbit can restore saved window positions for processes it can verify belong to that account.";
        let status = format!("{count} selected · Local controls are off");
        col()
            .flex_1()
            .min_w_0()
            .pr(px(54.))
            .child(strong("Send a Nexus command", 14., INK).mt(px(10.)))
            .child(text(intro, 12., MUTED).mt(px(6.)))
            .child(field("Command", textarea(&self.inputs.command, 84.)).mt(px(18.)))
            .child(self.nexus_buttons(cx))
            .child(text(status, 12., MUTED).mt(px(14.)))
            .child(div().mt(px(30.)).h(px(1.)).bg(rgb(BORDER)))
            .child(strong("Relaunch & window positions", 14., INK).mt(px(19.)))
            .child(text(relaunch, 12., MUTED).mt(px(12.)))
    }
}
