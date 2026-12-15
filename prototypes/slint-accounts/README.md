<!-- the ducks are plotting a coup -->

# Slint Accounts experiment

Open **Accounts-Slint.exe** to try the native UI. It is a separate Windows x64 executable; it does not replace the current application, read its vault, request passwords or contact Roblox. All accounts are fictional samples.

The layout retains the launch sidebar and account table. Search, sorting, group filters, selection, blue/violet themes, sample checks, reversible removal and a simulated launch queue work. Use the sample-count selector for 18, 1,000 or 5,000 accounts. Launches open no game clients.

The native executable uses Slint 1.18.1 with the Winit software renderer and accessibility support. It does not require WebView2. The `ListView` creates visible row controls on demand instead of creating one control tree for every account.

**Accounts-WebView-Baseline.exe** is an optional comparison UI built with the same Wry and Tao versions as the current application. It uses the same fictional account fixture and a 1080 × 720 logical window. It needs WebView2. The HTML table uses pages of at most 25 rows.

This experiment contains the Accounts screen, not a migration of the production vault, browser login, local API or password manager. Those parts are deliberately outside the memory comparison. There are no hidden real-account operations behind the sample controls.

## Build

From this folder, with the Rust Windows toolchain and Windows build tools installed:

```powershell
./build.ps1
```

This builds both comparison executables into this folder. For just the native app:

```powershell
./build.ps1 -NativeOnly
```

Cargo outputs go to the main project's ignored `target/slint-accounts` folder. Dependencies are locked. The main application's source and executable are not rebuilt by these commands.

## Measure

Close any manually opened copies of the experiment, then run:

```powershell
./measure.ps1
```

The script opens and closes only its own sample windows. It compares three runs per renderer with 18 and 1,000 accounts, waits for each UI to render, settles for five seconds and samples the whole process tree five times. It records private committed memory, working set, process count and approximate idle CPU usage.

Output is written to `verification/memory.json`. Temporary WebView profiles are created inside the verification folder and removed after their trial. Process identity is checked before terminating an experiment process.

Private bytes are committed memory, not resident RAM. Working-set sums may double-count shared pages, and GPU allocations are not included. The result compares these two UI prototypes, not a fully migrated application. It does not measure the memory cost of opening Roblox sign-in windows.

The measurement details and observed results are recorded separately in `RESULTS.md`.
