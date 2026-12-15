//! "Add account" choices and the session cookie form.
use super::*;

const CHOICES: [(&str, &str, &str, &str); 4] = [
    (
        "savedLogin",
        "shield",
        "Saved local login",
        "Use an encrypted password stored on this PC, or import a CSV",
    ),
    (
        "loginExternal",
        "globe",
        "Default browser tab",
        "Use your usual browser, then approve Orbit’s Quick Login code",
    ),
    (
        "login",
        "globe",
        "Orbit browser window",
        "Sign in in a separate window, then choose Use this account",
    ),
    (
        "addCookie",
        "shield",
        "Add a session cookie",
        "Use a session token you already have",
    ),
];

impl Dashboard {
    pub(in crate::ui) fn open_add(&mut self, cx: &mut Context<Self>) {
        self.show(Kind::Add, cx);
    }

    fn choose(&mut self, action: &'static str, w: &mut Window, cx: &mut Context<Self>) {
        if action == "addCookie" {
            let input = secret_input(w, cx);
            return self.show(Kind::Cookie(input), cx);
        }
        self.dismiss(cx);
        self.plain_action(action, cx);
    }

    fn choice(
        &self,
        (action, glyph, title, hint): (&'static str, &'static str, &'static str, &'static str),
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
            .min_h(px(65.))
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
            .on_click(cx.listener(move |this, _, w, cx| this.choose(action, w, cx)))
    }

    pub(super) fn add_body(&self, cx: &mut Context<Self>) -> Div {
        col()
            .gap(px(10.))
            .child(text("Choose where to sign in.", 12., INK).mb(px(5.)))
            .children(CHOICES.map(|choice| self.choice(choice, cx)))
    }

    fn save_cookie(&mut self, cx: &mut Context<Self>) {
        let Some(Modal {
            kind: Kind::Cookie(input),
            ..
        }) = &self.modal
        else {
            return;
        };
        let cookie = read(input, cx);
        if cookie.trim().is_empty() {
            return self.fail("Paste the session cookie first.", cx);
        }
        self.submit(
            "addCookie",
            json!({ "cookie": cookie }),
            "Account added.",
            cx,
        );
    }

    pub(super) fn cookie_body(&self, cookie: &Entity<InputState>, cx: &mut Context<Self>) -> Div {
        let intro = "Only use a cookie belonging to an account you own. Orbit validates it with Roblox and stores it in your encrypted vault.";
        col()
            .gap(px(14.))
            .child(text(intro, 12., MUTED))
            .child(field("Session cookie", input(cookie, 32.)))
            .child(self.actions(
                "Add account",
                Tone::Primary(self.accent()),
                Self::save_cookie,
                cx,
            ))
    }
}
