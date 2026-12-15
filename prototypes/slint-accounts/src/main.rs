// we were on the verge of greatness
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod fixture;
mod model;
use model::State;
use slint::{ComponentHandle, ModelRc, VecModel};
use std::{cell::RefCell, collections::BTreeSet, io::Write, path::Path, rc::Rc, time::Duration};
slint::include_modules!();

fn sync_ui(ui: &AccountsWindow, state: &State) {
    let visible = state.visible();
    let rows: Vec<AccountRow> = visible
        .iter()
        .map(|a| AccountRow {
            id: a.id,
            display: a.display.clone().into(),
            username: a.username.clone().into(),
            group: if a.group.is_empty() {
                "No group".into()
            } else {
                a.group.clone().into()
            },
            status: a.status.clone().into(),
            balance: a
                .balance
                .map(|v| format!("{v} R$"))
                .unwrap_or("Unknown".into())
                .into(),
            last_use: a
                .days
                .map(|d| {
                    if d == 0 {
                        "Today".into()
                    } else {
                        format!("{d}d ago")
                    }
                })
                .unwrap_or("Never".into())
                .into(),
            selected: a.selected,
            needs_login: a.status == "Sign-in required",
        })
        .collect();
    ui.set_rows(ModelRc::new(VecModel::from(rows)));
    let names: BTreeSet<_> = state
        .accounts
        .iter()
        .map(|a| a.group.clone())
        .filter(|g| !g.is_empty())
        .collect();
    let mut groups = vec![GroupRow {
        value: "".into(),
        label: if names.is_empty() {
            "No group".into()
        } else {
            "All accounts".into()
        },
        count: state.accounts.len() as i32,
        active: state.group.is_empty(),
    }];
    for name in &names {
        groups.push(GroupRow {
            value: name.clone().into(),
            label: name.clone().into(),
            count: state.accounts.iter().filter(|a| &a.group == name).count() as i32,
            active: state.group == *name,
        });
    }
    let ungrouped = state.accounts.iter().filter(|a| a.group.is_empty()).count();
    if !names.is_empty() && ungrouped > 0 {
        groups.push(GroupRow {
            value: "@none".into(),
            label: "No group".into(),
            count: ungrouped as i32,
            active: state.group == "@none",
        });
    }
    ui.set_groups(ModelRc::new(VecModel::from(groups)));
    let selected = state.selected();
    ui.set_summary(
        format!(
            "{} sample accounts / {} shown",
            state.accounts.len(),
            visible.len()
        )
        .into(),
    );
    ui.set_selected_count(selected.len() as i32);
    ui.set_selection_summary(match selected.len() {
        0 => "No accounts selected".into(),
        1 => state
            .accounts
            .iter()
            .find(|a| a.id == selected[0])
            .unwrap()
            .display
            .clone()
            .into(),
        n => format!("{n} accounts selected").into(),
    });
    ui.set_queue_running(state.queue_running);
    ui.set_feedback(state.feedback.clone().into());
    ui.set_can_undo(!state.removed.is_empty());
}

