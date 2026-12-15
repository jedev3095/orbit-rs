<!-- one more attempt (said 400 times) -->

# Accounts / Slint

A separate native frontend for the existing Rust account manager. Run `Accounts-Slint.exe` in this folder. The WebView app remains at `../Orbit.exe`.

The dashboard uses Slint with Skia CPU rendering for smoother small text. It does not require a GPU renderer. The original lightweight renderer remains available with `Accounts-Slint.exe --renderer software`. Accounts, groups, launch controls, experience search, account tools, activity and settings connect to the same Rust backend as the WebView app. Account edits preserve custom fields and relaunch settings. Both versions use the same encrypted vault and saved logins, so close one version before opening the other.

Sign-in, saved-login management, import review and encrypted export/backup dialogs reuse the existing browser host. The executable requires the Microsoft Visual C++ x64 runtime. These auxiliary windows require Microsoft Edge WebView2 Runtime and load only when opened; the main dashboard does not start a WebView. Roblox may still require manual verification during sign-in.

The executable does not contain your accounts. Sharing it does not share the local vault. Windows data protection keeps the local vault tied to your Windows account; use the password-encrypted export option when transferring accounts.

## Build

From the repository, run `./slint-app/build.ps1` (or add `-Test` to run the tests as part of packaging). It writes `slint-app/Accounts-Slint.exe` without replacing the WebView executable. Rust and the Windows C++ build tools are required. Source modules in `../src` remain shared dependencies; this folder alone is not a standalone source distribution.

Run tests with `./slint-app/build.ps1 -Test`, which also applies the shared-runtime compiler settings required by Skia. The executable's `--verify --report <path> --snapshot <path.bmp>` mode uses a new temporary fixture vault and never opens your saved accounts.
