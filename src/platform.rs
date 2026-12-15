use crate::limits::*;
use std::sync::mpsc::{Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::{
    CloseHandle, FILETIME, HANDLE, HWND, LPARAM, RECT, WAIT_ABANDONED, WAIT_OBJECT_0,
};
use windows::Win32::System::Diagnostics::ToolHelp::{
    CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS,
};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PCWSTR, PWSTR, w};

pub const PLAYER: &str = "RobloxPlayerBeta";

#[derive(Clone, PartialEq)]
pub struct ProcessIdentity {
    pub id: u32,
    pub started: u64,
    pub name: String,
}

#[repr(C)]
struct UnicodeString {
    length: u16,
    max: u16,
    buffer: *mut u16,
}

#[link(name = "ntdll")]
unsafe extern "system" {
    fn NtQueryInformationProcess(
        handle: HANDLE,
        class: u32,
        buffer: *mut core::ffi::c_void,
        length: u32,
        returned: *mut u32,
    ) -> i32;
}

pub struct Owned {
    handle: HANDLE,
    pub id: u32,
}

impl Drop for Owned {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseHandle(self.handle);
        }
    }
}

fn filetime(ft: FILETIME) -> u64 {
    ((ft.dwHighDateTime as u64) << 32) | ft.dwLowDateTime as u64
}

fn started(handle: HANDLE) -> Option<u64> {
    unsafe {
        let (mut c, mut e, mut k, mut u) = (
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
            FILETIME::default(),
        );
        GetProcessTimes(handle, &mut c, &mut e, &mut k, &mut u).ok()?;
        Some(filetime(c))
    }
}

fn image_name(handle: HANDLE) -> Option<String> {
    unsafe {
        let mut buf = [0u16; 1024];
        let mut len = buf.len() as u32;
        QueryFullProcessImageNameW(
            handle,
            PROCESS_NAME_WIN32,
            PWSTR(buf.as_mut_ptr()),
            &mut len,
        )
        .ok()?;
        let path = String::from_utf16_lossy(&buf[..len as usize]);
        let file = path.rsplit('\\').next()?.to_string();
        Some(file.strip_suffix(".exe").unwrap_or(&file).to_string())
    }
}

pub fn open_owned(pid: u32, started_at: u64, name: &str) -> Option<Owned> {
    if name != PLAYER {
        return None;
    }
    unsafe {
        let handle = OpenProcess(
            PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | PROCESS_SYNCHRONIZE,
            false,
            pid,
        )
        .ok()?;
        let owned = Owned { handle, id: pid };
        if WaitForSingleObject(handle, 0) == WAIT_OBJECT_0 {
            return None;
        }
        if started(handle) == Some(started_at) && image_name(handle).as_deref() == Some(PLAYER) {
            Some(owned)
        } else {
            None
        }
    }
}

pub fn is_running(pid: Option<u32>, started_at: Option<u64>, name: &str) -> bool {
    match (pid, started_at) {
        (Some(p), Some(s)) if name == PLAYER => unsafe {
            // Observation must not require permission to terminate the client.
            let handle = match OpenProcess(
                PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE,
                false,
                p,
            ) {
                Ok(handle) => handle,
                Err(e) => {
                    return e.code()
                        != windows::Win32::Foundation::ERROR_INVALID_PARAMETER.to_hresult();
                }
            };
            let process = Owned { handle, id: p };
            WaitForSingleObject(process.handle, 0) != WAIT_OBJECT_0
                && started(process.handle).is_none_or(|actual| actual == s)
        },
        _ => false,
    }
}

pub fn stop(pid: Option<u32>, started_at: Option<u64>, name: &str) -> bool {
    let (Some(p), Some(s)) = (pid, started_at) else {
        return false;
    };
    match open_owned(p, s, name) {
        Some(o) => unsafe {
            TerminateProcess(o.handle, 1).is_ok()
                && WaitForSingleObject(o.handle, 1500) == WAIT_OBJECT_0
        },
        None => false,
    }
}

fn command_line(handle: HANDLE) -> Option<String> {
    unsafe {
        let mut buffer = vec![0u8; 65536];
        let mut returned = 0u32;
        if NtQueryInformationProcess(
            handle,
            60,
            buffer.as_mut_ptr() as *mut _,
            buffer.len() as u32,
            &mut returned,
        ) != 0
        {
            return None;
        }
        let s = &*(buffer.as_ptr() as *const UnicodeString);
        if s.buffer.is_null() {
            return None;
        }
        Some(String::from_utf16_lossy(std::slice::from_raw_parts(
            s.buffer,
            (s.length / 2) as usize,
        )))
    }
}

fn tracker_matches(cmd: &str, tracker: &str) -> bool {
    let lower = cmd.to_ascii_lowercase();
    for marker in ["-b ", "browsertrackerid:"] {
        let mut from = 0;
        while let Some(pos) = lower[from..].find(marker) {
            let start = from + pos + marker.len();
            if let Some(rest) = lower[start..].strip_prefix(tracker) {
                if rest.is_empty() || rest.starts_with(|c: char| c.is_whitespace() || c == '+') {
                    return true;
                }
            }
            from = start;
        }
    }
    false
}

