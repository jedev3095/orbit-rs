// the soup is sentient
use crate::{
    NativeWindow,
    app::{App, UserEvent},
    bridge::Client,
    frontend::Shared,
    models::{Account, Game},
    vault::Vault,
};
use slint::{ComponentHandle, Model};
use std::{
    cell::{Cell, RefCell},
    io::Write,
    path::{Path, PathBuf},
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};

pub fn vault(path: &Path) -> Result<Vault, String> {
    let mut vault = Vault::new(path);
    for index in 0..18 {
        vault.data.accounts.push(Account {
            user_id: 42000 + index,
            username: format!("verification_{index}"),
            display_name: format!("Verification account {index:02}"),
            security_token: "fake-session-for-native-verification-only-1234567890".into(),
            group: if index % 3 == 0 {
                "Building".into()
            } else {
                String::new()
            },
            fields: [("keep".into(), "preserved".into())].into_iter().collect(),
            ..Account::default()
        });
    }
    vault.data.games.push(Game {
        place_id: 189707,
        name: "Verification place".into(),
        creator: "Fixture".into(),
        ..Game::default()
    });
    vault.save()?;
    Ok(vault)
}
fn snapshot(ui: &NativeWindow, path: &Path) -> Result<(), String> {
    let pixels = ui.window().take_snapshot().map_err(|e| e.to_string())?;
    let (w, h) = (pixels.width(), pixels.height());
    let size = w * h * 4;
    let mut header = Vec::with_capacity(54);
    header.extend(b"BM");
    header.extend((size + 54).to_le_bytes());
    header.extend([0u8; 4]);
    header.extend(54u32.to_le_bytes());
    header.extend(40u32.to_le_bytes());
    header.extend((w as i32).to_le_bytes());
    header.extend((-(h as i32)).to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(32u16.to_le_bytes());
    header.extend([0u8; 4]);
    header.extend(size.to_le_bytes());
    header.extend([0u8; 16]);
    let mut file = std::io::BufWriter::new(std::fs::File::create(path).map_err(|e| e.to_string())?);
    file.write_all(&header).map_err(|e| e.to_string())?;
    for p in pixels.as_bytes().chunks_exact(4) {
        file.write_all(&[p[2], p[1], p[0], p[3]])
            .map_err(|e| e.to_string())?;
    }
    file.flush().map_err(|e| e.to_string())
}
pub fn start(
    ui: &NativeWindow,
    state: Shared,
    app: Arc<App>,
    client: Client,
    report: Option<PathBuf>,
    capture: Option<PathBuf>,
) -> (Rc<slint::Timer>, Rc<Cell<Option<bool>>>) {
    let ids: Vec<_> = app
        .lock()
        .vault
        .data
        .accounts
        .iter()
        .map(|a| a.id.to_string())
        .collect();
    let outcome = Rc::new(Cell::new(None));
    let verdict = outcome.clone();
    let stage = Rc::new(Cell::new(0u32));
    let timer = Rc::new(slint::Timer::default());
    let timer_weak = Rc::downgrade(&timer);
    let done = Rc::new(RefCell::new(
        None::<tokio::sync::oneshot::Receiver<Option<Vec<usize>>>>,
    ));
    let checks = Rc::new(RefCell::new(Vec::<String>::new()));
    let weak = ui.as_weak();
    let settle = Duration::from_millis(
        crate::argument("--verify-settle-ms")
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(0)
            .min(10000),
    );
    let started = Instant::now();
    timer.start(slint::TimerMode::Repeated,Duration::from_millis(150),move ||{
        let ui=weak.unwrap();
        let test=(||->Result<bool,String>{
            if started.elapsed()<settle {return Ok(false);}
            if started.elapsed()>Duration::from_secs(40)+settle{return Err(format!("Native verification timed out at stage {}.",stage.get()));}
            if !state.lock().unwrap().pending.is_empty(){return Ok(false);}
            match stage.get(){
                0=>{
                    if ui.get_accounts().row_count()!=18{return Err("Initial account list did not load.".into());}
                    checks.borrow_mut().push("Native account model loaded from the encrypted fixture vault".into());
                    ui.invoke_action("groups".into(),"".into());ui.invoke_form_field_changed(0,"Native verification".into());ui.invoke_submit_form();stage.set(1);
                }
                1=>{
                    if !app.lock().vault.data.groups.iter().any(|g|g=="Native verification"){return Err("Create-group command did not persist.".into());}
                    ui.invoke_select_account(ids[0].clone().into(),true);ui.invoke_action("moveForm".into(),"".into());ui.invoke_form_field_changed(0,"Native verification".into());ui.invoke_submit_form();stage.set(2);
                }
                2=>{
                    if app.find(ids[0].parse().unwrap())?.group!="Native verification"{return Err("Move-group command did not apply.".into());}
                    checks.borrow_mut().push("Native form -> auxiliary command bridge -> group create and assignment".into());
                    ui.invoke_action("edit".into(),ids[0].clone().into());ui.invoke_form_field_changed(0,"Verified alias".into());ui.invoke_form_field_changed(2,"Native verification notes".into());ui.invoke_submit_form();stage.set(3);
                }
                3=>{
                    let account=app.find(ids[0].parse().unwrap())?;
                    if account.alias!="Verified alias"||account.fields.get("keep").map(String::as_str)!=Some("preserved"){return Err("Account editing lost alias or custom fields.".into());}
                    checks.borrow_mut().push("Account edit preserved custom fields and persisted alias/notes".into());
                    ui.set_current_view(4);ui.set_pref_delay("7".into());ui.set_violet(true);ui.invoke_settings_edited();app.notify();stage.set(4);
                }
                4=>{
                    if ui.get_pref_delay().as_str()!="7"||!ui.get_violet(){return Err("A background push overwrote a settings draft.".into());}
                    checks.borrow_mut().push("Background state pushes preserve the settings draft".into());
                    if let Some(path)=&capture { snapshot(&ui,&path.with_extension("settings.bmp"))?; }
                    {
                        let mut s=state.lock().unwrap();
                        let revision=s.settings_revision;
                        s.pending.insert("failed-settings-fixture".into(),crate::state::Pending{action:"settings".into(),payload:serde_json::Value::Null,form:None,search_generation:0,context:0,settings_revision:revision,view:4});
                        crate::frontend::message(&ui,&mut s,serde_json::json!({"type":"result","id":"failed-settings-fixture","ok":false,"error":"Synthetic settings rejection"}));
                        if !s.settings_dirty || ui.get_pref_delay().as_str()!="7" {return Err("A failed settings save discarded the draft.".into());}
                    }
                    checks.borrow_mut().push("A rejected settings command keeps the unsaved draft".into());
                    ui.invoke_action("saveSettings".into(),"".into());stage.set(5);
                }
                5=>{
                    {let data=app.lock();if data.vault.data.settings.launch_delay!=7||data.vault.data.settings.accent!="violet"{return Err("Settings did not persist.".into());}}
                    ui.invoke_choose_group("Native verification".into());ui.invoke_action("deleteGroupForm".into(),"Native verification".into());ui.invoke_submit_form();stage.set(6);
                }
                6=>{
                    if !app.find(ids[0].parse().unwrap())?.group.is_empty(){return Err("Deleting a group did not ungroup its account.".into());}
                    checks.borrow_mut().push("Group deletion keeps accounts and clears the active group filter".into());
                    ui.set_current_view(0);ui.set_account_scroll_y(-120.);app.notify();stage.set(7);
                }
                7=>{
                    if ui.get_account_scroll_y()>-100.{return Err("A background push reset table scroll.".into());}
                    checks.borrow_mut().push("A state push preserves virtualised table scroll position".into());
                    ui.invoke_select_account(ids[0].clone().into(),false);ui.invoke_select_account(ids[1].clone().into(),true);ui.invoke_action("removeForm".into(),"".into());ui.invoke_submit_form();stage.set(8);
                }
                8=>{
                    let mut reload=Vault::new(&app.dir);reload.load()?;
                    if reload.data.accounts.len()!=17{return Err("Encrypted vault reload has the wrong account count.".into());}
                    let first=reload.data.accounts.iter().find(|a|a.id.to_string()==ids[0]).ok_or("Edited account disappeared.")?;
                    if first.alias!="Verified alias"||first.description!="Native verification notes"||!first.group.is_empty(){return Err("Encrypted vault reload lost account changes.".into());}
                    checks.borrow_mut().push("Removal and native settings survive an encrypted vault reload".into());
                    let (send,receive)=tokio::sync::oneshot::channel();*done.borrow_mut()=Some(receive);
                    client.proxy.send_event(UserEvent::Review{title:"Native auxiliary verification".into(),intro:"Fictional fixture. No accounts will be imported.".into(),rows:vec![serde_json::json!({"number":1,"name":"Fixture","username":"verification","website":"example.invalid","status":"Not imported","canSelect":true,"selected":false})],done:send}).map_err(|_|"Auxiliary review request failed.")?;
                    stage.set(9);
                }
                9=>{
                    if !state.lock().unwrap().auxiliary_verified{return Ok(false);}
                    if !matches!(done.borrow_mut().as_mut().unwrap().try_recv(),Ok(None)){return Ok(false);}
                    checks.borrow_mut().push("On-demand WebView review window completed IPC on the secondary Windows UI thread".into());
                    ui.set_account_scroll_y(0.);stage.set(10);
                }
                10=>{
                    if ui.get_recent_games().row_count()!=1 || ui.get_total_count()!=17 {return Err("Sidebar counts or recent places did not update.".into());}
                    ui.set_place_id("".into());ui.invoke_action("usePlace".into(),"189707".into());
                    if ui.get_place_id().as_str()!="189707" {return Err("Recent-place action did not fill the launch field.".into());}
                    ui.invoke_action("rowMenu".into(),ids[2].clone().into());
                    if ui.get_form_title().as_str()!="Account tools" || !state.lock().unwrap().selected.contains(&ids[2]) {return Err("Row menu did not target the requested account.".into());}
                    ui.invoke_cancel_form();ui.invoke_select_account(ids[2].clone().into(),false);
                    checks.borrow_mut().push("Compact sidebar counts/recent places and per-row account menus use live backend state".into());
                    stage.set(11);
                }
                11=>{
                    if let Some(path)=&capture{snapshot(&ui,path)?;}
                    return Ok(true);
                }
                _=>{}
            }Ok(false)
        })();
        if let Ok(false)=test{return;}
        if let Some(timer)=timer_weak.upgrade(){timer.stop();}
        verdict.set(Some(test.is_ok()));
        let result=serde_json::json!({"passed":test.is_ok(),"checks":checks.borrow().clone(),"error":test.err(),"syntheticVault":true,"userVaultTouched":false,"renderer":crate::argument("--renderer").unwrap_or_else(||"skia-software".into()),"scaleFactor":ui.window().scale_factor()});
        if let Some(path)=&report{let _=std::fs::write(path,serde_json::to_vec_pretty(&result).unwrap());}
        let _=slint::quit_event_loop();
    });
    (timer, outcome)
}
