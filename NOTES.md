<!-- don't stop me now -->

# Session and private-server fixes (2026-12-15)

The WebView app previously put the entire private-server input into `linkCode` and never resolved `accessCode`. Inputs now distinguish numeric invitation codes, 32-character share identifiers and hyphenated UUID access codes. Full invite URLs are parsed, checked against the requested place, and resolved using the selected account. Private-page redirects are bounded and restricted to Roblox's HTTPS website hosts. Resolution happens before requesting the short-lived game ticket. A failed resolution stops the launch; it does not fall back to a public server.

Wry's Windows cookie conversion calls `Cookie::domain()`, which removes the leading dot. WebView2 treats that domain differently from `.roblox.com`. Account browser authentication now uses its native cookie manager to preserve the domain scope. Existing login cookies are removed across host/domain and path variants. Cookie writes propagate asynchronously, so installation is confirmed on both the website and users API before navigation, with a two-second bound.

Browser opening validates the saved session's user ID before opening the window. Open and cookie failures reach the requesting UI. Existing browser windows reinstall the current saved session when reopened. A page-generation counter discards stale identity callbacks. A mismatching Roblox page is cleared, and verification/login pages show an explicit status rather than claiming the selected account is signed in.

Checks: 31 Rust tests passed, with the two existing optional local-vault/scratch tests ignored. The browser regression uses a hidden, isolated WebView2 profile with fictional cookies; it covers old domain, host-only and path cookies, cross-subdomain scope, replacement and preservation of unrelated cookies. Invite fixtures cover URL types, access/link code construction, place mismatch, untrusted hosts and malformed inputs. All 28 existing browser layout checks passed and app.js passed Node's syntax check.

No real account cookies, passwords or private invites were read for these tests. Live private-server joining and an authenticated Roblox page still need a user retry with a current invite/session. The repaired executable is `Orbit.exe` at the repository root. The old running copy under `target/release` was left running; the release was staged under `target/session-fix` to avoid replacing a mapped executable.

## Account browser tabs

Account browsing windows now own a vector of content WebViews in one per-account WebContext; the toolbar remains a separate view. Stable tab IDs are mapped to view indices so closing an earlier tab cannot redirect actions to the wrong page. Hidden tabs keep their page state. Closing the last tab resets it to a blank page. New-window requests create a tab in the same profile. The address field accepts HTTP/HTTPS links and defaults bare hosts to HTTPS; account browsing content has no Orbit IPC bridge. Sign-in windows remain single-page and keep their Roblox navigation restriction.

Page/title callbacks identify their tab. Only the active tab drives login-status checks, and only Roblox origins are examined for account identity. The existing page-generation counter rejects stale identity responses after switching tabs. Capture and navigation use the active WebView. The toolbar preserves an address draft while page/title events arrive, and page titles are rendered as text.

All 33 Rust tests passed, including an actual hidden-WebView test that creates, switches and closes tabs, confirms shared selected-account cookies, and verifies that a second account profile has no such cookies. All 36 browser UI checks passed, including the address draft, submission, tab commands, hostile page-title text and a 640px toolbar. Verification used fictional cookies in temporary profiles.
