//! Dashboard actions that don't need a dialog of their own.
use super::*;

const MODES: [&str; 3] = ["game", "private", "follow"];

impl Dashboard {
    fn selected_ids(&self) -> Vec<Uuid> {
        self.view.selected_in_order(&self.data)
    }

    fn launch_payload(&self, cx: &App) -> Result<Value, &'static str> {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return Err("Select at least one account to launch.");
        }
        let mode = MODES[self.launch_mode];
        let field = if mode == "follow" {
            &self.inputs.follow
        } else {
            &self.inputs.place
        };
        let target = field.read(cx).value();
        let target = target.trim().parse::<i64>().ok().filter(|n| *n > 0);
        let target = target.ok_or("Enter a valid numeric ID.")?;
        let job = self.inputs.job.read(cx).value().trim().to_owned();
        if mode == "private" && job.is_empty() {
            return Err("Enter a Roblox private-server link or code.");
        }
        let follow = mode == "follow";
        Ok(json!({
            "ids": ids,
            "mode": mode,
            "placeId": if follow { 0 } else { target },
            "userId": if follow { target } else { 0 },
            "jobId": if follow { String::new() } else { job },
        }))
    }

    pub(super) fn launch(&mut self, cx: &mut Context<Self>) {
        let payload = match self.launch_payload(cx) {
            Ok(payload) => payload,
            Err(message) => return self.say(message, cx),
        };
        self.request("launch", payload, cx, |this, result, cx| match result {
            Err(message) => this.say(message, cx),
            Ok(summary) => {
                let failed = summary["failed"].as_u64().unwrap_or(0);
                if failed > 0 {
                    this.say(
                        format!("{failed} account(s) failed. Click their status for details."),
                        cx,
                    );
                }
            }
        });
    }

    pub(super) fn cancel_launch(&mut self, cx: &mut Context<Self>) {
        self.run("cancelLaunch", json!({}), cx);
    }

    pub(super) fn stop_selected(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return self.say("Select the accounts to stop.", cx);
        }
        self.run("stop", json!({ "ids": ids }), cx);
    }

    /// Checks the selected accounts, or all of them when none are selected.
    pub(super) fn check_statuses(&mut self, cx: &mut Context<Self>) {
        let ids: Vec<Uuid> = if self.view.selected.is_empty() {
            self.data.accounts.iter().map(|a| a.id).collect()
        } else {
            self.selected_ids()
        };
        self.run("refresh", json!({ "ids": ids }), cx);
    }

    pub(super) fn account_action(
        &mut self,
        action: &'static str,
        id: Uuid,
        cx: &mut Context<Self>,
    ) {
        self.run(action, json!({ "id": id }), cx);
    }

    pub(super) fn plain_action(&mut self, action: &'static str, cx: &mut Context<Self>) {
        self.run(action, json!({}), cx);
    }

    pub(super) fn copy_token(&mut self, cx: &mut Context<Self>) {
        self.request(
            "copyApiToken",
            json!({}),
            cx,
            |this, result, cx| match result {
                Ok(_) => this.say("Access token copied. It clears in 30 seconds.", cx),
                Err(message) => this.say(message, cx),
            },
        );
    }

    pub(super) fn send_nexus(&mut self, cx: &mut Context<Self>) {
        let ids = self.selected_ids();
        if ids.is_empty() {
            return self.say("Select the accounts to send to.", cx);
        }
        let message = self.inputs.command.read(cx).value().to_string();
        let payload = json!({ "ids": ids, "message": message });
        self.request("nexusSend", payload, cx, |this, result, cx| match result {
            Ok(_) => this.say("Command sent.", cx),
            Err(message) => this.say(message, cx),
        });
    }

    pub(super) fn place_action(
        &mut self,
        action: &'static str,
        place: i64,
        cx: &mut Context<Self>,
    ) {
        self.run(action, json!({ "placeId": place }), cx);
    }
}
