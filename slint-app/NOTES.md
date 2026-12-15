<!-- one small step for man, one giant leap for my lunch break -->

# Native app implementation

Separate package; shares existing backend modules through path imports. Main dashboard uses Slint software rendering. Auxiliary WebView windows run on their own Windows UI thread and start only on demand. Both app versions share the original per-user single-instance mutex and vault directory. Verification always uses a fresh temporary vault and a different mutex.

Verification uses a fresh encrypted fixture vault and a separate mutex. No automated check interacts with real credentials or live Roblox sessions.

Implementation details:
- Stable native account models preserve selection and table position across background pushes.
- Request generations prevent stale replies from closing a newer form or replacing newer search results.
- Settings drafts survive background snapshots and failed saves; saving a revision does not clear later edits.
- Tao auxiliary windows use their own Windows class name. The default class name collides with winit and caused an access violation during the first integration test.
- The auxiliary thread uses `run_return` for orderly shutdown and joins before the final encrypted save.
- The existing per-user mutex prevents both versions from writing the shared vault concurrently.

Sharing: the dashboard uses Slint; browser sign-in, password management and import-review windows still require WebView2 on demand. This is not an entirely WebView-free application.

The earlier sample-only memory comparison does not measure this full app. No full-app idle-memory claim is made here.


## Verified 2026-11-01

- Release build succeeded with the locked dependency set and software renderer. The six existing AES API deprecation warnings remain in the shared backend.
- 29 unit tests passed; no failures. Two explicit manual/scratch-vault tests remained ignored.
- Nine native integration checks passed: fixture loading; group creation/assignment; account edit/custom-field preservation; settings drafts across state pushes; drafts after a rejected save; group deletion/ungrouping; table scroll retention; encrypted save/reload/removal; on-demand auxiliary review IPC and shutdown.
- Native Accounts and Settings snapshots were inspected. Headers and row actions align; settings remain scrollable.
- Verification used synthetic data in a temporary vault, which was removed on exit. No real sign-in, account refresh or Roblox game launch was attempted.
- The packaged executable exactly matches the verified release binary. No literal local user-profile path was found in its UTF-8/UTF-16 byte scan.
- Recorded hashes of the original root manifest, lockfile, executable, app backend, UI host and main entry point are unchanged.
- Build artifacts and verification captures are covered by `.gitignore`.

Raw reports and captures stay in the ignored `verification/` directory. Close the WebView app before starting the native app against the shared user vault.

## Reference layout comparison

Matched the supplied WebView reference with a 52px underline-tab header, 268px sidebar, fixed 32px launch inputs, compact group rows, a 43px account table with initials and Last used, visible import/export and status/session refresh controls, per-account row menus, account counts and saved-place shortcuts. Kept the global bottom status bar removed. Native input controls remain Slint widgets.

The packaged release passed ten isolated integration checks, including the new sidebar counters/recent-place selection and per-row menu targeting. All 29 unit tests passed (two existing manual/scratch tests ignored). Accounts and Settings captures were inspected. Original WebView files still match their recorded hashes. Verification used fixture data only.

## Text rendering

The default renderer is now `skia-software`. It retains CPU rendering while using Skia's Windows font rasterization. The previous swash-based Slint software renderer can be selected with `--renderer software`. Font sizes and layout were kept; missing refresh symbols were replaced by vector paths.

Skia's published Windows binaries use the shared Microsoft C++ runtime. The build script explicitly selects `-crt-static`; the repository's original app configuration remains untouched. Without that override, rust-skia requests a nonexistent static-runtime archive and falls back to a source build requiring LLVM. Use the native build script for builds and tests. The Visual C++ x64 runtime was already installed on the test PC.

Both renderer modes passed all ten isolated integration checks. Skia also passed at 125% scaling, with the reported scale factor verified. The 29 unit tests passed; the existing two manual/scratch tests remained ignored. Enlarged captures were compared for small text and the full layout was inspected. These checks do not promise that the renderer matches browser ClearType exactly on every display.

Idle comparison: one synthetic 18-account run per renderer, six samples while the verifier paused before its actions and before any WebView opened. Within-run median private committed memory: software 64.20 MiB, Skia 81.06 MiB. Working sets: 31.70 MiB and 65.08 MiB respectively. Both had zero child processes during the samples. This compares two modes in the same full-app executable, not the earlier sample-only prototype. It is a short local comparison rather than a broad benchmark.
