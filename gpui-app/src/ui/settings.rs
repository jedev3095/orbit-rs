//! Settings page. Controls edit a draft that is written on "Save changes".
use super::{
    pages::{heading, page},
    *,
};

const ACCENTS: [&str; 2] = ["Relay blue", "Soft violet"];

type Flag = fn(&mut Settings) -> &mut bool;

fn section(title: &'static str) -> Div {
    col().child(strong(title, 14., INK))
}

fn divider() -> Div {
    div().my(px(24.)).h(px(1.)).bg(rgb(BORDER))
}

fn note(value: impl Into<SharedString>) -> Div {
    text(value, 12., MUTED)
}

impl Dashboard {
    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let port = self.inputs.port.read(cx).value().trim().parse::<i32>();
        let delay = self.inputs.delay.read(cx).value().trim().parse::<i32>();
        let (Ok(port @ 1024..=65535), Ok(delay @ 1..=60)) = (port, delay) else {
            return self.say(
                "Use a port from 1024 to 65535 and a delay from 1 to 60.",
                cx,
            );
        };
        let mut next = self.draft.clone();
        next.api_port = port;
        next.launch_delay = delay;
        match self.store.save_settings(next.clone()) {
            Ok(()) => {
                self.draft = next;
                self.log("Settings saved.");
                self.say("Settings saved.", cx);
            }
            Err(message) => self.say(message, cx),
        }
    }

    fn check(
        &self,
        title: &'static str,
        hint: &'static str,
        flag: Flag,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let checked = *flag(&mut self.draft.clone());
        let words = col()
            .flex_1()
            .min_w_0()
            .gap(px(3.))
            .child(strong(title, 13., INK))
            .child(note(hint));
        row()
            .id(title)
            .items_start()
            .gap(px(10.))
            .py(px(13.))
            .cursor_pointer()
            .child(checkbox(checked, self.accent()).mt(px(2.)))
            .child(words)
            .on_click(cx.listener(move |this, _, _, cx| {
                let value = flag(&mut this.draft);
                *value = !*value;
                cx.notify();
            }))
    }

    pub(super) fn settings_page(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let tone = Tone::Primary(self.accent());
        let save = button("save-settings", "Save changes", None, tone)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.save_settings(cx)));
        let top = heading(
            "YOUR WORKSPACE",
            "Settings",
            "Configure account sessions, appearance, and local controls.",
        );
        let left = col()
            .flex_1()
            .min_w_0()
            .child(self.session_settings(cx))
            .child(divider())
            .child(self.appearance_settings(cx));
        let right = col()
            .flex_1()
            .min_w_0()
            .child(self.control_settings(cx))
            .child(divider())
            .child(self.vault_settings(cx));
        let columns = row().mt(px(25.)).pr(px(54.)).items_start().gap(px(40.));
        page("settings")
            .child(row().child(top).child(save))
            .child(columns.child(left).child(right))
    }

    fn session_settings(&self, cx: &mut Context<Self>) -> Div {
        section("Session preferences")
            .child(
                note("Control how Orbit launches and organizes your accounts.")
                    .mt(px(5.))
                    .mb(px(10.)),
            )
            .child(self.check(
                "Multiple Roblox instances",
                "Close all Roblox clients before enabling, then keep Orbit open.",
                |s| &mut s.multi_instance,
                cx,
            ))
            .child(self.check(
                "Close previous session",
                "Close an account’s verified process before launching it again.",
                |s| &mut s.close_previous,
                cx,
            ))
            .child(self.check(
                "Remember window positions",
                "Restore the size and position of tracked Roblox windows.",
                |s| &mut s.remember_windows,
                cx,
            ))
            .child(
                field(
                    "Seconds between account launches",
                    input(&self.inputs.delay, 32.),
                )
                .mt(px(8.)),
            )
    }

    fn appearance_settings(&self, cx: &mut Context<Self>) -> Div {
        let current = usize::from(self.draft.accent == "violet");
        let pick: Pick = |this, i| this.draft.accent = ["blue", "violet"][i].into();
        let accent = self.select_box(Menu::Accent, &ACCENTS, current, 32., pick, cx);
        section("Appearance & privacy")
            .child(self.check(
                "Hide usernames",
                "Show account identifiers instead of names in the dashboard.",
                |s| &mut s.hide_usernames,
                cx,
            ))
            .child(field("Accent color", accent).mt(px(8.)).pb(px(70.)))
    }

    fn token_buttons(&self, cx: &mut Context<Self>) -> Div {
        let copy = button(
            "copy-token",
            "Copy access token",
            Some("shield"),
            Tone::Plain,
        );
        let rotate = button("rotate-token", "Regenerate token", None, Tone::Plain);
        row()
            .mt(px(15.))
            .gap(px(8.))
            .child(copy.h(px(32.)).on_click(self.unavailable(cx)))
            .child(rotate.h(px(32.)).on_click(self.unavailable(cx)))
    }

    fn control_settings(&self, cx: &mut Context<Self>) -> Div {
        let intro = "An authenticated API and Nexus WebSocket listener, available only on this PC. Every request requires the access token.";
        let at = format!("Configured at 127.0.0.1:{}", self.draft.api_port);
        section("Local controls")
            .child(note(intro).mt(px(5.)).mb(px(10.)))
            .child(self.check(
                "Enable local control server",
                "Loopback only. No remote network binding.",
                |s| &mut s.api_enabled,
                cx,
            ))
            .child(field("Port", input(&self.inputs.port, 32.)).mt(px(8.)))
            .child(self.token_buttons(cx))
            .child(note(at).mt(px(14.)))
            .child(note("See the included guide for API and Nexus integration.").mt(px(4.)))
    }

    fn vault_action(
        &self,
        label: &'static str,
        glyph: Option<&'static str>,
        cx: &mut Context<Self>,
    ) -> Div {
        let action = button(label, label, glyph, Tone::Plain)
            .h(px(32.))
            .on_click(self.unavailable(cx));
        row().mt(px(14.)).child(action)
    }

    fn vault_settings(&self, cx: &mut Context<Self>) -> Div {
        let move_hint = "Stored using Windows account encryption. Create a password-protected backup to move accounts to another PC.";
        section("Your account vault")
            .child(
                note("Local passwords: 0 saved logins. Encrypted for this Windows user.")
                    .mt(px(16.)),
            )
            .child(self.vault_action("Password manager / CSV import", Some("shield"), cx))
            .child(note("Daily encrypted backups: Off.").mt(px(15.)))
            .child(self.vault_action("Set up daily backups", None, cx))
            .child(note(move_hint).mt(px(8.)))
            .child(self.vault_action("Export backup", Some("download"), cx))
            .child(self.vault_action("Import", Some("plus"), cx))
            .child(
                note("Version 0.1.0 · Windows + GPUI")
                    .mt(px(14.))
                    .pb(px(40.)),
            )
    }
}
