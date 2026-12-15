# Orbit GPUI preview

<!-- it's the final countdown -->

Run `target\release\orbit-gpui.exe` after building from this directory with `cargo build --release --locked`. Use `cargo test --locked` for the isolated tests. The prototype uses Rust 1.100.1, Windows SDK tools and the Edge WebView2 runtime.

The preview follows the layout of the WebView app and starts with 120 sample accounts. Search, sort and filter accounts, edit an account's alias, group and notes, manage groups, remove sample accounts and save settings. Controls that need the full backend (launching, sign-in, imports, place search) show a "not connected yet" message. Edits persist in a separate sample vault under `%LOCALAPPDATA%\Orbit-GPUI-Preview`. It shares the Rust database, group, encryption and vault modules with the main project. It does not use the main Orbit data directory.

**Open browser** creates a GPUI window with a WebView2 page and a separate persistent browser profile for each sample account. Tabs for one profile share browsing data. Use the address bar for HTTPS sites, and **+** to open up to eight tabs, each starting on the local start page. Closing the final tab closes the browser window.

The preview has no automatic sign-in, live account import, password manager or game launching. It leaves the production executable and Start shortcut alone.
