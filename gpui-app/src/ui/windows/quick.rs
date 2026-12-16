//! Quick Login window: shows the code to approve in the default browser.
use super::*;
use serde_json::json;

pub(super) struct Quick {
    port: Port,
    accent: Accent,
    code: String,
    status: String,
    toast: Toast,
    _listener: Task<()>,
}

impl Page for Quick {
    fn port(&mut self) -> &mut Port {
        &mut self.port
    }

    fn receive(&mut self, incoming: Incoming, _: &mut Window, cx: &mut Context<Self>) {
        match incoming {
            Incoming::Push(message) if message["type"] == "code" => {
                self.code = message["code"].as_str().unwrap_or_default().to_owned();
            }
            Incoming::Push(message) if message["type"] == "status" => {
                self.status = message["text"].as_str().unwrap_or_default().to_owned();
            }
            Incoming::Reply(_, Err(message)) => {
                self.toast
                    .say(message, |this: &mut Self| &mut this.toast, cx);
            }
            _ => {}
        }
    }
}

impl Quick {
    pub(super) fn new(
        port: Port,
        events: Receiver<Event>,
        accent: Accent,
        w: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            _listener: listen(events, w, cx),
            port,
            accent,
            code: "Creating code…".into(),
            status: "Connecting to Roblox…".into(),
            toast: Toast::default(),
        };
        this.send("ready", cx);
        this
    }

    fn send(&mut self, action: &'static str, cx: &mut Context<Self>) {
        if let Err(message) = self.port.call(action, json!({})) {
            self.toast
                .say(message, |this: &mut Self| &mut this.toast, cx);
        }
    }

    fn buttons(&self, cx: &mut Context<Self>) -> Div {
        let copy = button("quick-copy", "Copy code", None, Tone::Primary(self.accent))
            .on_click(cx.listener(|this, _, _, cx| this.send("copy", cx)));
        let open = button("quick-open", "Open browser", Some("globe"), Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.send("open", cx)));
        let close = button("quick-close", "Close", None, Tone::Plain)
            .on_click(cx.listener(|this, _, _, cx| this.send("close", cx)));
        row().gap(px(8.)).child(copy).child(open).child(close)
    }
}

impl Render for Quick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        page_root()
            .items_center()
            .justify_center()
            .p(px(24.))
            .gap(px(14.))
            .child(text(
                "Authorize this Orbit sign-in with Quick Login",
                13.,
                INK,
            ))
            .child(strong(self.code.clone(), 28., INK))
            .child(text(self.status.clone(), 12., MUTED).text_center())
            .child(self.buttons(cx))
            .children(self.toast.view())
    }
}
