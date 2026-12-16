# Orbit GPUI

A native GPUI dashboard for Orbit. It runs the same Rust backend as the WebView app (`../src`): the vault, launching, session refresh, saved logins, backups and the local API are shared code. The password manager, import review and Quick Login windows are GPUI too. Only the account browser and the Roblox sign-in window use WebView2.

## Run

`..\build.ps1` builds this app and points the Start menu shortcut at it with `--real-data`. To run it by hand:

```powershell
cargo build --release --locked
```

```powershell
.\target\release\orbit-gpui.exe
```

By default it opens **preview data** in `%LOCALAPPDATA%\Orbit-GPUI-Preview`, seeded with 120 fake accounts. Your Orbit accounts are not touched.

To open your real accounts, close Orbit and then run:

```powershell
.\target\release\orbit-gpui.exe --real-data
```

Both apps read and write the same vault, so they share a lock and refuse to run at the same time on it. Back up `%LOCALAPPDATA%\Orbit` before the first real run.

Preview data is separate, but actions are not simulated: an account you sign into there is a real Roblox session, and launching it launches Roblox.

`ORBIT_GPUI_DATA_DIR` points it at another scratch folder. It will not open the real Orbit folder without `--real-data`.

## Layout

| File | Owns |
| --- | --- |
| `backend.rs` | the backend thread; sends dashboard actions to `App` and receives state |
| `instance.rs` | which data folder is used, and the single-instance lock |
| `state.rs` | typed state snapshot, filtering, sorting, selection |
| `ui/` | pages and dialogs; no direct writes to any store |
| `kit.rs`, `icons.rs` | colours, widgets, icons |

Uses Rust 1.100.1, the Windows SDK tools and the Edge WebView2 Runtime. `cargo test --locked` runs the tests against temporary vaults.
