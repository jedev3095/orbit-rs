//! Account control and Activity pages, plus shared page pieces.
use super::*;
use crate::state::Activity;
use std::ops::Range;

pub(super) fn heading(eyebrow: &'static str, title: &'static str, sub: &'static str) -> Div {
    col()
        .flex_1()
        .min_w_0()
        .child(text(eyebrow, 12., 0xf2f3f5))
        .child(strong(title, 14., INK))
        .child(text(sub, 12., MUTED).mt(px(5.)))
}

pub(super) fn empty(glyph: &'static str, title: &'static str, hint: &'static str) -> Div {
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
    /// Applies "Hide usernames" to the `@name` mentions in a log line.
    pub(super) fn masked(&self, message: &str) -> String {
        if !self.data.settings.hide_usernames {
            return message.to_owned();
        }
        let mut parts = message.split('@');
        let mut out = parts.next().unwrap_or_default().to_owned();
        for part in parts {
            let end = part
                .find(|c: char| !(c.is_ascii_alphanumeric() || c == '_'))
                .unwrap_or(part.len());
            let (name, rest) = part.split_at(end);
            let known = self.data.accounts.iter().find(|a| a.username == name);
            out.push_str(&known.map_or_else(|| "a hidden account".into(), |a| self.display_name(a)));
            out.push_str(rest);
        }
        out
    }

    fn activity_row(&self, entry: &Activity) -> Div {
        let time = entry.time.with_timezone(&chrono::Local);
        let marker = if entry.kind == "error" {
            0xe06c75
        } else {
            self.accent().fill
        };
        row()
            .min_h(px(42.))
            .py(px(8.))
            .gap(px(14.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(text(time.format("%H:%M:%S").to_string(), 12., SUBTLE))
            .child(dot(marker))
            .child(text(self.masked(&entry.message), 12., INK).flex_1().min_w_0())
    }

    pub(super) fn activity_page(&self) -> Stateful<Div> {
        let body = if self.data.activity.is_empty() {
            empty(
                "wave",
                "A quiet workspace",
                "Account actions will appear here as you use Orbit.",
            )
        } else {
            let rows = self.data.activity.iter().map(|e| self.activity_row(e));
            col().mt(px(24.)).children(rows.collect::<Vec<_>>())
        };
        let top = heading(
            "WORKSPACE HISTORY",
            "Activity",
            "Account actions from the current session.",
        );
        page("activity").child(row().child(top)).child(body)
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
        let ids: Vec<Uuid> = self.data.accounts.iter().map(|a| a.id).collect();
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
            .child(checkbox(self.view.selected.contains(&id), self.accent()))
            .on_click(cx.listener(move |this, _, _, cx| {
                this.view.toggle(id);
                cx.notify();
            }))
    }

    fn session_row(&self, id: Uuid, cx: &mut Context<Self>) -> Div {
        let Some(a) = self.data.account(id) else {
            return div();
        };
        let (detail, state) = if a.connected {
            ("Nexus connected", "Connected")
        } else if a.running {
            ("Tracked Roblox process", "Running")
        } else {
            ("No connected session", "Offline")
        };
        let color = if a.connected || a.running {
            0x79c99e
        } else {
            0x68707d
        };
        let name = self.display_name(a);
        let edit_id = SharedString::from(format!("session-edit-{id}"));
        let edit = icon_button(edit_id, icon("sliders", 15., MUTED))
            .on_click(cx.listener(move |this, _, w, cx| this.open_edit(id, w, cx)));
        let words = col()
            .flex_1()
            .min_w_0()
            .child(text(name.clone(), 12., INK).truncate())
            .child(text(detail, 12., SUBTLE));
        row()
            .w_full()
            .h(px(55.))
            .gap(px(10.))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(self.session_check(id, cx))
            .child(avatar(&name))
            .child(words)
            .child(dot(color))
            .child(text(state, 12., SUBTLE))
            .child(edit)
    }

    fn nexus_buttons(&self, cx: &mut Context<Self>) -> Div {
        let tone = Tone::Primary(self.accent());
        let send = button("nexus-send", "Send to selected", Some("arrow"), tone);
        let stop = button("nexus-stop", "Stop selected", Some("stop"), Tone::Plain);
        row()
            .mt(px(4.))
            .gap(px(3.))
            .child(
                send.h(px(32.))
                    .on_click(cx.listener(|this, _, _, cx| this.send_nexus(cx))),
            )
            .child(
                stop.h(px(32.))
                    .on_click(cx.listener(|this, _, _, cx| this.stop_selected(cx))),
            )
    }

    fn nexus(&self, cx: &mut Context<Self>) -> Div {
        let count = self.view.selected.len();
        let intro = "Send text to selected, authenticated Nexus clients. Orbit does not install a client into Roblox.";
        let relaunch = "Open an account’s options to set its place ID, server, and auto-relaunch delay. Orbit can restore saved window positions for processes it can verify belong to that account.";
        let server = if self.data.api_running {
            "running"
        } else {
            "off"
        };
        let status = format!("{count} selected · Local controls are {server}");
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