pub fn find(tracker: &str) -> Option<ProcessIdentity> {
    if tracker.is_empty() {
        return None;
    }
    unsafe {
        let snapshot = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0).ok()?;
        let mut entry = PROCESSENTRY32W {
            dwSize: size_of::<PROCESSENTRY32W>() as u32,
            ..Default::default()
        };
        let mut found = None;
        if Process32FirstW(snapshot, &mut entry).is_ok() {
            loop {
                let exe = String::from_utf16_lossy(
                    &entry.szExeFile[..entry.szExeFile.iter().position(|c| *c == 0).unwrap_or(0)],
                );
                if exe.eq_ignore_ascii_case("RobloxPlayerBeta.exe") {
                    if let Ok(handle) = OpenProcess(
                        PROCESS_QUERY_LIMITED_INFORMATION,
                        false,
                        entry.th32ProcessID,
                    ) {
                        let owned = Owned {
                            handle,
                            id: entry.th32ProcessID,
                        };
                        if let (Some(cmd), Some(start)) =
                            (command_line(owned.handle), started(owned.handle))
                        {
                            if tracker_matches(&cmd, tracker) {
                                found = Some(ProcessIdentity {
                                    id: owned.id,
                                    started: start,
                                    name: PLAYER.into(),
                                });
                            }
                        }
                    }
                }
                if found.is_some() || Process32NextW(snapshot, &mut entry).is_err() {
                    break;
                }
            }
        }
        let _ = CloseHandle(snapshot);
        found
    }
}

fn main_window(pid: u32) -> Option<HWND> {
    struct Search {
        pid: u32,
        hwnd: Option<HWND>,
    }
    unsafe extern "system" fn each(hwnd: HWND, lparam: LPARAM) -> BOOL {
        unsafe {
            let search = &mut *(lparam.0 as *mut Search);
            let mut owner = 0u32;
            GetWindowThreadProcessId(hwnd, Some(&mut owner));
            if owner == search.pid
                && IsWindowVisible(hwnd).as_bool()
                && GetWindow(hwnd, GW_OWNER)
                    .map(|h| h.0.is_null())
                    .unwrap_or(true)
            {
                search.hwnd = Some(hwnd);
                return BOOL(0);
            }
            BOOL(1)
        }
    }
    let mut search = Search { pid, hwnd: None };
    unsafe {
        let _ = EnumWindows(Some(each), LPARAM(&mut search as *mut _ as isize));
    }
    search.hwnd
}

pub fn capture_window(pid: u32) -> Option<String> {
    let hwnd = main_window(pid)?;
    let mut r = RECT::default();
    unsafe {
        GetWindowRect(hwnd, &mut r).ok()?;
    }
    (r.right > r.left && r.left > OFFSCREEN_X).then(|| {
        format!(
            "{},{},{},{}",
            r.left,
            r.top,
            r.right - r.left,
            r.bottom - r.top
        )
    })
}

pub fn restore_window(pid: u32, text: &str) {
    let n: Vec<i32> = text.split(',').filter_map(|p| p.parse().ok()).collect();
    if n.len() != 4 || n[2] < MIN_WINDOW || n[3] < MIN_WINDOW {
        return;
    }
    if let Some(hwnd) = main_window(pid) {
        unsafe {
            let _ = MoveWindow(hwnd, n[0], n[1], n[2], n[3], true);
        }
    }
}

pub fn start_protocol(url: &str) -> Result<(), String> {
    let wide: Vec<u16> = url.encode_utf16().chain(std::iter::once(0)).collect();
    unsafe {
        let r = ShellExecuteW(
            None,
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
        if (r.0 as isize) <= 32 {
            return Err("Windows could not start the Roblox player. Is Roblox installed?".into());
        }
    }
    Ok(())
}

pub fn open_url(url: &str) -> Result<(), String> {
    start_protocol(url)
}

pub struct MultiInstanceGuard {
    stop: Option<Sender<()>>,
    worker: Option<std::thread::JoinHandle<()>>,
}

impl MultiInstanceGuard {
    pub fn start() -> Result<Self, String> {
        let (ready_tx, ready_rx) = channel::<Result<(), String>>();
        let (stop_tx, stop_rx) = channel::<()>();
        let worker = std::thread::Builder::new().name("orbit-multi-instance".into()).spawn(move || {
            let mut held: Vec<HANDLE> = vec![];
            let result = (|| unsafe {
                for name in [w!("ROBLOX_singletonMutex"), w!("ROBLOX_singletonEvent")] {
                    let handle = CreateMutexW(None, false, name).map_err(|_| "Multi-instance is not ready. Close all Roblox clients and other multi-instance managers, then save Settings again before launching Roblox.".to_string())?;
                    let wait = WaitForSingleObject(handle, 0);
                    if wait != WAIT_OBJECT_0 && wait != WAIT_ABANDONED { let _ = CloseHandle(handle); return Err("Multi-instance is not ready. Close all Roblox clients and other multi-instance managers, then save Settings again before launching Roblox.".to_string()); }
                    held.push(handle);
                }
                Ok(())
            })();
            let ok = result.is_ok();
            let _ = ready_tx.send(result);
            if ok { let _ = stop_rx.recv(); }
            unsafe { for h in held.into_iter().rev() { let _ = ReleaseMutex(h); let _ = CloseHandle(h); } }
        }).map_err(|e| e.to_string())?;
        match ready_rx.recv_timeout(Duration::from_secs(MULTI_WAIT_SECS)) {
            Ok(Ok(())) => Ok(Self {
                stop: Some(stop_tx),
                worker: Some(worker),
            }),
            Ok(Err(e)) => {
                let _ = worker.join();
                Err(e)
            }
            Err(_) => Err("Multi-instance could not start. Restart Orbit and try again.".into()),
        }
    }
}

impl Drop for MultiInstanceGuard {
    fn drop(&mut self) {
        if let Some(tx) = self.stop.take() {
            let _ = tx.send(());
        }
        if let Some(w) = self.worker.take() {
            let _ = w.join();
        }
    }
}
