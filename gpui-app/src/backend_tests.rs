//! Drives the real backend thread the way the dashboard does, against a
//! throwaway vault. Nothing here contacts Roblox or launches anything.
use crate::{
    backend::{Backend, Client, Message, WindowEventKind},
    instance,
    state::Snapshot,
    vault::Vault,
};
use serde_json::{Value, json};
use std::{
    io::{Read, Write},
    net::{TcpListener, TcpStream},
    path::{Path, PathBuf},
    time::{Duration, Instant},
};

struct Scratch(PathBuf);

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

struct Harness {
    client: Client,
    messages: async_channel::Receiver<Message>,
}

impl Harness {
    fn call(&self, action: &str, payload: Value) -> Result<Value, String> {
        let id = self.client.call(action, payload)?;
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match self.messages.try_recv() {
                Ok(Message::Reply(reply, result)) if reply == id => return result,
                Ok(_) => {}
                Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => panic!("no reply to {action}"),
            }
        }
    }

    fn state(&self) -> Snapshot {
        serde_json::from_value(self.call("state", json!({})).unwrap()).unwrap()
    }
}

fn start(dir: &Path) -> (Backend, Harness) {
    let mut vault = Vault::new(dir);
    vault.load().unwrap();
    if vault.data.accounts.is_empty() {
        vault.change(instance::seed).unwrap();
    }
    let (send, messages) = async_channel::unbounded();
    let backend = Backend::start(vault, send).unwrap();
    let harness = Harness {
        client: backend.client.clone(),
        messages,
    };
    (backend, harness)
}

fn http_status(port: u16, authorization: &str) -> String {
    let mut stream = TcpStream::connect(("127.0.0.1", port)).unwrap();
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let request = format!(
        "GET /v1/state HTTP/1.1\r\nHost: 127.0.0.1:{port}\r\n{authorization}Connection: close\r\n\r\n"
    );
    stream.write_all(request.as_bytes()).unwrap();
    let mut response = String::new();
    let _ = stream.read_to_string(&mut response);
    response.lines().next().unwrap_or_default().to_owned()
}

fn settings(api: bool, port: u16) -> Value {
    json!({
        "multiInstance": false, "closePrevious": false, "rememberWindows": true,
        "hideUsernames": true, "apiEnabled": api, "apiPort": port,
        "accent": "violet", "launchDelay": 12,
    })
}

fn groups(h: &Harness) {
    h.call("createGroup", json!({ "name": "Alts" })).unwrap();
    assert!(h.call("createGroup", json!({ "name": "Alts" })).is_err());
    h.call(
        "renameGroup",
        json!({ "oldName": "Main", "name": "Primary" }),
    )
    .unwrap();
    let state = h.state();
    assert!(state.accounts.iter().any(|a| a.group == "Primary"));
    assert!(state.accounts.iter().all(|a| a.group != "Main"));
    h.call("deleteGroup", json!({ "name": "Primary" })).unwrap();
    let state = h.state();
    assert_eq!(state.accounts.len(), 120, "deleting a group keeps accounts");
    assert!(state.accounts.iter().any(|a| a.group.is_empty()));
}

fn editing(h: &Harness) {
    let before = h.state();
    let target = before.accounts[7].id;
    let edit = json!({
        "id": target, "alias": "Right one", "group": "Alts", "description": "note",
        "fields": { "colour": "blue" }, "autoRelaunch": false, "relaunchSeconds": 90,
        "launchMode": "game", "followUserId": 0, "placeId": 4924922222_i64, "jobId": "",
    });
    h.call("editAccount", edit).unwrap();
    let state = h.state();
    let saved = state.account(target).unwrap();
    assert_eq!(saved.alias, "Right one");
    assert_eq!(saved.fields["colour"], "blue");
    assert_eq!(saved.place_id, 4924922222);
    let renamed = state.accounts.iter().filter(|a| !a.alias.is_empty());
    assert_eq!(renamed.count(), 1);
    let long = "x".repeat(5001);
    let rejected = json!({ "id": target, "description": long });
    assert!(h.call("editAccount", rejected).is_err());
    assert_eq!(h.state().account(target).unwrap().description, "note");
}

fn removal(h: &Harness, dir: &Path) {
    let victim = h.state().accounts[0].id;
    let profile = dir.join("Browsers").join(victim.simple().to_string());
    std::fs::create_dir_all(&profile).unwrap();
    h.call("remove", json!({ "ids": [victim] })).unwrap();
    assert!(h.state().account(victim).is_none());
    assert!(!profile.exists(), "removal deletes the browser profile");
    let survivor = h.state().accounts[0].id;
    let mixed = json!({ "ids": [survivor, victim] });
    assert!(h.call("remove", mixed).is_err());
    assert!(
        h.state().account(survivor).is_some(),
        "removal is all or nothing"
    );
}

