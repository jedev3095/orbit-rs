// the beans are in the walls
use crate::fixture::{self, Account};

pub struct State {
    pub accounts: Vec<Account>,
    pub removed: Vec<Account>,
    pub search: String,
    pub group: String,
    pub sort: i32,
    pub queue: Vec<i32>,
    pub cursor: usize,
    pub queue_running: bool,
    pub feedback: String,
}

impl State {
    pub fn new(count: usize) -> Self {
        Self {
            accounts: fixture::accounts(count),
            removed: Vec::new(),
            search: String::new(),
            group: String::new(),
            sort: 0,
            queue: Vec::new(),
            cursor: 0,
            queue_running: false,
            feedback: "Sample data only. No connection to Roblox.".into(),
        }
    }
    pub fn visible(&self) -> Vec<&Account> {
        let query = self.search.to_lowercase();
        let mut rows: Vec<_> = self
            .accounts
            .iter()
            .filter(|a| {
                (self.group.is_empty()
                    || if self.group == "@none" {
                        a.group.is_empty()
                    } else {
                        a.group == self.group
                    })
                    && format!("{} {} {}", a.display, a.username, a.group)
                        .to_lowercase()
                        .contains(&query)
            })
            .collect();
        rows.sort_by(|a, b| match self.sort {
            1 => a.days.unwrap_or(u32::MAX).cmp(&b.days.unwrap_or(u32::MAX)),
            2 => b.balance.cmp(&a.balance),
            _ => a
                .display
                .to_lowercase()
                .cmp(&b.display.to_lowercase())
                .then(a.id.cmp(&b.id)),
        });
        rows
    }
    pub fn select(&mut self, id: i32, selected: bool) {
        if let Some(account) = self.accounts.iter_mut().find(|a| a.id == id) {
            account.selected = selected;
        }
    }
    pub fn selected(&self) -> Vec<i32> {
        self.accounts
            .iter()
            .filter(|a| a.selected)
            .map(|a| a.id)
            .collect()
    }
    pub fn remove_selected(&mut self) {
        self.cancel();
        self.removed = self
            .accounts
            .iter()
            .filter(|a| a.selected)
            .cloned()
            .collect();
        self.accounts.retain(|a| !a.selected);
        self.feedback = format!(
            "Removed {} sample accounts. Undo is available.",
            self.removed.len()
        );
    }
    pub fn undo(&mut self) {
        self.accounts.append(&mut self.removed);
        self.feedback = "Sample accounts restored.".into();
    }
    pub fn validate_launch(&self, id: &str, server: &str, mode: i32) -> Result<Vec<i32>, String> {
        let selected = self.selected();
        if selected.is_empty() {
            return Err("Select at least one account in the table.".into());
        }
        if id.parse::<u64>().ok().filter(|id| *id > 0).is_none() {
            return Err(if mode == 2 {
                "Enter a user ID greater than zero."
            } else {
                "Enter a place ID greater than zero."
            }
            .into());
        }
        if mode == 1 && server.trim().is_empty() {
            return Err("Enter a private server code.".into());
        }
        if self
            .accounts
            .iter()
            .any(|a| a.selected && a.status == "Sign-in required")
        {
            return Err("Check the selected sample sessions before launching.".into());
        }
        Ok(selected)
    }
    pub fn begin(&mut self, ids: Vec<i32>) {
        self.queue = ids;
        self.cursor = 0;
        self.queue_running = true;
        self.mark_current();
    }
    fn mark_current(&mut self) {
        if let Some(id) = self.queue.get(self.cursor) {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == *id) {
                a.status = "Demo launching".into();
                self.feedback = format!(
                    "Demo launch {} of {}: {}. No clients will open.",
                    self.cursor + 1,
                    self.queue.len(),
                    a.display
                );
            }
        }
    }
    pub fn advance(&mut self) {
        if !self.queue_running {
            return;
        }
        if let Some(id) = self.queue.get(self.cursor) {
            if let Some(a) = self.accounts.iter_mut().find(|a| a.id == *id) {
                a.status = "Running".into();
                a.days = Some(0);
            }
        }
        self.cursor += 1;
        if self.cursor >= self.queue.len() {
            self.queue_running = false;
            self.feedback =
                "Simulated launch queue finished. No Roblox clients were opened.".into();
        } else {
            self.mark_current();
        }
    }
    pub fn cancel(&mut self) {
        self.queue_running = false;
        for a in &mut self.accounts {
            if a.status == "Demo launching" {
                a.status = "Not checked".into();
            }
        }
        self.queue.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn selection_survives_filtering() {
        let mut s = State::new(18);
        s.select(1, true);
        s.search = "renée".into();
        assert_eq!(s.visible().len(), 1);
        assert_eq!(s.selected(), vec![1]);
    }
    #[test]
    fn zero_sorts_above_unknown() {
        let mut s = State::new(18);
        s.sort = 2;
        let rows = s.visible();
        let zero = rows.iter().position(|a| a.balance == Some(0)).unwrap();
        let unknown = rows.iter().position(|a| a.balance.is_none()).unwrap();
        assert!(zero < unknown);
    }
    #[test]
    fn removal_is_reversible() {
        let mut s = State::new(18);
        s.select(1, true);
        s.remove_selected();
        assert_eq!(s.accounts.len(), 17);
        s.undo();
        assert_eq!(s.accounts.len(), 18);
        assert!(
            s.accounts
                .iter()
                .any(|a| a.id == 1 && a.username == "kestrel_workshop")
        );
    }
    #[test]
    fn launch_validation_and_cancellation() {
        let mut s = State::new(18);
        assert!(s.validate_launch("189707", "", 0).is_err());
        s.select(1, true);
        assert!(s.validate_launch("abc", "", 0).is_err());
        assert!(s.validate_launch("189707", "", 1).is_err());
        let ids = s.validate_launch("42", "", 2).unwrap();
        s.begin(ids);
        assert_eq!(s.accounts[0].status, "Demo launching");
        s.cancel();
        s.advance();
        assert!(!s.queue_running);
        assert!(!s.accounts.iter().any(|a| a.status == "Demo launching"));
    }
    #[test]
    fn large_model_is_filtered_before_rendering() {
        let mut s = State::new(5000);
        s.search = "renee_makes_".into();
        assert!(!s.visible().is_empty());
        assert!(s.visible().len() < 5000);
    }
}
