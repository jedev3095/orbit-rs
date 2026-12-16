//! Import review window: choose which found logins go into the password vault.
use super::*;
use serde::Deserialize;
use serde_json::json;
use std::ops::Range;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Candidate {
    number: usize,
    name: String,
    username: String,
    website: String,
    status: String,
    selected: bool,
    can_select: bool,
}

#[derive(Deserialize, Default)]
#[serde(default)]
struct Plan {
    title: String,
    intro: String,
    rows: Vec<Candidate>,
    accounts: bool,
}

pub(super) struct Review {
    port: Port,
    accent: Accent,
    plan: Plan,
    toast: Toast,
    _listener: Task<()>,
}

impl Page for Review {
    fn port(&mut self) -> &mut Port {
        &mut self.port
    }

    fn receive(&mut self, incoming: Incoming, _: &mut Window, cx: &mut Context<Self>) {
        match incoming {
            Incoming::Reply("init", Ok(data)) => match serde_json::from_value(data) {
                Ok(plan) => self.plan = plan,
                Err(_) => self.say("This import could not be displayed.", cx),
            },
            Incoming::Reply(_, Err(message)) => self.say(message, cx),
            _ => {}
        }
    }
}

impl Review {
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
            plan: Plan::default(),
            toast: Toast::default(),
        };
        this.send("init", json!({}), cx);
        this
    }

    fn say(&mut self, message: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast
            .say(message, |this: &mut Self| &mut this.toast, cx);
    }

    fn send(&mut self, action: &'static str, payload: Value, cx: &mut Context<Self>) {
        if let Err(message) = self.port.call(action, payload) {
            self.say(message, cx);
        }
    }

    fn chosen(&self) -> Vec<usize> {
        let ticked = self.plan.rows.iter().filter(|r| r.can_select && r.selected);
        ticked.map(|r| r.number).collect()
    }

    fn import(&mut self, cx: &mut Context<Self>) {
        let selected = self.chosen();
        if selected.is_empty() && !self.plan.accounts {
            return self.say("Tick at least one login to import.", cx);
        }
        self.send("done", json!({ "selected": selected }), cx);
    }

    fn head(&self) -> Div {
        let cell = |label: &'static str| strong(label, 12., HEAD_INK).px(px(10.));
        row()
            .h(px(33.))
            .flex_shrink_0()
            .bg(rgb(HEAD))
            .border_b_1()
            .border_color(rgb(LINE))
            .child(cell("Import").w(px(68.)))
            .child(cell("#").w(px(48.)))
            .child(cell("Name").w(relative(0.17)))
            .child(cell("Username / email").w(relative(0.23)))
            .child(cell("Website").w(relative(0.17)))
            .child(cell("Import status / reason").flex_1())
    }

    fn candidate_row(&self, index: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let r = &self.plan.rows[index];
        let cell = |value: String| text(value, 12., INK).px(px(10.)).truncate();
        let tick = row().w(px(68.)).px(px(10.)).when(r.can_select, |el| {
            el.child(checkbox(r.selected, self.accent))
        });
        row()
            .id(("candidate", index))
            .w_full()
            .h(px(36.))
            .border_b_1()
            .border_color(rgb(LINE))
            .when(r.can_select, |el| el.cursor_pointer())
            .child(tick)
            .child(cell(r.number.to_string()).w(px(48.)))
            .child(cell(r.name.clone()).w(relative(0.17)))
            .child(cell(r.username.clone()).w(relative(0.23)))
            .child(cell(r.website.clone()).w(relative(0.17)))
            .child(cell(r.status.clone()).flex_1().min_w_0())
            .on_click(cx.listener(move |this, _, _, cx| {
                let row = &mut this.plan.rows[index];
                if row.can_select {
                    row.selected = !row.selected;
                    cx.notify();
                }
            }))
    }

    fn table(&self, cx: &mut Context<Self>) -> Div {
        let count = self.plan.rows.len();
        let rows = cx.processor(move |this: &mut Self, range: Range<usize>, _, cx| {
            range.map(|i| this.candidate_row(i, cx)).collect::<Vec<_>>()
        });
        col()
            .flex_1()
            .min_h_0()
            .border_t_1()
            .border_color(rgb(LINE))
            .child(self.head())
            .child(uniform_list("candidates", count, rows).flex_1())
    }

    fn footer(&self, cx: &mut Context<Self>) -> Div {
        let cancel = button("review-cancel", "Cancel", None, Tone::Plain)
            .h(px(32.))
            .on_click(cx.listener(|this, _, _, cx| this.send("cancel", json!({}), cx)));
        let import = button(
            "review-import",
            "Import selected encrypted",
            None,
            Tone::Primary(self.accent),
        )
        .h(px(32.))
        .on_click(cx.listener(|this, _, _, cx| this.import(cx)));
        row()
            .flex_shrink_0()
            .justify_end()
            .p(px(12.))
            .gap(px(8.))
            .border_t_1()
            .border_color(rgb(LINE))
            .child(cancel)
            .child(import)
    }
}

impl Render for Review {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let intro = col()
            .flex_shrink_0()
            .p(px(12.))
            .gap(px(6.))
            .child(strong(self.plan.title.clone(), 15., INK))
            .child(text(self.plan.intro.clone(), 12., MUTED));
        page_root()
            .child(intro)
            .child(self.table(cx))
            .child(self.footer(cx))
            .children(self.toast.view())
    }
}