fn snapshot(ui: &AccountsWindow, path: &Path) -> Result<(), Box<dyn std::error::Error>> {
    let pixels = ui.window().take_snapshot()?;
    let width = pixels.width();
    let height = pixels.height();
    let size = width * height * 4;
    let mut header = Vec::with_capacity(54);
    header.extend(b"BM");
    header.extend((size + 54).to_le_bytes());
    header.extend([0u8; 4]);
    header.extend(54u32.to_le_bytes());
    header.extend(40u32.to_le_bytes());
    header.extend((width as i32).to_le_bytes());
    header.extend((-(height as i32)).to_le_bytes());
    header.extend(1u16.to_le_bytes());
    header.extend(32u16.to_le_bytes());
    header.extend([0u8; 4]);
    header.extend(size.to_le_bytes());
    header.extend([0u8; 16]);
    let mut output = std::io::BufWriter::new(std::fs::File::create(path)?);
    output.write_all(&header)?;
    for pixel in pixels.as_bytes().chunks_exact(4) {
        output.write_all(&[pixel[2], pixel[1], pixel[0], pixel[3]])?;
    }
    output.flush()?;
    Ok(())
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    slint::BackendSelector::new()
        .backend_name("winit".into())
        .renderer_name("software".into())
        .select()?;
    let ui = AccountsWindow::new()?;
    let count = fixture::sample_count();
    let state = Rc::new(RefCell::new(State::new(count)));
    let queue_timer = Rc::new(slint::Timer::default());
    ui.set_dataset_index(if count == 1000 {
        1
    } else if count == 5000 {
        2
    } else {
        0
    });
    sync_ui(&ui, &state.borrow());
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_search_changed(move |text| {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            state.search = text.to_string();
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_sort_changed(move |index| {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            state.sort = index;
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_select_account(move |id, checked| {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            state.select(id, checked);
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_select_visible(move |checked| {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            let ids: Vec<_> = state.visible().iter().map(|a| a.id).collect();
            for id in ids {
                state.select(id, checked);
            }
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_choose_group(move |group| {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            state.group = group.to_string();
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data, timer) = (ui.as_weak(), state.clone(), queue_timer.clone());
        ui.on_change_dataset(move |index| {
            timer.stop();
            let ui = weak.unwrap();
            *data.borrow_mut() = State::new(match index {
                1 => 1000,
                2 => 5000,
                _ => 18,
            });
            ui.set_search_text("".into());
            ui.set_launch_error("".into());
            sync_ui(&ui, &data.borrow());
        });
    }
    {
        let weak = ui.as_weak();
        ui.on_change_theme(move |violet| weak.unwrap().set_violet(violet));
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_add_sample(move || {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            let id = state.accounts.iter().map(|a| a.id).max().unwrap_or(0) + 1;
            let mut a = fixture::accounts(1).remove(0);
            a.id = id;
            a.display = "New sample account".into();
            a.username = format!("sample_account_{id}");
            a.group.clear();
            a.status = "Not checked".into();
            a.balance = None;
            state.accounts.push(a);
            state.feedback = "Sample account added. No real account was changed.".into();
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_refresh_samples(move || {
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            for a in &mut state.accounts {
                if a.status == "Not checked" {
                    a.status = "Ready".into();
                }
            }
            state.feedback =
                "Sample session check finished. Expired samples were kept for inspection.".into();
            sync_ui(&ui, &state);
        });
    }
    {
        let (weak, data, timer) = (ui.as_weak(), state.clone(), queue_timer.clone());
        ui.on_remove_selected(move || {
            timer.stop();
            let ui = weak.unwrap();
            data.borrow_mut().remove_selected();
            sync_ui(&ui, &data.borrow());
        });
    }
    {
        let (weak, data) = (ui.as_weak(), state.clone());
        ui.on_undo_remove(move || {
            let ui = weak.unwrap();
            data.borrow_mut().undo();
            sync_ui(&ui, &data.borrow());
        });
    }
    {
        let (weak, data, timer) = (ui.as_weak(), state.clone(), queue_timer.clone());
        ui.on_launch_samples(move || {
            let ui = weak.unwrap();
            let ids = match data.borrow().validate_launch(
                ui.get_place_id().as_str(),
                ui.get_server_code().as_str(),
                ui.get_mode_index(),
            ) {
                Ok(ids) => ids,
                Err(error) => {
                    ui.set_launch_error(error.into());
                    return;
                }
            };
            ui.set_launch_error("".into());
            data.borrow_mut().begin(ids);
            sync_ui(&ui, &data.borrow());
            let (weak, data, timer_weak) = (ui.as_weak(), data.clone(), Rc::downgrade(&timer));
            timer.start(
                slint::TimerMode::Repeated,
                Duration::from_millis(650),
                move || {
                    let ui = weak.unwrap();
                    data.borrow_mut().advance();
                    sync_ui(&ui, &data.borrow());
                    if !data.borrow().queue_running {
                        if let Some(timer) = timer_weak.upgrade() {
                            timer.stop();
                        }
                    }
                },
            );
        });
    }
    {
        let (weak, data, timer) = (ui.as_weak(), state.clone(), queue_timer.clone());
        ui.on_cancel_queue(move || {
            timer.stop();
            let ui = weak.unwrap();
            let mut state = data.borrow_mut();
            state.cancel();
            state.feedback = "Demo queue cancelled. No game clients were opened.".into();
            sync_ui(&ui, &state);
        });
    }
    if let Some(path) = fixture::argument("--ready-file") {
        slint::Timer::single_shot(Duration::from_millis(400), move || {
            let _ = std::fs::write(&path, b"ready");
        });
    }
    let smoke = std::env::args().any(|arg| arg == "--smoke");
    let capture = fixture::argument("--snapshot");
    let report = fixture::argument("--report");
    if smoke || capture.is_some() {
        let weak = ui.as_weak();
        slint::Timer::single_shot(Duration::from_millis(900), move || {
            let ui = weak.unwrap();
            let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                if smoke {
                    ui.invoke_select_account(1, true);
                    assert_eq!(ui.get_selected_count(), 1);
                    ui.set_search_text("renée".into());
                    ui.invoke_search_changed("renée".into());
                    assert!(ui.get_summary().contains("1 shown"));
                    ui.set_search_text("".into());
                    ui.invoke_search_changed("".into());
                    assert_eq!(ui.get_selected_count(), 1);
                    ui.invoke_remove_selected();
                    assert!(ui.get_can_undo());
                    ui.invoke_undo_remove();
                    assert!(!ui.get_can_undo());
                    ui.invoke_change_theme(true);
                    assert!(ui.get_violet());
                    ui.invoke_change_theme(false);
                    ui.set_place_id("invalid".into());
                    ui.invoke_launch_samples();
                    assert!(!ui.get_launch_error().is_empty());
                    ui.set_place_id("189707".into());
                    ui.invoke_launch_samples();
                    assert!(ui.get_queue_running());
                    ui.invoke_cancel_queue();
                    assert!(!ui.get_queue_running());
                    ui.invoke_select_account(5, true);
                    ui.set_launch_error("".into());
                }
                if let Some(path) = capture {
                    snapshot(&ui, Path::new(&path)).expect("capture native window");
                }
            }));
            if let Some(path) = report {
                let _=std::fs::write(path,serde_json::json!({"passed":result.is_ok(),"renderer":"winit-software","sampleOnly":true}).to_string());
            }
            if result.is_err() {
                std::process::exit(1);
            }
            if smoke {
                let _ = slint::quit_event_loop();
            }
        });
    }
    if let Some(seconds) = fixture::argument("--quit-after").and_then(|arg| arg.parse::<u64>().ok())
    {
        slint::Timer::single_shot(Duration::from_secs(seconds), || {
            let _ = slint::quit_event_loop();
        });
    }
    ui.run()?;
    Ok(())
}