fn rejected_input(h: &Harness) {
    assert!(h.call("noSuchAction", json!({})).is_err());
    assert!(h.call("remove", json!({ "ids": ["../../etc"] })).is_err());
    assert!(h.call("browser", json!({ "id": "not-an-id" })).is_err());
    assert!(h.call("addCookie", json!({ "cookie": "" })).is_err());
    assert!(
        h.call("nexusSend", json!({ "ids": [], "message": "hi" }))
            .is_err()
    );
}

impl Harness {
    fn next(&self) -> Message {
        let deadline = Instant::now() + Duration::from_secs(15);
        loop {
            match self.messages.try_recv() {
                Ok(message) => return message,
                Err(_) if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => panic!("the backend went quiet"),
            }
        }
    }

    fn window_call(&self, key: u64, action: &str, payload: Value) -> Value {
        let id = self
            .client
            .window_call(key, action, payload)
            .unwrap()
            .to_string();
        loop {
            if let Message::Window(from, WindowEventKind::Message(message)) = self.next() {
                if from == key && message["id"] == id.as_str() {
                    return message;
                }
            }
        }
    }
}

fn password_manager_is_native(h: &Harness, dir: &Path) {
    h.client.call("manageLogins", json!({})).unwrap();
    let key = loop {
        if let Message::Window(key, WindowEventKind::Open { page, .. }) = h.next() {
            assert_eq!(page, "pm.html");
            break key;
        }
    };
    let login = json!({ "name": "Roblox", "username": "fictional", "password": "not-a-real-one" });
    assert_eq!(h.window_call(key, "save", login)["ok"], true);
    let list = h.window_call(key, "list", json!({}));
    assert_eq!(list["data"]["entries"][0]["username"], "fictional");
    assert!(
        !list.to_string().contains("not-a-real-one"),
        "listing hides passwords"
    );
    assert!(
        !dir.join("WebView").exists(),
        "no WebView was created for it"
    );
    h.client.window_closed(key);
    loop {
        if let Message::Window(closed, WindowEventKind::Closed) = h.next() {
            assert_eq!(closed, key);
            break;
        }
    }
}

fn local_api(h: &Harness, dir: &Path) -> u16 {
    let port = {
        let free = TcpListener::bind("127.0.0.1:0").unwrap();
        free.local_addr().unwrap().port()
    };
    assert!(!h.state().api_running, "the local API is off by default");
    h.call("settings", settings(true, port)).unwrap();
    assert!(h.state().api_running);
    assert!(http_status(port, "").contains("401"));
    assert!(http_status(port, "Authorization: Bearer wrong\r\n").contains("401"));
    let token = |dir: &Path| {
        let mut vault = Vault::new(dir);
        vault.load().unwrap();
        vault.data.settings.api_token
    };
    let first = token(dir);
    let header = format!("Authorization: Bearer {first}\r\n");
    assert!(http_status(port, &header).contains("200"));
    h.call("rotateApiToken", json!({})).unwrap();
    assert!(
        http_status(port, &header).contains("401"),
        "old token is revoked"
    );
    assert_ne!(token(dir), first);
    let public = h.call("state", json!({})).unwrap().to_string();
    assert!(
        !public.contains(&token(dir)),
        "state never carries the token"
    );
    h.call("settings", settings(false, port)).unwrap();
    assert!(!h.state().api_running);
    port
}

// One test on purpose: Windows event loops are a per-process resource.
#[test]
fn dashboard_actions_reach_the_real_backend_and_persist() {
    let scratch =
        Scratch(std::env::temp_dir().join(format!("orbit-gpui-backend-{}", uuid::Uuid::new_v4())));
    let dir = &scratch.0;
    let (mut backend, h) = start(dir);
    assert_eq!(h.state().accounts.len(), 120);
    groups(&h);
    editing(&h);
    removal(&h, dir);
    rejected_input(&h);
    password_manager_is_native(&h, dir);
    local_api(&h, dir);
    backend.shutdown();

    let mut reopened = Vault::new(dir);
    reopened.load().unwrap();
    assert_eq!(reopened.data.accounts.len(), 119);
    assert!(
        reopened
            .data
            .accounts
            .iter()
            .any(|a| a.alias == "Right one")
    );
    assert_eq!(reopened.data.settings.accent, "violet");
    assert_eq!(reopened.data.settings.launch_delay, 12);
    assert!(reopened.data.settings.hide_usernames);
    assert!(!reopened.data.settings.api_enabled);
}
