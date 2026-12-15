//! Settings page. Controls edit a draft that is sent on "Save changes";
//! background snapshots don't overwrite a draft that has been touched.
use super::{
    pages::{heading, page},
    *,
};
use crate::state;

const ACCENTS: [&str; 2] = ["Relay blue", "Soft violet"];

type Flag = fn(&mut state::Settings) -> &mut bool;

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
    pub(super) fn settings_inputs_edited(&self, cx: &App) -> bool {
        let saved = &self.data.settings;
        let port = self.inputs.port.read(cx).value();
        let delay = self.inputs.delay.read(cx).value();
        let empty = port.is_empty() && delay.is_empty();
        !empty && (*port != saved.api_port.to_string() || *delay != saved.launch_delay.to_string())
    }

    pub(super) fn reset_settings_draft(&mut self, w: &mut Window, cx: &mut Context<Self>) {
        self.draft = self.data.settings.clone();
        set_text(&self.inputs.port, self.draft.api_port.to_string(), w, cx);
        set_text(
            &self.inputs.delay,
            self.draft.launch_delay.to_string(),
            w,
            cx,
        );
    }

    fn save_settings(&mut self, cx: &mut Context<Self>) {
        let port = self.inputs.port.read(cx).value().trim().parse::<i64>();
        let delay = self.inputs.delay.read(cx).value().trim().parse::<i64>();
        let (Ok(port @ 1024..=65535), Ok(delay @ 1..=60)) = (port, delay) else {
            return self.say(
                "Use a port from 1024 to 65535 and a delay from 1 to 60.",
                cx,
            );
        };
        let s = &self.draft;
        let payload = json!({
            "multiInstance": s.multi_instance,
            "closePrevious": s.close_previous,
            "rememberWindows": s.remember_windows,
            "hideUsernames": s.hide_usernames,
            "apiEnabled": s.api_enabled,
            "accent": s.accent,
            "launchDelay": delay,
            "apiPort": port,
        });
        self.draft.api_port = port;
        self.draft.launch_delay = delay;
        self.request("settings", payload, cx, |this, result, cx| match result {
            Ok(_) => this.say("Preferences saved.", cx),
            Err(message) => this.say(message, cx),
        });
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

    fn multi_status(&self) -> String {
        if !self.data.settings.multi_instance {
            "Multi-instance is off.".into()
        } else if self.data.multi_instance_ready {
            "Multi-instance ready. Keep Orbit open while playing.".into()
        } else if self.data.multi_instance_error.is_empty() {
            "Not ready. Save changes to enable it before opening Roblox.".into()
        } else {
            self.data.multi_instance_error.clone()
        }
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
            .child(note(self.multi_status()))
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
        )
        .on_click(cx.listener(|this, _, _, cx| this.copy_token(cx)));
        let rotate = button("rotate-token", "Regenerate token", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.open_rotate_token(cx)));
        row()
            .mt(px(15.))
            .gap(px(8.))
            .child(copy.h(px(32.)))
            .child(rotate.h(px(32.)))
    }

    fn control_settings(&self, cx: &mut Context<Self>) -> Div {
        let intro = "An authenticated API and Nexus WebSocket listener, available only on this PC. Every request requires the access token.";
        let state = if self.data.api_running {
            "Listening"
        } else {
            "Configured"
        };
        let at = format!("{state} at 127.0.0.1:{}", self.data.settings.api_port);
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

    fn backup_status(&self) -> String {
        let backups = &self.data.backups;
        if !backups.enabled {
            return "Daily encrypted backups: Off.".into();
        }
        let mut status = "Daily encrypted backups: On · latest seven retained.".to_owned();
        if let Some(at) = backups.last_success {
            let at = at.with_timezone(&chrono::Local).format("%d %b %Y, %H:%M");
            status.push_str(&format!(" Last saved {at}."));
        }
        if backups.busy {
            status.push_str(" Saving now…");
        }
        status
    }

    fn backup_buttons(&self, cx: &mut Context<Self>) -> Div {
        let enabled = self.data.backups.enabled;
        let label = if enabled {
            "Reconfigure backups"
        } else {
            "Set up daily backups"
        };
        let setup = button("setup-backups", label, None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, w, cx| this.open_backup_setup(w, cx)));
        let bar = row().mt(px(14.)).gap(px(8.)).flex_wrap().child(setup);
        if !enabled {
            return bar;
        }
        let now = button("backup-now", "Back up now", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.plain_action("backupNow", cx)));
        let off = button("disable-backups", "Disable schedule", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.plain_action("disableBackups", cx)));
        bar.child(now).child(off)
    }

    fn vault_settings(&self, cx: &mut Context<Self>) -> Div {
        let passwords = if self.data.passwords.available {
            format!("{} saved logins", self.data.passwords.count)
        } else {
            "Vault unavailable — open recovery".into()
        };
        let summary = format!("Local passwords: {passwords}. Encrypted for this Windows user.");
        let manage = button(
            "passwords",
            "Password manager / CSV import",
            Some("shield"),
            Tone::Plain,
        )
        .h(px(32.))
        .on_click(cx.listener(|this, _, _, cx| this.plain_action("manageLogins", cx)));
        let export = button(
            "export-backup",
            "Export backup",
            Some("download"),
            Tone::Plain,
        )
        .h(px(32.))
        .on_click(cx.listener(|this, _, w, cx| this.open_export(w, cx)));
        let import = button("import-backup", "Import", Some("plus"), Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, w, cx| this.open_import(w, cx)));
        let move_hint = "Stored using Windows account encryption. Create a password-protected backup to move accounts to another PC.";
        let version = format!("Version {} · Windows + GPUI", env!("CARGO_PKG_VERSION"));
        section("Your account vault")
            .child(note(summary).mt(px(16.)))
            .child(row().mt(px(14.)).child(manage))
            .child(note(self.backup_status()).mt(px(15.)))
            .when(!self.data.backups.error.is_empty(), |el| {
                el.child(text(self.data.backups.error.clone(), 12., 0xf0a0a0).mt(px(8.)))
            })
            .child(self.backup_buttons(cx))
            .child(note(move_hint).mt(px(12.)))
            .child(row().mt(px(14.)).gap(px(8.)).child(export).child(import))
            .child(note(version).mt(px(14.)).pb(px(40.)))
    }
}
