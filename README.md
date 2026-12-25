# Orbit (Rust)

A Rust rewrite of Orbit, the Roblox multi-account manager. One 3 MB `Orbit.exe`, no .NET runtime. It reads the existing C# data (`%LOCALAPPDATA%\Orbit`: `vault.dat`, `logins.dat`, `backup-policy.dat`) and writes the same formats, so either build can open the other's files.

Build a release with `./build.ps1` (or `cargo build --release` for a local build). Test with `cargo test`. Set `ORBIT_DATA_DIR` to run against a scratch folder.

## Layout

| File | Owns |
| --- | --- |
| `models.rs` | Account, Settings, Game, Database; `clean_cookie`, `redact`, `trusted_origin` |
| `crypto.rs` | DPAPI, AES-256-GCM + PBKDF2 sealed files, atomic writes |
| `vault.rs` | account vault, backups, merge |
| `creds.rs` | saved logins, matching rules, encrypted export |
| `roblox.rs` | Roblox HTTP API; bounded Roblox website redirects when resolving private invites |
| `launch.rs` | launch queue, relaunch, process association |
| `platform.rs` | process identity, windows, protocol launch, singleton mutexes |
| `control.rs` | local API and Nexus WebSocket |
| `refresh.rs` | queued session refresh |
| `backups.rs` | scheduled encrypted backups |
| `legacy.rs`, `csv.rs` | account / password imports |
| `ui.rs`, `assets.rs` | windows (wry/tao), IPC, embedded pages |
| `app.rs` | the state owner: every write to accounts, settings and activity goes through `App` |
| `limits.rs` | named structural bounds and default tuning values |

## State owners

`App.inner` serializes access to the vault, saved logins and application state. Browser windows own their pending validation and autofill tasks; closing a window cancels them.

## Changes from the C# build

- Removing an account also deletes its browser profiles.
- Nexus sockets have one writer task each, so pongs and commands can't collide.
- Launch tickets are character-checked before they enter the protocol URL.
- The API token is cleared from the clipboard after 30 seconds if unchanged.
- `SavedLogin` never prints its password in debug output.
- Imports keep a saved session unless it has expired. Orbit backups also restore games and groups, and restore settings into an empty vault (never the local API switch or token).
- Imports validate accounts and selected passwords before writing either store. The two files use separate atomic writes, rather than a cross-file transaction.

## Accounts and launching

The sidebar holds launch settings and group filters. Add account, Import accounts and Export accounts sit above the table, with Check statuses and Refresh expired sessions beside the search. Select accounts in the table, choose a place and launch mode in the sidebar, then press Launch. Edit account, Open browser, Stop selected and Remove from Orbit appear below the table when they apply to the selection. Use the plus beside Groups to create or manage groups. Any group, including Default, can be deleted without deleting its accounts. Accounts without a group stay ungrouped; when no groups exist, the sidebar shows only No group. Account options let you assign an account to a group.

Private server mode accepts a full Roblox server invite, including `/share?code=...&type=Server`, an older game invite, a numeric link code, or a server access code. Enter the experience's place ID as well. Orbit resolves the invite for each selected account before requesting its launch ticket. An account still needs permission to join, and the invite must be current.

The account browser has a tab strip, a new-tab button, and a website address bar. Enter a link and press Enter or Go; use the tab close buttons to close pages. Links that request a new window open as tabs. Tabs in one account window share that account's browser profile. Back, Forward and Reload apply to the active tab.

Open browser validates the selected account's saved session, replaces stale login cookies in its isolated profile, and confirms which account Roblox reports on the page. Expired sessions show an error and need Refresh sign-in; Roblox may require manual verification.

## UI tests

The layout checks run against synthetic data in Microsoft Edge, without Roblox requests:

```powershell
cd ui-tests
npm ci
npm run test:layout
```

They cover selection, searching, group filters, state updates, launch drafts, group management and narrow layouts. Screenshots are written to the ignored `ui-tests/screenshots` directory.

The existing native-window scripts in `ui-tests/` use a scratch vault and WebView2's debugging port. Normal Rust tests use synthetic files. The test that reads copies of local C# vaults is opt-in: `cargo test reads_the_existing_csharp_vault_when_present -- --ignored`.

## Runtime requirements

Orbit needs Windows x64 and the Microsoft WebView2 Runtime. It does not need .NET. Accounts and passwords stay in their existing encrypted files under `%LOCALAPPDATA%\Orbit`.

The latest UI and regression checks do not submit real Roblox passwords or launch game clients. Live autofill, game launching, multi-instance and window restore still need testing against Roblox.
