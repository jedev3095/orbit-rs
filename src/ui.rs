use crate::app::{App, Res, UserEvent, WindowRequest};
use crate::assets;
use crate::autofill;
use crate::creds::{self, SavedLogin};
use crate::csv;
use crate::legacy;
use crate::limits::*;
use crate::models::{Account, redact};
use crate::platform;
use crate::quick::{self, QuickLogin};
use serde_json::{Value, json};
use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::PathBuf;
use std::sync::Arc;
use std::time::Duration;
use tao::dpi::{LogicalSize, PhysicalPosition, PhysicalSize};
use tao::event_loop::{EventLoopProxy, EventLoopWindowTarget};
use tao::platform::windows::{IconExtWindows, WindowBuilderExtWindows, WindowExtWindows};
use tao::window::{Window, WindowBuilder, WindowId};
use tokio::runtime::Handle;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;
use webview2_com::Microsoft::Web::WebView2::Win32::{
    COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX, ICoreWebView2_2, ICoreWebView2CookieManager,
};
use windows::core::{HSTRING, Interface};
use wry::WebViewExtWindows;
use wry::http::{Request, Response};
use wry::{NewWindowResponse, PageLoadEvent, Rect, WebContext, WebView, WebViewBuilder};

type Target = EventLoopWindowTarget<UserEvent>;
type Proxy = EventLoopProxy<UserEvent>;
pub type DashboardSink = Box<dyn Fn(&str)>;

const TOOLBAR_H: u32 = 136;
const MAX_BROWSER_TABS: usize = 32;
const FILL_TRIES: u32 = 20;
const FILL_GAP_MS: u64 = 250;
const SUBMIT_GAP_MS: u64 = 200;
const MAX_SECRETS: usize = 4;
const CLIPBOARD_CLEAR_SECS: u64 = 30;
const PROFILE_DELETE_TRIES: u32 = 40;
const PROFILE_DELETE_GAP_MS: u64 = 250;
const DARK_TITLE: u32 = 20;
const SIGN_IN_URL: &str = "https://www.roblox.com/login";
const HOME_URL: &str = "https://www.roblox.com/home";
const ROBLOX_COOKIES: &str = "https://www.roblox.com";

struct BrowserTab {
    id: u64,
    title: String,
    url: String,
}

struct Browser {
    account: Option<Uuid>,
    user_id: Option<i64>,
    refresh: bool,
    credential: Option<Uuid>,
    queued: Option<oneshot::Sender<bool>>,
    saved: bool,
    filling: bool,
    filled: bool,
    capturing: bool,
    auto_scheduled: bool,
    tries: u32,
    attempts: HashSet<String>,
    cancel: CancellationToken,
    close_task: Option<tokio::task::JoinHandle<()>>,
    fill_generation: u64,
    page_generation: u64,
    session_status: Option<(String, String)>,
    tabs: Vec<BrowserTab>,
    active_tab: u64,
    next_tab: u64,
}

impl Drop for Browser {
    fn drop(&mut self) {
        if let Some(task) = self.close_task.take() {
            task.abort();
        }
        self.cancel.cancel();
    }
}

impl Browser {
    fn view_index(&self) -> usize {
        self.tabs
            .iter()
            .position(|t| t.id == self.active_tab)
            .map_or(1, |i| i + 1)
    }

    fn begin_fill(&mut self, credential: Uuid) -> u64 {
        self.credential = Some(credential);
        self.fill_generation += 1;
        self.filling = true;
        self.filled = false;
        self.tries = 0;
        self.fill_generation
    }
    fn fill_active(&self, generation: u64) -> bool {
        self.fill_generation == generation && !self.cancel.is_cancelled()
    }
    fn mark_filled(&mut self, generation: u64) -> bool {
        if !self.fill_active(generation) {
            return false;
        }
        self.filling = false;
        self.filled = true;
        true
    }
    fn is_sign_in(&self) -> bool {
        self.account.is_none() || self.refresh
    }
}

enum Kind {
    Main,
    Passwords {
        target: Option<Uuid>,
        pick: bool,
        owner: Option<WindowId>,
    },
    Review {
        data: Value,
        done: Option<oneshot::Sender<Option<Vec<usize>>>>,
    },
    Quick {
        code: String,
        cancel: CancellationToken,
    },
    Browser(Browser),
}

struct Win {
    views: Vec<WebView>,
    _ctx: Vec<WebContext>,
    window: Window,
    kind: Kind,
}

pub struct Shell {
    app: Arc<App>,
    rt: Handle,
    proxy: Proxy,
    wins: HashMap<WindowId, Win>,
    main: Option<WindowId>,
    dashboard: Option<DashboardSink>,
    /// Pages the dashboard draws itself, by the key it knows them by.
    native: HashMap<WindowId, u64>,
    next_native: u64,
}

fn serve(path: &str) -> Response<Cow<'static, [u8]>> {
    match assets::file(path) {
        Some((bytes, kind)) => Response::builder()
            .header("Content-Type", kind)
            .header("Cache-Control", "no-store")
            .header("X-Content-Type-Options", "nosniff")
            .body(Cow::Borrowed(bytes))
            .unwrap(),
        None => Response::builder()
            .status(404)
            .body(Cow::Borrowed(&b"Not found"[..]))
            .unwrap(),
    }
}

fn result_json(id: &str, r: Res<Value>) -> String {
    match r {
        Ok(data) => json!({ "type": "result", "id": id, "ok": true, "data": data }),
        Err(error) => json!({ "type": "result", "id": id, "ok": false, "error": error }),
    }
    .to_string()
}

fn browser_cookie(token: &str) -> Res<wry::cookie::Cookie<'static>> {
    let token = crate::models::clean_cookie(token)?;
    Ok(wry::cookie::Cookie::build((".ROBLOSECURITY", token))
        .domain(".roblox.com")
        .path("/")
        .http_only(true)
        .secure(true)
        .same_site(wry::cookie::SameSite::Lax)
        .expires(wry::cookie::Expiration::Session)
        .build())
}
fn browser_cookie_manager(site: &WebView) -> windows::core::Result<ICoreWebView2CookieManager> {
    unsafe {
        site.controller()
            .CoreWebView2()?
            .cast::<ICoreWebView2_2>()?
            .CookieManager()
    }
}
fn clear_browser_login(site: &WebView) -> Res<()> {
    let manager = browser_cookie_manager(site)
        .map_err(|_| "The account browser's cookie manager is unavailable.")?;
    let cookies = site
        .cookies()
        .map_err(|_| "Could not read the account browser's cookies.")?;
    let mut deleted = false;
    for cookie in cookies {
        let domain = cookie.domain().unwrap_or("").trim_start_matches('.');
        if cookie.name() == ".ROBLOSECURITY"
            && (domain == "roblox.com" || domain.ends_with(".roblox.com"))
        {
            // Delete both host-only and domain variants; cookie::Cookie::domain() strips the dot.
            for domain in [domain.to_string(), format!(".{domain}")] {
                unsafe {
                    manager.DeleteCookiesWithDomainAndPath(
                        &HSTRING::from(cookie.name()),
                        &HSTRING::from(domain),
                        &HSTRING::from(cookie.path().unwrap_or("/")),
                    )
                }
                .map_err(|_| "Could not remove an old login from the account browser.")?;
                deleted = true;
            }
        }
    }
    // Deletes are asynchronous too: navigating early would send the old login.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    while deleted {
        deleted = false;
        for url in [HOME_URL, "https://users.roblox.com/"] {
            deleted |= site
                .cookies_for_url(url)
                .map_err(|_| "Could not confirm the old login was removed.")?
                .iter()
                .any(|c| c.name() == ".ROBLOSECURITY");
        }
        if deleted {
            if std::time::Instant::now() >= deadline {
                return Err("Could not remove an old login from the account browser.".into());
            }
            std::thread::sleep(Duration::from_millis(20));
        }
    }
    Ok(())
}
fn install_browser_session(site: &WebView, token: &str) -> Res<()> {
    let cookie = browser_cookie(token)?;
    clear_browser_login(site)?;
    // Wry normalizes `.roblox.com` to `roblox.com`, which changes WebView2's cookie scope.
    let install = || -> windows::core::Result<()> {
        unsafe {
            let manager = browser_cookie_manager(site)?;
            let native = manager.CreateCookie(
                &HSTRING::from(cookie.name()),
                &HSTRING::from(cookie.value()),
                &HSTRING::from(".roblox.com"),
                &HSTRING::from("/"),
            )?;
            native.SetIsHttpOnly(true)?;
            native.SetIsSecure(true)?;
            native.SetSameSite(COREWEBVIEW2_COOKIE_SAME_SITE_KIND_LAX)?;
            native.SetExpires(-1.0)?;
            manager.AddOrUpdateCookie(&native)
        }
    };
    install().map_err(|_| "WebView2 could not install the selected account's saved session.")?;
    // Cookie updates reach the network process asynchronously. Confirm both website and API scopes before navigating.
    let deadline = std::time::Instant::now() + Duration::from_secs(2);
    loop {
        let mut ready = true;
        for url in [HOME_URL, "https://users.roblox.com/"] {
            let installed = site
                .cookies_for_url(url)
                .map_err(|_| "Could not confirm the saved session in the account browser.")?;
            let mut auth = installed.iter().filter(|c| c.name() == ".ROBLOSECURITY");
            ready &=
                auth.next().is_some_and(|c| c.value() == cookie.value()) && auth.next().is_none();
        }
        if ready {
            return Ok(());
        }
        if std::time::Instant::now() >= deadline {
            return Err("The account browser did not accept the saved session. Refresh the account's sign-in and retry.".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

fn roblox_url(uri: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "https"
            && u.host_str()
                .is_some_and(|h| h == "roblox.com" || h.ends_with(".roblox.com"))
    })
}

fn browser_address(input: &str) -> Res<String> {
    let input = input.trim();
    if input == "about:blank" || input.is_empty() {
        return Ok("about:blank".into());
    }
    if input.len() > 8192 || input.chars().any(char::is_control) {
        return Err("Enter a valid website address.".into());
    }
    let input = if input.contains("://") {
        input.to_string()
    } else {
        format!("https://{input}")
    };
    let parsed = url::Url::parse(&input).map_err(|_| "Enter a valid website address.")?;
    if !matches!(parsed.scheme(), "https" | "http")
        || parsed.host_str().is_none()
        || !parsed.username().is_empty()
        || parsed.password().is_some()
    {
        return Err("Use an HTTP or HTTPS website address without embedded login details.".into());
    }
    Ok(parsed.to_string())
}
fn browser_navigation(url: &str, external: bool) -> bool {
    url == "about:blank"
        || if external {
            url::Url::parse(url)
                .is_ok_and(|u| matches!(u.scheme(), "https" | "http") && u.host_str().is_some())
        } else {
            roblox_url(url)
        }
}
fn browser_view(
    context: &mut WebContext,
    window: &Window,
    wid: WindowId,
    tab: u64,
    external: bool,
    proxy: Proxy,
) -> Res<WebView> {
    let page = proxy.clone();
    let title = proxy.clone();
    let new = proxy;
    WebViewBuilder::new_with_web_context(context)
        .with_bounds(bounds(window).1)
        .with_devtools(false)
        .with_navigation_handler(move |url| browser_navigation(&url, external))
        .with_new_window_req_handler(move |url, _| {
            if browser_navigation(&url, external) {
                let event = if external {
                    UserEvent::BrowserNewTab(wid, url)
                } else {
                    UserEvent::Navigate(wid, url)
                };
                let _ = new.send_event(event);
            }
            NewWindowResponse::Deny
        })
        .with_on_page_load_handler(move |event, _| {
            if matches!(event, PageLoadEvent::Finished) {
                let _ = page.send_event(UserEvent::BrowserPage(wid, tab));
            }
        })
        .with_document_title_changed_handler(move |text| {
            let _ = title.send_event(UserEvent::BrowserTitle(wid, tab, text));
        })
        .build_as_child(window)
        .map_err(|e| e.to_string())
}

fn dark_title(window: &Window) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DWMWINDOWATTRIBUTE, DwmSetWindowAttribute};
    let on: i32 = 1;
    unsafe {
        let _ = DwmSetWindowAttribute(
            HWND(window.hwnd() as _),
            DWMWINDOWATTRIBUTE(DARK_TITLE as i32),
            &on as *const _ as *const _,
            4,
        );
    }
}

fn bounds(window: &Window) -> (Rect, Rect) {
    let size = window.inner_size();
    let bar = ((TOOLBAR_H as f64) * window.scale_factor()) as u32;
    let top = Rect {
        position: PhysicalPosition::new(0, 0).into(),
        size: PhysicalSize::new(size.width, bar.min(size.height)).into(),
    };
    let body = Rect {
        position: PhysicalPosition::new(0, bar as i32).into(),
        size: PhysicalSize::new(size.width, size.height.saturating_sub(bar)).into(),
    };
    (top, body)
}

/// WebView2 releases a profile folder a moment after its last view closes, so
/// a locked folder is retried. Returns the folders that still could not go.
async fn delete_profiles(mut left: Vec<PathBuf>, attempts: u32) -> Vec<PathBuf> {
    for attempt in 0..attempts {
        if attempt > 0 {
            tokio::time::sleep(Duration::from_millis(PROFILE_DELETE_GAP_MS)).await;
        }
        left.retain(|dir| match std::fs::remove_dir_all(dir) {
            Ok(()) => false,
            Err(e) => e.kind() != std::io::ErrorKind::NotFound,
        });
        if left.is_empty() {
            break;
        }
    }
    left
}

fn leftover_message(left: &[PathBuf]) -> String {
    let paths: Vec<String> = left.iter().map(|p| p.display().to_string()).collect();
    format!(
        "The accounts were removed, but Orbit could not delete some of their browser data, which may still contain a Roblox session. Close Orbit, then delete: {}",
        paths.join(", ")
    )
}

fn pick_file(title: &str, filter: &str, exts: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new()
        .set_title(title)
        .add_filter(filter, exts)
        .pick_file()
}

impl Shell {
    pub fn new(app: Arc<App>, rt: Handle, proxy: Proxy) -> Self {
        Self {
            app,
            rt,
            proxy,
            wins: HashMap::new(),
            main: None,
            dashboard: None,
            native: HashMap::new(),
            next_native: 1,
        }
    }

    /// Lets a native dashboard stand in for the main WebView. `id` is a window
    /// that only identifies the dashboard; replies and state pushes go to `sink`.
    pub fn attach_dashboard(&mut self, id: WindowId, sink: DashboardSink) {
        self.main = Some(id);
        self.dashboard = Some(sink);
    }

    fn native_event(&self, event: Value) {
        if let Some(sink) = self.dashboard.as_ref() {
            sink(&event.to_string());
        }
    }

    /// With a dashboard attached, Orbit's own pages are drawn by it instead of
    /// a WebView. The hidden window only provides the `WindowId` handlers use.
    fn native_window(
        &mut self,
        target: &Target,
        title: &str,
        page: &'static str,
        kind: Kind,
    ) -> Result<WindowId, String> {
        let window = WindowBuilder::new()
            .with_visible(false)
            .build(target)
            .map_err(|e| e.to_string())?;
        let wid = window.id();
        let key = self.next_native;
        self.next_native += 1;
        self.native.insert(wid, key);
        self.wins.insert(
            wid,
            Win {
                views: vec![],
                _ctx: vec![],
                window,
                kind,
            },
        );
        self.native_event(
            json!({ "type": "window", "event": "open", "key": key, "page": page, "title": title }),
        );
        Ok(wid)
    }

    fn native_id(&self, key: u64) -> Option<WindowId> {
        let found = self.native.iter().find(|(_, k)| **k == key);
        found.map(|(wid, _)| *wid)
    }

    pub fn window_call(&mut self, target: &Target, key: u64, body: &str) {
        if let Some(wid) = self.native_id(key) {
            self.ipc(target, wid, body);
        }
    }

    pub fn window_closed(&mut self, key: u64) {
        if let Some(wid) = self.native_id(key) {
            self.close_window(wid);
        }
    }

    pub fn dashboard_call(&mut self, target: &Target, id: String, action: String, p: Value) {
        if let (Some(main), true) = (self.main, self.dashboard.is_some()) {
            self.main_ipc(target, main, id, action, p);
        }
    }

    fn new_window(
        &self,
        target: &Target,
        title: &str,
        size: (f64, f64),
        min: (f64, f64),
    ) -> Result<Window, String> {
        let window = WindowBuilder::new()
            .with_title(title)
            .with_window_icon(
                tao::window::Icon::from_resource(1, Some(PhysicalSize::new(16, 16))).ok(),
            )
            .with_taskbar_icon(
                tao::window::Icon::from_resource(1, Some(PhysicalSize::new(32, 32))).ok(),
            )
            .with_inner_size(LogicalSize::new(size.0, size.1))
            .with_min_inner_size(LogicalSize::new(min.0, min.1))
            .build(target)
            .map_err(|e| e.to_string())?;
        dark_title(&window);
        Ok(window)
    }

    fn builder<'a>(
        &self,
        ctx: &'a mut WebContext,
        wid: WindowId,
        page: &'static str,
    ) -> WebViewBuilder<'a> {
        let px = self.proxy.clone();
        WebViewBuilder::new_with_web_context(ctx)
            .with_initialization_script(assets::BRIDGE)
            .with_custom_protocol("orbit".into(), |_, req: Request<Vec<u8>>| {
                serve(req.uri().path())
            })
            .with_ipc_handler(move |req: Request<String>| {
                if req.body().len() <= MAX_IPC_BYTES
                    && assets::from_page(&req.uri().to_string(), page)
                {
                    let _ = px.send_event(UserEvent::Ipc(wid, req.into_body()));
                }
            })
            .with_navigation_handler(move |u| {
                assets::from_page(&u, page) || u.starts_with("about:")
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_devtools(false)
    }

    fn page_window(
        &mut self,
        target: &Target,
        title: &str,
        size: (f64, f64),
        min: (f64, f64),
        page: &'static str,
        kind: Kind,
    ) -> Result<WindowId, String> {
        if self.dashboard.is_some() {
            return self.native_window(target, title, page, kind);
        }
        let window = self.new_window(target, title, size, min)?;
        let wid = window.id();
        let mut ctx = WebContext::new(Some(self.app.dir.join("WebView")));
        let view = self
            .builder(&mut ctx, wid, page)
            .with_url(assets::url(page))
            .build(&window)
            .map_err(|e| e.to_string())?;
        self.wins.insert(
            wid,
            Win {
                views: vec![view],
                _ctx: vec![ctx],
                window,
                kind,
            },
        );
        Ok(wid)
    }

    pub fn open_main(&mut self, target: &Target) -> Result<(), String> {
        let wid = self.page_window(
            target,
            "orbit",
            (1080.0, 680.0),
            (860.0, 500.0),
            "index.html",
            Kind::Main,
        )?;
        self.main = Some(wid);
        Ok(())
    }

    pub fn post(&self, wid: WindowId, json: &str) {
        if let (true, Some(sink)) = (self.is_main(wid), self.dashboard.as_ref()) {
            return sink(json);
        }
        if let Some(key) = self.native.get(&wid) {
            let message: Value = serde_json::from_str(json).unwrap_or(Value::Null);
            return self.native_event(
                json!({ "type": "window", "event": "message", "key": key, "message": message }),
            );
        }
        if let Some(w) = self.wins.get(&wid) {
            if let Some(v) = w.views.first() {
                let _ = v.evaluate_script(&format!("window.__deliver({json})"));
            }
        }
    }

    fn reply(&self, wid: WindowId, id: &str, r: Res<Value>) {
        self.post(wid, &result_json(id, r));
    }

    fn async_reply<F>(&self, wid: WindowId, id: String, work: F)
    where
        F: std::future::Future<Output = Res<Value>> + Send + 'static,
    {
        let px = self.proxy.clone();
        self.rt.spawn(async move {
            let r = work.await;
            let _ = px.send_event(UserEvent::Post(wid, result_json(&id, r)));
        });
    }

    fn focus(&self, wid: WindowId) {
        if let Some(key) = self.native.get(&wid) {
            return self.native_event(json!({ "type": "window", "event": "focus", "key": key }));
        }
        if let Some(w) = self.wins.get(&wid) {
            w.window.set_minimized(false);
            w.window.set_visible(true);
            w.window.set_focus();
        }
    }

    fn find_where(&self, f: impl Fn(&Kind) -> bool) -> Option<WindowId> {
        self.wins
            .iter()
            .find(|(_, w)| f(&w.kind))
            .map(|(id, _)| *id)
    }

    pub fn close_window(&mut self, wid: WindowId) {
        let Some(mut win) = self.wins.remove(&wid) else {
            return;
        };
        if let Some(key) = self.native.remove(&wid) {
            self.native_event(json!({ "type": "window", "event": "closed", "key": key }));
        }
        match &mut win.kind {
            Kind::Browser(b) => {
                if let Some(tx) = b.queued.take() {
                    let _ = tx.send(b.saved);
                }
            }
            Kind::Review { done, .. } => {
                if let Some(tx) = done.take() {
                    let _ = tx.send(None);
                }
            }
            Kind::Quick { cancel, .. } => cancel.cancel(),
            _ => {}
        }
    }

    fn remove_accounts(&mut self, wid: WindowId, id: String, p: Value) {
        let removed =
            crate::app::ids(&p).and_then(|ids| self.app.remove_accounts(&ids).map(|()| ids));
        let ids = match removed {
            Ok(ids) => ids,
            Err(e) => return self.reply(wid, &id, Err(e)),
        };
        self.close_account_windows(&ids);
        let profiles = self.session_profiles(&ids);
        let app = self.app.clone();
        self.async_reply(wid, id, async move {
            let left = delete_profiles(profiles, PROFILE_DELETE_TRIES).await;
            if left.is_empty() {
                return Ok(Value::Null);
            }
            let message = leftover_message(&left);
            app.log(&message, "error");
            Err(message)
        });
    }

    fn close_account_windows(&mut self, ids: &[Uuid]) {
        let owned: Vec<WindowId> = self
            .wins
            .iter()
            .filter(|(_, w)| {
                matches!(&w.kind, Kind::Browser(b) if b.account.is_some_and(|a| ids.contains(&a)))
            })
            .map(|(wid, _)| *wid)
            .collect();
        for wid in owned {
            self.close_window(wid);
        }
    }

    /// Every profile that can hold a removed account's session. Accounts added
    /// through the browser sign in using the shared `sign-in-new` profile, so
    /// that goes too, unless an Add account window is using it right now.
    fn session_profiles(&self, ids: &[Uuid]) -> Vec<PathBuf> {
        let root = self.app.dir.join("Browsers");
        let mut dirs: Vec<PathBuf> = ids
            .iter()
            .flat_map(|id| {
                let id = id.simple();
                [
                    root.join(id.to_string()),
                    root.join(format!("sign-in-{id}")),
                ]
            })
            .collect();
        let adding = self
            .find_where(|k| matches!(k, Kind::Browser(b) if b.account.is_none()))
            .is_some();
        if !adding {
            dirs.push(root.join("sign-in-new"));
        }
        dirs
    }

    pub fn is_main(&self, wid: WindowId) -> bool {
        self.main == Some(wid)
    }

    pub fn resized(&self, wid: WindowId) {
        if let Some(Win {
            views,
            window,
            kind: Kind::Browser(_),
            ..
        }) = self.wins.get(&wid)
        {
            let (top, body) = bounds(window);
            if let Some(bar) = views.first() {
                let _ = bar.set_bounds(top);
            }
            for content in views.iter().skip(1) {
                let _ = content.set_bounds(body);
            }
        }
    }

    pub fn handle(&mut self, target: &Target, event: UserEvent) {
        match event {
            UserEvent::Push => self.push(),
            UserEvent::Open(request) => {
                if let Err(e) = self.open(target, request) {
                    self.app.log(&e, "error");
                }
            }
            UserEvent::QueuedSignIn {
                account,
                login,
                done,
                cancel,
            } => self.queued_sign_in(target, account, login, done, cancel),
            UserEvent::Review {
                title,
                intro,
                rows,
                accounts,
                done,
            } => self.open_review(target, title, intro, rows, accounts, done),
            UserEvent::OpenBrowser {
                owner,
                request,
                account,
            } => {
                let result = self
                    .open(target, WindowRequest::Browser(account))
                    .map(|_| json!({"accountId":account}));
                self.reply(owner, &request, result);
            }
            UserEvent::BrowserIdentity(wid, generation, user) => {
                self.browser_identity(wid, generation, user)
            }
            UserEvent::AccountAccepted(id) => {
                if !self.app.refresh_running() {
                    if let Some(m) = self.main {
                        self.post(
                            m,
                            &json!({ "type": "accountAccepted", "id": id }).to_string(),
                        );
                    }
                }
            }
            UserEvent::Ipc(wid, body) => self.ipc(target, wid, &body),
            UserEvent::Post(wid, json) => {
                if json.contains("\"type\":\"code\"") {
                    if let Some(c) = serde_json::from_str::<Value>(&json)
                        .ok()
                        .and_then(|v| v["code"].as_str().map(str::to_string))
                    {
                        self.set_quick_code(wid, &c);
                    }
                }
                self.post(wid, &json)
            }
            UserEvent::CloseWindow(wid) => self.close_window(wid),
            UserEvent::Page(wid) => self.page_loaded(wid),
            UserEvent::BrowserPage(wid, tab) => self.browser_page(wid, tab),
            UserEvent::BrowserTitle(wid, tab, title) => {
                if let Some(b) = self.browser_mut(wid) {
                    if let Some(t) = b.tabs.iter_mut().find(|t| t.id == tab) {
                        t.title = title.chars().take(200).collect();
                    }
                }
                self.browser_tabs(wid, false);
            }
            UserEvent::BrowserNewTab(wid, url) => {
                if let Err(error) = self.new_browser_tab(wid, &url) {
                    self.toolbar(wid, json!({"detail":error,"tone":"error"}));
                }
            }

            UserEvent::FillStep(wid, generation) => self.fill_step(wid, generation),
            UserEvent::FillResult(wid, generation, text) => {
                self.fill_result(wid, generation, &text)
            }
            UserEvent::SubmitStep(wid, generation, n) => self.submit_step(wid, generation, n),
            UserEvent::AutoCapture(wid) => self.auto_capture(wid),
            UserEvent::CaptureDone(wid, r) => self.capture_done(wid, r),
            UserEvent::Navigate(wid, url) => {
                if let Some(site) = self.site(wid) {
                    let _ = site.load_url(&url);
                }
            }
            UserEvent::FillWith(wid, id) => self.fill_with(wid, id),
        }
    }

    fn push(&self) {
        if let Some(m) = self.main {
            self.post(
                m,
                &json!({ "type": "state", "data": self.app.state() }).to_string(),
            );
        }
        for (wid, w) in &self.wins {
            if matches!(w.kind, Kind::Passwords { .. }) {
                self.post(*wid, r#"{"type":"changed"}"#);
            }
        }
    }

    fn open(&mut self, target: &Target, request: WindowRequest) -> Result<(), String> {
        match request {
            WindowRequest::Passwords {
                target: acct,
                pick,
                owner,
            } => {
                let title = match acct.and_then(|id| self.app.find(id).ok()) {
                    Some(a) => format!("Refresh @{} — saved logins", a.username),
                    None => "Local password manager — Orbit".into(),
                };
                self.page_window(
                    target,
                    &title,
                    (850.0, 590.0),
                    (680.0, 440.0),
                    "pm.html",
                    Kind::Passwords {
                        target: acct,
                        pick,
                        owner,
                    },
                )?;
            }
            WindowRequest::QuickLogin => {
                if let Some(w) = self.find_where(|k| matches!(k, Kind::Quick { .. })) {
                    self.focus(w);
                    return Ok(());
                }
                let cancel = CancellationToken::new();
                self.page_window(
                    target,
                    "Default browser sign-in — Orbit",
                    (510.0, 320.0),
                    (510.0, 320.0),
                    "quick.html",
                    Kind::Quick {
                        code: String::new(),
                        cancel,
                    },
                )?;
            }
            WindowRequest::SignIn { account, login } => {
                let acct = match account {
                    Some(id) => Some(self.app.find(id)?),
                    None => None,
                };
                let existing = self.find_where(
                    |k| matches!(k, Kind::Browser(b) if b.is_sign_in() && b.account == account),
                );
                if let Some(w) = existing {
                    if account.is_some()
                        && self.app.refresh_running()
                        && self.app.refresh_current() == account
                    {
                        self.focus(w);
                        return Ok(());
                    }
                    if account.is_none() {
                        self.focus(w);
                        return Ok(());
                    }
                    self.close_window(w);
                }
                let refresh = acct.is_some();
                self.open_browser(
                    target,
                    acct,
                    refresh,
                    login,
                    None,
                    self.app.lifetime.child_token(),
                )?;
            }
            WindowRequest::Browser(id) => {
                let acct = self.app.find(id)?;
                if let Some(w) = self.find_where(
                    |k| matches!(k, Kind::Browser(b) if !b.is_sign_in() && b.account == Some(id)),
                ) {
                    if let Some(b) = self.browser_mut(w) {
                        b.page_generation += 1;
                        b.session_status = None;
                    }
                    let site = self
                        .site(w)
                        .ok_or("The account browser is no longer available.")?;
                    install_browser_session(site, &acct.security_token)?;
                    site.load_url(HOME_URL)
                        .map_err(|_| "The account browser could not open Roblox.")?;
                    self.focus(w);
                    return Ok(());
                }
                self.open_browser(
                    target,
                    Some(acct),
                    false,
                    None,
                    None,
                    self.app.lifetime.child_token(),
                )?;
            }
        }
        Ok(())
    }

    fn open_browser(
        &mut self,
        target: &Target,
        account: Option<Account>,
        refresh: bool,
        credential: Option<Uuid>,
        queued: Option<oneshot::Sender<bool>>,
        cancel: CancellationToken,
    ) -> Result<WindowId, String> {
        let sign_in = account.is_none() || refresh;
        let title = match (&account, queued.is_some()) {
            (None, _) => "Add account — Orbit".to_string(),
            (Some(a), true) => format!("@{} — Refresh expired accounts", a.username),
            (Some(a), false) => format!("@{} — Orbit browser", a.username),
        };
        let window = self.new_window(target, &title, (1050.0, 820.0), (640.0, 480.0))?;
        let wid = window.id();
        let profile = match (&account, sign_in) {
            (Some(a), true) => format!("sign-in-{}", a.id.simple()),
            (Some(a), false) => a.id.simple().to_string(),
            (None, _) => "sign-in-new".into(),
        };
        let dir = self.app.dir.join("Browsers").join(profile);
        let mut tool_ctx = WebContext::new(Some(self.app.dir.join("WebView")));
        let mut site_ctx = WebContext::new(Some(dir));
        let (top, _) = bounds(&window);
        let bar = self
            .builder(&mut tool_ctx, wid, "toolbar.html")
            .with_url(assets::url("toolbar.html"))
            .with_bounds(top)
            .build_as_child(&window)
            .map_err(|e| e.to_string())?;
        let site = browser_view(&mut site_ctx, &window, wid, 1, !sign_in, self.proxy.clone())?;
        if sign_in {
            clear_browser_login(&site)?;
        } else if let Some(a) = &account {
            install_browser_session(&site, &a.security_token)?;
        }
        site.load_url(if sign_in { SIGN_IN_URL } else { HOME_URL })
            .map_err(|_| "The account browser could not open Roblox.")?;
        let user_id = account.as_ref().map(|a| a.user_id);
        let browser = Browser {
            account: account.as_ref().map(|a| a.id),
            user_id,
            refresh,
            credential,
            queued,
            saved: false,
            filling: false,
            filled: false,
            capturing: false,
            auto_scheduled: false,
            tries: 0,
            attempts: HashSet::new(),
            cancel,
            close_task: None,
            fill_generation: 0,
            page_generation: 0,
            session_status: None,
            tabs: vec![BrowserTab {
                id: 1,
                title: "Roblox".into(),
                url: if sign_in {
                    SIGN_IN_URL.into()
                } else {
                    HOME_URL.into()
                },
            }],
            active_tab: 1,
            next_tab: 2,
        };
        self.wins.insert(
            wid,
            Win {
                views: vec![bar, site],
                _ctx: vec![tool_ctx, site_ctx],
                window,
                kind: Kind::Browser(browser),
            },
        );
        Ok(wid)
    }

    fn queued_sign_in(
        &mut self,
        target: &Target,
        account: Uuid,
        login: Uuid,
        done: oneshot::Sender<bool>,
        cancel: CancellationToken,
    ) {
        let name = self
            .app
            .find(account)
            .map(|a| a.username)
            .unwrap_or_default();
        if self
            .find_where(
                |k| matches!(k, Kind::Browser(b) if b.is_sign_in() && b.account == Some(account)),
            )
            .is_some()
        {
            self.app.log(
                &format!("Skipped queue sign-in for @{name}: its sign-in window is already open."),
                "warning",
            );
            let _ = done.send(false);
            return;
        }
        if cancel.is_cancelled() {
            let _ = done.send(false);
            return;
        }
        let Ok(acct) = self.app.find(account) else {
            let _ = done.send(false);
            return;
        };
        let wid = match self.open_browser(
            target,
            Some(acct),
            true,
            Some(login),
            Some(done),
            cancel.child_token(),
        ) {
            Ok(wid) => wid,
            Err(error) => {
                self.app.log(&error, "error");
                return;
            }
        };
        let px = self.proxy.clone();
        let task = self.rt.spawn(async move {
            cancel.cancelled().await;
            let _ = px.send_event(UserEvent::CloseWindow(wid));
        });
        if let Some(browser) = self.browser_mut(wid) {
            browser.close_task = Some(task);
        }
    }

    fn open_review(
        &mut self,
        target: &Target,
        title: String,
        intro: String,
        rows: Vec<Value>,
        accounts: bool,
        done: oneshot::Sender<Option<Vec<usize>>>,
    ) {
        let data = json!({ "title": title, "intro": intro, "rows": rows, "accounts": accounts });
        if let Err(e) = self.page_window(
            target,
            "Review import — Orbit",
            (1000.0, 570.0),
            (760.0, 440.0),
            "review.html",
            Kind::Review {
                data,
                done: Some(done),
            },
        ) {
            self.app.log(&e, "error");
        }
    }

    fn toolbar(&self, wid: WindowId, msg: Value) {
        let mut m = msg;
        m["type"] = json!("toolbar");
        self.post(wid, &m.to_string());
    }

    fn browser_mut(&mut self, wid: WindowId) -> Option<&mut Browser> {
        match self.wins.get_mut(&wid) {
            Some(Win {
                kind: Kind::Browser(b),
                ..
            }) => Some(b),
            _ => None,
        }
    }

    fn site(&self, wid: WindowId) -> Option<&WebView> {
        self.wins.get(&wid).and_then(|w| match &w.kind {
            Kind::Browser(b) => w.views.get(b.view_index()),
            _ => None,
        })
    }

    fn browser_tabs(&self, wid: WindowId, focus_address: bool) {
        let Some(Win {
            kind: Kind::Browser(b),
            ..
        }) = self.wins.get(&wid)
        else {
            return;
        };
        let tabs: Vec<_> = b
            .tabs
            .iter()
            .map(|t| json!({"id":t.id,"title":t.title,"url":t.url}))
            .collect();
        let url = b
            .tabs
            .iter()
            .find(|t| t.id == b.active_tab)
            .map(|t| t.url.as_str())
            .unwrap_or("");
        self.toolbar(wid,json!({"tabs":tabs,"activeTab":b.active_tab,"url":url,"canTabs":!b.is_sign_in(),"focusAddress":focus_address}));
        if focus_address {
            if let Some(view) = self.wins.get(&wid).and_then(|w| w.views.first()) {
                let _ = view.focus();
            }
        }
    }
    fn browser_page(&mut self, wid: WindowId, tab: u64) {
        let Some(w) = self.wins.get_mut(&wid) else {
            return;
        };
        let Kind::Browser(b) = &mut w.kind else {
            return;
        };
        let Some(index) = b.tabs.iter().position(|t| t.id == tab) else {
            return;
        };
        if let Some(url) = w.views.get(index + 1).and_then(|v| v.url().ok()) {
            b.tabs[index].url = url;
        }
        let active = b.active_tab == tab;
        self.browser_tabs(wid, false);
        if active {
            self.page_loaded(wid);
        }
    }
    fn new_browser_tab(&mut self, wid: WindowId, input: &str) -> Res<()> {
        let url = browser_address(input)?;
        let proxy = self.proxy.clone();
        let w = self.wins.get_mut(&wid).ok_or("The browser has closed.")?;
        let Kind::Browser(b) = &mut w.kind else {
            return Err("Not an account browser.".into());
        };
        if b.is_sign_in() {
            return Err("Finish signing in before opening account-browser tabs.".into());
        }
        if b.tabs.len() >= MAX_BROWSER_TABS {
            return Err("Close a tab before opening another (32 tabs per window).".into());
        }
        let id = b.next_tab;
        let context = w
            ._ctx
            .get_mut(1)
            .ok_or("The account browser profile is unavailable.")?;
        let view = browser_view(context, &w.window, wid, id, true, proxy)?;
        view.load_url(&url)
            .map_err(|_| "The new tab could not open that address.")?;
        for old in w.views.iter().skip(1) {
            let _ = old.set_visible(false);
        }
        b.next_tab += 1;
        b.active_tab = id;
        b.page_generation += 1;
        b.session_status = None;
        b.tabs.push(BrowserTab {
            id,
            title: if url == "about:blank" {
                "New tab".into()
            } else {
                url.clone()
            },
            url: url.clone(),
        });
        w.views.push(view);
        self.browser_tabs(wid, url == "about:blank");
        self.toolbar(wid, json!({"status":"","detail":"","tone":""}));
        Ok(())
    }
    fn select_browser_tab(&mut self, wid: WindowId, id: u64) -> Res<()> {
        let w = self.wins.get_mut(&wid).ok_or("The browser has closed.")?;
        let Kind::Browser(b) = &mut w.kind else {
            return Err("Not an account browser.".into());
        };
        if !b.tabs.iter().any(|t| t.id == id) {
            return Err("This tab has closed.".into());
        }
        if b.active_tab == id {
            return Ok(());
        }
        b.active_tab = id;
        b.page_generation += 1;
        b.session_status = None;
        let index = b.view_index();
        for (i, view) in w.views.iter().enumerate().skip(1) {
            let _ = view.set_visible(i == index);
        }
        if let Some(view) = w.views.get(index) {
            let _ = view.focus();
        }
        self.browser_tabs(wid, false);
        self.page_loaded(wid);
        Ok(())
    }
    fn close_browser_tab(&mut self, wid: WindowId, id: u64) -> Res<()> {
        let w = self.wins.get_mut(&wid).ok_or("The browser has closed.")?;
        let Kind::Browser(b) = &mut w.kind else {
            return Err("Not an account browser.".into());
        };
        if b.is_sign_in() {
            return Err("Close the sign-in window to cancel signing in.".into());
        }
        let index = b
            .tabs
            .iter()
            .position(|t| t.id == id)
            .ok_or("This tab has closed.")?;
        if b.tabs.len() == 1 {
            b.tabs[0].url = "about:blank".into();
            b.tabs[0].title = "New tab".into();
            b.page_generation += 1;
            b.session_status = None;
            w.views[1]
                .load_url("about:blank")
                .map_err(|_| "Could not reset the last tab.")?;
            self.browser_tabs(wid, true);
            self.toolbar(wid, json!({"status":"","detail":"","tone":""}));
            return Ok(());
        }
        let active = b.active_tab == id;
        b.tabs.remove(index);
        w.views.remove(index + 1);
        if active {
            b.active_tab = b.tabs[index.min(b.tabs.len() - 1)].id;
            b.page_generation += 1;
            b.session_status = None;
            let index = b.view_index();
            for (i, view) in w.views.iter().enumerate().skip(1) {
                let _ = view.set_visible(i == index);
            }
            if let Some(view) = w.views.get(index) {
                let _ = view.focus();
            }
        }
        self.browser_tabs(wid, false);
        if active {
            self.page_loaded(wid);
        }
        Ok(())
    }
    fn navigate_browser(&mut self, wid: WindowId, input: &str) -> Res<()> {
        let url = browser_address(input)?;
        let b = self.browser_mut(wid).ok_or("The browser has closed.")?;
        if !browser_navigation(&url, !b.is_sign_in()) {
            return Err("Use a Roblox link while signing in.".into());
        }
        b.page_generation += 1;
        b.session_status = None;
        if let Some(t) = b.tabs.iter_mut().find(|t| t.id == b.active_tab) {
            t.url = url.clone();
        }
        self.site(wid)
            .ok_or("The tab has closed.")?
            .load_url(&url)
            .map_err(|_| "The tab could not open that address.")?;
        self.browser_tabs(wid, false);
        if let Some(view) = self.site(wid) {
            let _ = view.focus();
        }
        Ok(())
    }

    fn site_url(&self, wid: WindowId) -> String {
        self.site(wid)
            .and_then(|v| v.url().ok())
            .unwrap_or_default()
    }

    fn page_loaded(&mut self, wid: WindowId) {
        let url = self.site_url(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        b.page_generation += 1;
        let generation = b.page_generation;
        if !b.is_sign_in() {
            if !roblox_url(&url) {
                self.toolbar(wid, json!({"status":"","detail":"","tone":""}));
                return;
            }
            let px = self.proxy.clone();
            if let Some(site) = self.site(wid) {
                let _=site.evaluate_script_with_callback("(()=>{const m=document.querySelector('meta[name=\"user-data\"]');const id=Number(m?.getAttribute('data-userid'));return Number.isSafeInteger(id)&&id>0?id:0})()",move |result| {
                    let user=serde_json::from_str::<Value>(&result).ok().and_then(|v|v.as_i64()).filter(|n|*n>0);
                    let _=px.send_event(UserEvent::BrowserIdentity(wid,generation,user));
                });
            }
            return;
        }
        let start_fill =
            b.credential.is_some() && !b.filling && !b.filled && autofill::login_page(&url);
        let generation = if start_fill {
            b.begin_fill(b.credential.unwrap())
        } else {
            b.fill_generation
        };
        let schedule = b.is_sign_in()
            && !b.saved
            && !b.capturing
            && !b.auto_scheduled
            && autofill::signed_in_landing(&url);
        if schedule {
            b.auto_scheduled = true;
        }
        if start_fill {
            let _ = self.proxy.send_event(UserEvent::FillStep(wid, generation));
        }
        if schedule {
            let px = self.proxy.clone();
            self.rt.spawn(async move {
                tokio::time::sleep(Duration::from_millis(CAPTURE_DELAY_MS)).await;
                let _ = px.send_event(UserEvent::AutoCapture(wid));
            });
        }
    }

    fn login_for(&self, wid: WindowId) -> Option<SavedLogin> {
        let Some(Win {
            kind: Kind::Browser(b),
            ..
        }) = self.wins.get(&wid)
        else {
            return None;
        };
        let entry = self.app.lock().creds.get(b.credential?).ok()?;
        if b.user_id
            .zip(entry.linked_user_id)
            .is_some_and(|(a, l)| a != l)
        {
            return None;
        }
        Some(entry)
    }

    fn fill_step(&mut self, wid: WindowId, generation: u64) {
        let url = self.site_url(wid);
        let entry = self.login_for(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        if !b.fill_active(generation) {
            return;
        }
        let Some(entry) = entry.filter(|_| autofill::login_page(&url)) else {
            b.filling = false;
            if b.credential.is_some() {
                self.toolbar(wid, json!({ "detail": "The saved login could not be filled. Open the local password manager to check it, or sign in manually." }));
            }
            return;
        };
        let px = self.proxy.clone();
        if let Some(v) = self.site(wid) {
            let _ = v.evaluate_script_with_callback(&autofill::fill_script(&entry), move |r| {
                let _ = px.send_event(UserEvent::FillResult(wid, generation, r));
            });
        }
    }

    fn fill_result(&mut self, wid: WindowId, generation: u64, text: &str) {
        let filled = serde_json::from_str::<Value>(text)
            .ok()
            .and_then(|v| v["filled"].as_bool())
            .unwrap_or(false);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        if !b.fill_active(generation) {
            return;
        }
        if filled {
            b.mark_filled(generation);
            self.toolbar(wid, json!({ "detail": "Saved login filled. Complete Roblox verification if prompted, or press Log In if needed. Orbit saves the refreshed session on the home page." }));
            let _ = self
                .proxy
                .send_event(UserEvent::SubmitStep(wid, generation, 0));
            return;
        }
        b.tries += 1;
        if b.tries < FILL_TRIES {
            let px = self.proxy.clone();
            self.rt.spawn(async move {
                tokio::time::sleep(Duration::from_millis(FILL_GAP_MS)).await;
                let _ = px.send_event(UserEvent::FillStep(wid, generation));
            });
        } else {
            b.filling = false;
            self.toolbar(wid, json!({ "detail": "The login form is not ready. Choose Saved logins to retry, or sign in manually." }));
        }
    }

    fn submit_step(&mut self, wid: WindowId, generation: u64, n: u32) {
        let url = self.site_url(wid);
        let entry = self.login_for(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        if !b.fill_active(generation) {
            return;
        }
        let Some(entry) = entry.filter(|_| autofill::login_page(&url)) else {
            b.filling = false;
            return;
        };
        if n >= FILL_TRIES {
            b.filling = false;
            return;
        }
        let px = self.proxy.clone();
        let again = self.proxy.clone();
        let rt = self.rt.clone();
        if let Some(v) = self.site(wid) {
            let _ = v.evaluate_script_with_callback(&autofill::submit_script(&entry), move |r| {
                if r.trim() == "true" {
                    return;
                }
                let px = again.clone();
                rt.spawn(async move {
                    tokio::time::sleep(Duration::from_millis(SUBMIT_GAP_MS)).await;
                    let _ = px.send_event(UserEvent::SubmitStep(wid, generation, n + 1));
                });
            });
        }
        let _ = px;
    }

    fn fill_with(&mut self, wid: WindowId, id: Uuid) {
        let url = self.site_url(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        if !autofill::login_page(&url) {
            self.toolbar(wid, json!({ "detail": "Open Add account or Refresh sign-in from the account options to start a fresh login." }));
            return;
        }
        let generation = b.begin_fill(id);
        let _ = self.proxy.send_event(UserEvent::FillStep(wid, generation));
    }

    fn auto_capture(&mut self, wid: WindowId) {
        let url = self.site_url(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        b.auto_scheduled = false;
        if !b.saved && autofill::signed_in_landing(&url) {
            self.capture(wid, true);
        }
    }

    fn capture(&mut self, wid: WindowId, automatic: bool) {
        let Some(Win {
            views,
            kind: Kind::Browser(b),
            ..
        }) = self.wins.get_mut(&wid)
        else {
            return;
        };
        if b.capturing || b.saved {
            return;
        }
        let cookies = views
            .get(b.view_index())
            .and_then(|v| v.cookies_for_url(ROBLOX_COOKIES).ok())
            .unwrap_or_default();
        let mut found: Vec<_> = cookies
            .iter()
            .filter(|c| c.name() == ".ROBLOSECURITY")
            .collect();
        found.sort_by_key(|c| c.path() != Some("/"));
        let mut secrets: Vec<String> = vec![];
        for c in found {
            let v = c.value().to_string();
            if !secrets.contains(&v) {
                secrets.push(v);
            }
        }
        secrets.truncate(MAX_SECRETS);
        if secrets.is_empty() {
            let text = if automatic {
                "Roblox has not provided a signed-in session yet. Finish any verification, then choose Use this account."
            } else {
                "Finish signing in and complete Roblox verification first, then choose Use this account."
            };
            if automatic {
                self.toolbar(wid, json!({ "detail": text }));
            } else {
                self.toolbar(wid, json!({ "status": "Account was not saved. See the message below.", "detail": format!("Account sign-in failed: {text}"), "tone": "error" }));
            }
            return;
        }
        if automatic {
            use sha2::{Digest, Sha256};
            let key = hex::encode(Sha256::digest(secrets.join("\n").as_bytes()));
            if !b.attempts.insert(key) {
                return;
            }
        }
        b.capturing = true;
        let expected = b.user_id;
        let cancel = b.cancel.clone();
        self.toolbar(wid, json!({ "detail": "Validating your signed-in account with Roblox…", "tone": "info", "capture": false }));
        let (app, px) = (self.app.clone(), self.proxy.clone());
        self.rt.spawn(async move {
            let mut last =
                "Roblox did not validate this session. Sign in again or use Default browser tab."
                    .to_string();
            let mut ok = None;
            for s in &secrets {
                match app
                    .accept_session(s, "from Roblox browser sign-in", expected, &cancel)
                    .await
                {
                    Ok(a) => {
                        ok = Some(a);
                        break;
                    }
                    Err(e) => {
                        let expired = e.contains("HTTP 401");
                        let refs: Vec<&str> = secrets.iter().map(String::as_str).collect();
                        last = redact(&e, &refs);
                        if !expired {
                            break;
                        }
                    }
                }
            }
            let _ = px.send_event(UserEvent::CaptureDone(wid, ok.ok_or(last)));
        });
    }

    fn capture_done(&mut self, wid: WindowId, r: Result<Account, String>) {
        let credential = match self.browser_mut(wid) {
            Some(b) => {
                b.capturing = false;
                // Only link a login that was actually filled in.
                b.credential.filter(|_| b.filled)
            }
            None => return,
        };
        match r {
            Ok(acct) => {
                if let Some(id) = credential {
                    let mut g = self.app.lock();
                    // Filled values can be retyped by hand, so the login must still match.
                    let matches = g.creds.get(id).is_ok_and(|l| {
                        l.username.eq_ignore_ascii_case(&acct.username)
                            || l.linked_user_id == Some(acct.user_id)
                            || (l.username.contains('@') && l.linked_user_id.is_none())
                    });
                    let failed = matches && g.creds.link(id, acct.user_id).is_err();
                    drop(g);
                    if failed {
                        self.app.log(
                            "Account session saved, but its saved-login link could not be updated.",
                            "warning",
                        );
                    }
                }
                if let Some(b) = self.browser_mut(wid) {
                    b.saved = true;
                }
                self.close_window(wid);
            }
            Err(e) => {
                self.toolbar(wid, json!({ "status": "Account was not saved. See the message below.", "detail": format!("Account sign-in failed: {e}"), "tone": "error", "capture": true }));
                self.app.log(
                    &format!(
                        "Browser sign-in failed while validating the session with Roblox: {e}"
                    ),
                    "error",
                );
            }
        }
    }

    fn ipc(&mut self, target: &Target, wid: WindowId, body: &str) {
        let Ok(doc) = serde_json::from_str::<Value>(body) else {
            return;
        };
        let id = doc["id"].as_str().unwrap_or("").to_string();
        let action = doc["action"].as_str().unwrap_or("").to_string();
        let payload = doc["payload"].clone();
        let kind = match self.wins.get(&wid).map(|w| &w.kind) {
            Some(Kind::Main) => 0,
            Some(Kind::Passwords { .. }) => 1,
            Some(Kind::Review { .. }) => 2,
            Some(Kind::Quick { .. }) => 3,
            Some(Kind::Browser(_)) => 4,
            None => return,
        };
        match kind {
            0 => self.main_ipc(target, wid, id, action, payload),
            1 => self.passwords_ipc(wid, id, action, payload),
            2 => self.review_ipc(wid, id, action, payload),
            3 => self.quick_ipc(wid, id, action),
            _ => self.browser_ipc(target, wid, id, action, payload),
        }
    }

    fn main_ipc(&mut self, target: &Target, wid: WindowId, id: String, action: String, p: Value) {
        let app = self.app.clone();
        let ok = |s: &Self| s.reply(wid, &id, Ok(Value::Null));
        let uuid = |p: &Value| {
            p.get("id")
                .and_then(Value::as_str)
                .and_then(|s| Uuid::parse_str(s).ok())
        };
        match action.as_str() {
            "remove" => self.remove_accounts(wid, id, p),
            "refreshExpired" => {
                let r = if app.demo {
                    Ok(())
                } else {
                    app.start_refresh()
                };
                match r {
                    Ok(()) => ok(self),
                    Err(e) => self.reply(wid, &id, Err(e)),
                }
            }
            "skipSessionRefresh" => {
                app.skip_current();
                ok(self);
            }
            "stopSessionRefresh" => {
                app.stop_refresh();
                ok(self);
            }
            "manageLogins" | "savedLogin" => {
                if !app.demo {
                    let _ = self.open(
                        target,
                        WindowRequest::Passwords {
                            target: None,
                            pick: action == "savedLogin",
                            owner: None,
                        },
                    );
                }
                ok(self);
            }
            "refreshLogin" => {
                let Some(acct) = uuid(&p).and_then(|i| app.find(i).ok()) else {
                    return self.reply(wid, &id, Err("Account not found.".into()));
                };
                if !app.demo {
                    let stored = app.lock().creds.for_account(&acct);
                    let req = match stored {
                        Some(l) => WindowRequest::SignIn {
                            account: Some(acct.id),
                            login: Some(l.id),
                        },
                        None => WindowRequest::Passwords {
                            target: Some(acct.id),
                            pick: true,
                            owner: None,
                        },
                    };
                    let _ = self.open(target, req);
                }
                ok(self);
            }
            "loginExternal" => {
                if !app.demo {
                    let _ = self.open(target, WindowRequest::QuickLogin);
                }
                ok(self);
            }
            "login" => {
                if !app.demo {
                    let _ = self.open(
                        target,
                        WindowRequest::SignIn {
                            account: None,
                            login: None,
                        },
                    );
                }
                ok(self);
            }
            "browser" => {
                let Some(acct) = uuid(&p).and_then(|i| app.find(i).ok()) else {
                    return self.reply(wid, &id, Err("Account not found.".into()));
                };
                if app.demo {
                    return self.reply(wid, &id, Ok(json!({"accountId":acct.id})));
                }
                let px = self.proxy.clone();
                self.rt.spawn(async move {
                    let result=app.api.identify(&acct.security_token).await.and_then(|identity| {
                        if identity.user_id==acct.user_id {Ok(())} else {Err(crate::roblox::ApiError::plain("This saved session belongs to another account. Refresh the selected account's sign-in."))}
                    });
                    match result {
                        Ok(())=>{let _=px.send_event(UserEvent::OpenBrowser{owner:wid,request:id,account:acct.id});}
                        Err(error)=>{
                            app.set_failure(acct.id,&error.message,"",error.requires_login(),"Browser failed");
                            let _=px.send_event(UserEvent::Post(wid,result_json(&id,Err(error.message))));
                            app.notify();
                        }
                    }
                });
            }
            "openProfile" => {
                let Some(acct) = uuid(&p).and_then(|i| app.find(i).ok()) else {
                    return self.reply(wid, &id, Err("Account not found.".into()));
                };
                if !app.demo {
                    let _ = platform::open_url(&format!(
                        "https://www.roblox.com/users/{}/profile",
                        acct.user_id
                    ));
                }
                ok(self);
            }
            "copyApiToken" => {
                if !app.demo {
                    let token = app.lock().vault.data.settings.api_token.clone();
                    if let Ok(mut c) = arboard::Clipboard::new() {
                        let _ = c.set_text(token.clone());
                        self.rt.spawn(async move {
                            tokio::time::sleep(Duration::from_secs(CLIPBOARD_CLEAR_SECS)).await;
                            if let Ok(mut c) = arboard::Clipboard::new() {
                                if c.get_text().is_ok_and(|t| t == token) {
                                    let _ = c.clear();
                                }
                            }
                        });
                    }
                }
                ok(self);
            }
            "configureBackups" => {
                let password = p["password"].as_str().unwrap_or("").to_string();
                if app.demo {
                    return ok(self);
                }
                self.async_reply(wid, id, async move {
                    let folder = tokio::task::spawn_blocking(|| {
                        rfd::FileDialog::new()
                            .set_title("Choose where to keep daily encrypted Orbit backups")
                            .pick_folder()
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                    let Some(folder) = folder else {
                        return Ok(Value::Null);
                    };
                    app.lock()
                        .backups
                        .configure(&folder.to_string_lossy(), &password)?;
                    app.notify();
                    app.run_backup().await;
                    Ok(Value::Null)
                });
            }
            "import" => {
                if app.demo {
                    return ok(self);
                }
                let proxy = self.proxy.clone();
                self.async_reply(wid, id, import(app, proxy, p));
            }
            "export" => {
                if app.demo {
                    return ok(self);
                }
                self.async_reply(wid, id, export(app, p));
            }
            _ => self.async_reply(wid, id, async move { app.command(&action, &p).await }),
        }
    }

    fn passwords_ipc(&mut self, wid: WindowId, id: String, action: String, p: Value) {
        let Some(Win {
            kind:
                Kind::Passwords {
                    target,
                    pick,
                    owner,
                },
            ..
        }) = self.wins.get(&wid)
        else {
            return;
        };
        let (target, pick, owner) = (*target, *pick, *owner);
        let app = self.app.clone();
        let uuid = p
            .get("id")
            .and_then(Value::as_str)
            .and_then(|s| Uuid::parse_str(s).ok());
        match action.as_str() {
            "list" => {
                let g = app.lock();
                let entries: Vec<Value> = {
                    let mut list = g.creds.list();
                    list.sort_by(|a, b| {
                        a.name
                            .cmp(&b.name)
                            .then(a.username.cmp(&b.username))
                            .then(b.added_utc.cmp(&a.added_utc))
                    });
                    list.iter().map(|e| json!({ "id": e.id, "name": e.name, "username": e.username, "website": e.website, "added": e.added_utc.map(|t| t.with_timezone(&chrono::Local).format("%Y-%m-%d %H:%M:%S").to_string()).unwrap_or_else(|| "Existing login".into()) })).collect()
                };
                let m = target
                    .and_then(|t| g.vault.data.accounts.iter().find(|a| a.id == t))
                    .and_then(|a| g.creds.for_account(a))
                    .map(|l| l.id);
                let summary = if g.creds.available {
                    format!(
                        "{} Roblox logins · Encrypted for this Windows user. No cloud sign-in. Passwords are used only on Roblox’s login page. Use encrypted export to back up or move these logins; account exports are separate.",
                        g.creds.count()
                    )
                } else {
                    "This password vault could not be decrypted. The file is preserved. Try Recover previous, or use the original Windows user account.".to_string()
                };
                drop(g);
                self.reply(
                    wid,
                    &id,
                    Ok(json!({ "entries": entries, "pick": pick, "match": m, "summary": summary })),
                );
            }
            "get" => {
                let r = uuid.ok_or("Saved login not found.".to_string()).and_then(|i| app.lock().creds.get(i)).map(|e| json!({ "name": e.name, "username": e.username, "password": e.password }));
                self.reply(wid, &id, r);
            }
            "save" => {
                let text = |k: &str| p.get(k).and_then(Value::as_str).unwrap_or("").to_string();
                let (name, user, pass) = (
                    text("name").trim().to_string(),
                    text("username").trim().to_string(),
                    text("password"),
                );
                let r = (|| -> Res<Value> {
                    if user.is_empty()
                        || pass.is_empty()
                        || user.chars().count() > MAX_USER_LEN
                        || pass.chars().count() > MAX_PASS_LEN
                        || name.chars().count() > MAX_NAME_LEN
                    {
                        return Err(
                            "Enter a username/email and password within the supported limits."
                                .into(),
                        );
                    }
                    let mut g = app.lock();
                    let mut entry = match uuid {
                        Some(i) => g.creds.get(i)?,
                        None => SavedLogin::default(),
                    };
                    if !entry.username.eq_ignore_ascii_case(&user) {
                        entry.linked_user_id = None;
                    }
                    entry.name = name;
                    entry.username = user;
                    entry.password = pass;
                    g.creds.save(entry)?;
                    Ok(Value::Null)
                })();
                if r.is_ok() {
                    app.notify();
                }
                self.reply(wid, &id, r);
            }
            "delete" => {
                let r = uuid
                    .ok_or("Saved login not found.".to_string())
                    .and_then(|i| app.lock().creds.delete(i))
                    .map(|_| Value::Null);
                if r.is_ok() {
                    app.notify();
                }
                self.reply(wid, &id, r);
            }
            "recover" => {
                let r = app.lock().creds.restore_previous().map(|_| Value::Null);
                app.notify();
                self.reply(wid, &id, r);
            }
            "use" => {
                let Some(login) = uuid.filter(|i| app.lock().creds.get(*i).is_ok()) else {
                    return self.reply(wid, &id, Err("Saved login not found.".into()));
                };
                self.reply(wid, &id, Ok(Value::Null));
                let ev = match (owner, target) {
                    (Some(o), _) => UserEvent::FillWith(o, login),
                    (None, Some(t)) => UserEvent::Open(WindowRequest::SignIn {
                        account: Some(t),
                        login: Some(login),
                    }),
                    (None, None) => UserEvent::Open(WindowRequest::SignIn {
                        account: None,
                        login: Some(login),
                    }),
                };
                let _ = self.proxy.send_event(ev);
                let _ = self.proxy.send_event(UserEvent::CloseWindow(wid));
            }
            "importCsv" => {
                let proxy = self.proxy.clone();
                self.async_reply(wid, id, import_csv(app, proxy));
            }
            "export" => {
                let pw = p["password"].as_str().unwrap_or("").to_string();
                self.async_reply(wid, id, async move {
                    let bytes = app.lock().creds.export(&pw)?;
                    let path = tokio::task::spawn_blocking(|| {
                        rfd::FileDialog::new()
                            .add_filter("Encrypted Orbit logins", &["orbitlogins"])
                            .set_file_name("Orbit-passwords.orbitlogins")
                            .save_file()
                    })
                    .await
                    .map_err(|e| e.to_string())?;
                    if let Some(path) = path {
                        crate::crypto::atomic_write(&path, &bytes, false).map_err(|e| e.to_string())?;
                    }
                    Ok(Value::Null)
                });
            }
            "restore" => {
                let pw = p["password"].as_str().unwrap_or("").to_string();
                let proxy = self.proxy.clone();
                self.async_reply(wid, id, restore(app, proxy, pw));
            }
            _ => self.reply(wid, &id, Err("Unknown command.".into())),
        }
    }

    fn review_ipc(&mut self, wid: WindowId, id: String, action: String, p: Value) {
        match action.as_str() {
            "init" => {
                let data = match self.wins.get(&wid) {
                    Some(Win {
                        kind: Kind::Review { data, .. },
                        ..
                    }) => data.clone(),
                    _ => return,
                };
                self.reply(wid, &id, Ok(data));
            }
            "done" | "cancel" => {
                let picked: Option<Vec<usize>> = (action == "done").then(|| {
                    p["selected"]
                        .as_array()
                        .map(|a| {
                            a.iter()
                                .filter_map(|v| v.as_u64().map(|n| n as usize))
                                .collect()
                        })
                        .unwrap_or_default()
                });
                if let Some(Win {
                    kind: Kind::Review { done, .. },
                    ..
                }) = self.wins.get_mut(&wid)
                {
                    if let Some(tx) = done.take() {
                        let _ = tx.send(picked);
                    }
                }
                self.close_window(wid);
            }
            _ => self.reply(wid, &id, Err("Unknown command.".into())),
        }
    }

    fn quick_ipc(&mut self, wid: WindowId, id: String, action: String) {
        match action.as_str() {
            "ready" => {
                let (cancel, started) = match self.wins.get(&wid) {
                    Some(Win {
                        kind: Kind::Quick { cancel, code },
                        ..
                    }) => (cancel.clone(), !code.is_empty()),
                    _ => return,
                };
                if !started {
                    self.rt
                        .spawn(run_quick(self.app.clone(), self.proxy.clone(), wid, cancel));
                }
                self.reply(wid, &id, Ok(Value::Null));
            }
            "copy" => {
                if let Some(Win {
                    kind: Kind::Quick { code, .. },
                    ..
                }) = self.wins.get(&wid)
                {
                    if !code.is_empty() {
                        if let Ok(mut c) = arboard::Clipboard::new() {
                            let _ = c.set_text(code.clone());
                        }
                    }
                }
                self.reply(wid, &id, Ok(Value::Null));
            }
            "open" => {
                let _ = platform::open_url(quick::BROWSER_URL);
                self.reply(wid, &id, Ok(Value::Null));
            }
            "close" => self.close_window(wid),
            "code" => {}
            _ => self.reply(wid, &id, Err("Unknown command.".into())),
        }
    }

    pub fn set_quick_code(&mut self, wid: WindowId, value: &str) {
        if let Some(Win {
            kind: Kind::Quick { code, .. },
            ..
        }) = self.wins.get_mut(&wid)
        {
            *code = value.to_string();
        }
    }

    fn browser_identity(&mut self, wid: WindowId, generation: u64, user: Option<i64>) {
        let url = self.site_url(wid);
        let Some(b) = self.browser_mut(wid) else {
            return;
        };
        if b.page_generation != generation || b.is_sign_in() || !roblox_url(&url) {
            return;
        }
        let mismatch = user.is_some() && user != b.user_id;
        let note = if mismatch {
            ("Browser account mismatch".into(),"Roblox opened another account. The page has been closed; refresh the selected account's sign-in and retry.".into())
        } else if user.is_some() {
            (
                "Signed in as the selected account".into(),
                "This browser is using the selected account's saved session.".into(),
            )
        } else if autofill::login_page(&url) {
            ("Roblox did not accept the saved browser session".into(),"Refresh this account's sign-in. If Roblox asks for verification, complete it in this window.".into())
        } else {
            ("Waiting for Roblox to confirm the account".into(),"The saved session was installed. Complete any verification Roblox shows; reload if this message remains.".into())
        };
        b.session_status = Some(note.clone());
        if mismatch {
            if let Some(site) = self.site(wid) {
                let _ = clear_browser_login(site);
                let _ = site.load_url("about:blank");
            }
        }
        self.toolbar(
            wid,
            json!({"status":note.0,"detail":note.1,"capture":!mismatch,"saved":true,"tone":if mismatch{"error"}else{""}}),
        );
    }

    fn browser_ipc(
        &mut self,
        target: &Target,
        wid: WindowId,
        id: String,
        action: String,
        p: Value,
    ) {
        match action.as_str() {
            "ready" => {
                let Some(b) = self.browser_mut(wid) else {
                    return;
                };
                let (sign_in, queued, has_account) =
                    (b.is_sign_in(), b.queued.is_some(), b.account.is_some());
                let session_status = b.session_status.clone();
                let (detail, status) = if sign_in {
                    (
                        "Sign in on Roblox. Orbit will validate and save the account automatically when the home page opens.",
                        "Sign in yourself, or choose Saved logins.",
                    )
                } else {
                    (
                        "This browser uses the selected account’s saved session. Use this account refreshes its entry after signing in again.",
                        "Separate browser profile for this account.",
                    )
                };
                let _ = has_account;
                let (status, detail) =
                    session_status.unwrap_or_else(|| (status.into(), detail.into()));
                self.toolbar(wid, json!({ "status": status, "detail": detail, "capture": true, "saved": true, "queued": queued }));
                self.browser_tabs(wid, false);
            }
            "navigate" | "newTab" | "selectTab" | "closeTab" => {
                let result = match action.as_str() {
                    "navigate" => self.navigate_browser(wid, p["url"].as_str().unwrap_or("")),
                    "newTab" => self.new_browser_tab(wid, p["url"].as_str().unwrap_or("")),
                    "selectTab" => self.select_browser_tab(wid, p["tabId"].as_u64().unwrap_or(0)),
                    _ => self.close_browser_tab(wid, p["tabId"].as_u64().unwrap_or(0)),
                };
                self.reply(wid, &id, result.map(|_| Value::Null));
                return;
            }
            "back" | "forward" => {
                if let Some(v) = self.site(wid) {
                    let _ = v.evaluate_script(if action == "back" {
                        "history.back()"
                    } else {
                        "history.forward()"
                    });
                }
            }
            "reload" => {
                if let Some(v) = self.site(wid) {
                    let _ = v.reload();
                }
            }
            "saved" => {
                let account = match self.wins.get(&wid) {
                    Some(Win {
                        kind: Kind::Browser(b),
                        ..
                    }) => b.account,
                    _ => None,
                };
                let _ = self.open(
                    target,
                    WindowRequest::Passwords {
                        target: account,
                        pick: true,
                        owner: Some(wid),
                    },
                );
            }
            "capture" => self.capture(wid, false),
            "skip" => self.app.skip_current(),
            "stop" => self.app.stop_refresh(),
            _ => {}
        }
        self.reply(wid, &id, Ok(Value::Null));
    }
}

async fn run_quick(app: Arc<App>, px: Proxy, wid: WindowId, cancel: CancellationToken) {
    let post = |v: Value| {
        let _ = px.send_event(UserEvent::Post(wid, v.to_string()));
    };
    let mut q = QuickLogin::new();
    let mut redeemed = false;
    let outcome: Result<(), String> = async {
        let code = tokio::select! { c = q.create() => c?, _ = cancel.cancelled() => return Ok(()) };
        post(json!({ "type": "code", "code": code }));
        let _ = px.send_event(UserEvent::Post(wid, json!({ "type": "status", "text": "In your browser, sign in if needed. Enter this code in Roblox Quick Login, review the account, then approve. Orbit will add it automatically." }).to_string()));
        let _ = platform::open_url(quick::BROWSER_URL);
        let mut failures = 0;
        while chrono::Utc::now() < q.expires {
            tokio::select! { _ = tokio::time::sleep(Duration::from_secs(3)) => {}, _ = cancel.cancelled() => return Ok(()) }
            let state = match q.status().await {
                Ok(state) => { failures = 0; state }
                // One timeout or rate limit must not end the sign-in.
                Err(_) if failures < 4 => { failures += 1; continue; }
                Err(e) => return Err(e),
            };
            if state == "Cancelled" { return Err("You cancelled this sign-in in Roblox. Close this window and start again.".into()); }
            if state != "Validated" { continue; }
            let cookie = q.redeem().await?; redeemed = true;
            app.accept_session(&cookie, "using default browser sign-in", None, &cancel).await?;
            let _ = px.send_event(UserEvent::CloseWindow(wid));
            return Ok(());
        }
        post(json!({ "type": "status", "text": "This code expired. Close this window and choose Default browser again for a new code." }));
        Ok(())
    }.await;
    if let Err(e) = outcome {
        post(json!({ "type": "status", "text": e }));
    }
    if !redeemed {
        q.cancel().await;
    }
}

fn review_rows(
    app: &App,
    items: &[(
        usize,
        Option<SavedLogin>,
        String,
        String,
        String,
        String,
        bool,
        bool,
    )],
    preserve: bool,
) -> Vec<Value> {
    let g = app.lock();
    let mut seen: Vec<SavedLogin> = g.creds.list();
    items.iter().map(|(n, login, name, user, site, reason, selected, can)| {
        let dup = login.as_ref().is_some_and(|l| seen.iter().any(|e| creds::roblox_website(&l.website) && e.username.eq_ignore_ascii_case(&l.username) && e.password == l.password && e.name == l.name && (!preserve || l.linked_user_id.is_none() || e.linked_user_id == l.linked_user_id)));
        let status = if dup { "Exact duplicate (skipped)".to_string() } else if *selected && login.is_some() { g.creds.import_description(login.as_ref().unwrap()).to_string() } else { reason.clone() };
        if let Some(l) = login { if *selected && !dup { seen.push(l.clone()); } }
        json!({ "number": n, "name": name, "username": user, "website": site, "status": status, "selected": *selected && !dup, "canSelect": *can && !dup })
    }).collect()
}

async fn ask_review(
    proxy: &Proxy,
    title: &str,
    intro: String,
    rows: Vec<Value>,
    accounts: bool,
) -> Option<Vec<usize>> {
    let (tx, rx) = oneshot::channel();
    proxy
        .send_event(UserEvent::Review {
            title: title.into(),
            intro,
            rows,
            accounts,
            done: tx,
        })
        .ok()?;
    rx.await.ok().flatten()
}

async fn import_csv(app: Arc<App>, proxy: Proxy) -> Res<Value> {
    let path = tokio::task::spawn_blocking(|| {
        pick_file(
            "Import Roblox logins from a password-manager CSV",
            "CSV export",
            &["csv"],
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = path else {
        return Ok(Value::Null);
    };
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() as usize > MAX_CSV_BYTES {
        return Err("CSV imports are limited to 8 MB.".into());
    }
    let text = String::from_utf8(std::fs::read(&path).map_err(|e| e.to_string())?)
        .map_err(|_| "The CSV is not valid UTF-8.".to_string())?;
    let plan = csv::read(&text)?;
    let items: Vec<_> = plan
        .rows
        .iter()
        .map(|r| {
            (
                r.number,
                r.login.clone(),
                r.name.clone(),
                r.username.clone(),
                r.website.clone(),
                r.reason.clone(),
                r.selected,
                r.can_select,
            )
        })
        .collect();
    let rows = review_rows(&app, &items, false);
    let matched = plan.rows.iter().filter(|r| r.selected).count();
    let intro = format!(
        "{} records reviewed; {matched} matched Roblox automatically. Unrecognized or missing websites stay unchecked: tick only logins you know belong to Roblox. Different passwords/names stay separate; existing passwords are never overwritten. Passwords are hidden. CSV originals remain plaintext and unchanged.",
        plan.rows.len()
    );
    let Some(picked) = ask_review(&proxy, "Review password import", intro, rows, false).await else {
        return Ok(Value::Null);
    };
    let chosen: Vec<SavedLogin> = plan
        .rows
        .into_iter()
        .filter(|r| picked.contains(&r.number))
        .filter_map(|r| r.login)
        .collect();
    let added = app.lock().creds.import(chosen, false)?;
    app.notify();
    Ok(json!({ "added": added }))
}

async fn restore(app: Arc<App>, proxy: Proxy, password: String) -> Res<Value> {
    let path = tokio::task::spawn_blocking(|| {
        pick_file(
            "Restore encrypted Orbit logins",
            "Encrypted Orbit logins",
            &["orbitlogins"],
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = path else {
        return Ok(Value::Null);
    };
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_FILE_BYTES {
        return Err("The selected file is too large.".into());
    }
    let list = creds::decode_export(&std::fs::read(&path).map_err(|e| e.to_string())?, &password)?;
    let items: Vec<_> = list
        .iter()
        .enumerate()
        .map(|(i, l)| {
            (
                i + 1,
                Some(l.clone()),
                l.name.clone(),
                l.username.clone(),
                "roblox.com".to_string(),
                "Login".to_string(),
                true,
                true,
            )
        })
        .collect();
    let rows = review_rows(&app, &items, true);
    let intro = format!(
        "{} saved logins in this export. Different versions stay separate; existing passwords are never overwritten. Passwords are hidden.",
        list.len()
    );
    let Some(picked) = ask_review(&proxy, "Review password import", intro, rows, false).await else {
        return Ok(Value::Null);
    };
    let chosen: Vec<SavedLogin> = list
        .into_iter()
        .enumerate()
        .filter(|(i, _)| picked.contains(&(i + 1)))
        .map(|(_, l)| l)
        .collect();
    let added = app.lock().creds.import(chosen, true)?;
    app.notify();
    Ok(json!({ "added": added }))
}

async fn import(app: Arc<App>, proxy: Proxy, p: Value) -> Res<Value> {
    let password = p["password"].as_str().unwrap_or("").to_string();
    let path = tokio::task::spawn_blocking(|| {
        pick_file(
            "Import accounts or an Orbit backup",
            "Account data",
            &["json", "backup", "orbit", "dat"],
        )
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = path else {
        return Ok(Value::Null);
    };
    if std::fs::metadata(&path).map_err(|e| e.to_string())?.len() > MAX_FILE_BYTES {
        return Err("Import file is too large.".into());
    }
    let bytes = std::fs::read(&path).map_err(|e| e.to_string())?;
    let mut data = legacy::read_contents(&bytes, &password)?;
    let found = data.logins.len();
    if found > 0 {
        let items: Vec<_> = data
            .logins
            .iter()
            .enumerate()
            .map(|(i, l)| {
                (
                    i + 1,
                    Some(l.clone()),
                    l.name.clone(),
                    l.username.clone(),
                    "roblox.com".to_string(),
                    "Login".to_string(),
                    true,
                    true,
                )
            })
            .collect();
        let rows = review_rows(&app, &items, true);
        let intro = format!(
            "{} account records. Saved passwords found: {found}. Accounts will be merged even if no passwords are selected. Selected passwords go into the encrypted local password manager. Existing passwords are kept; different versions stay separate. Passwords are hidden. The original file is unchanged.",
            data.accounts.len()
        );
        let Some(picked) = ask_review(
            &proxy,
            "Review RAM account and password import",
            intro,
            rows,
            !data.accounts.is_empty(),
        )
        .await
        else {
            return Ok(Value::Null);
        };
        data.logins = data
            .logins
            .into_iter()
            .enumerate()
            .filter(|(i, _)| picked.contains(&(i + 1)))
            .map(|(_, l)| l)
            .collect();
    }
    let result = {
        let mut g = app.lock();
        let inner = &mut *g;
        legacy::apply(&mut inner.vault, &mut inner.creds, data)?
    };
    // Restored settings take effect now rather than at the next start.
    if let Err(error) = app.apply_settings() {
        app.log(&error, "warning");
    }
    app.info(&format!("Imported {} new accounts; saved sessions were kept unless they had expired. Added {} saved passwords to the encrypted password manager.", result.accounts_added, result.passwords_added));
    Ok(
        json!({ "count": result.accounts_added, "passwordsFound": found, "passwordsAdded": result.passwords_added }),
    )
}

async fn export(app: Arc<App>, p: Value) -> Res<Value> {
    let password = p["password"].as_str().unwrap_or("").to_string();
    let bytes = app.lock().vault.export(&password)?;
    let name = format!(
        "Orbit-backup-{}.orbit",
        chrono::Local::now().format("%Y-%m-%d")
    );
    let path = tokio::task::spawn_blocking(move || {
        rfd::FileDialog::new()
            .set_title("Save encrypted Orbit backup")
            .add_filter("Orbit encrypted backup", &["orbit"])
            .set_file_name(name)
            .save_file()
    })
    .await
    .map_err(|e| e.to_string())?;
    let Some(path) = path else {
        return Ok(Value::Null);
    };
    crate::crypto::atomic_write(&path, &bytes, false).map_err(|e| e.to_string())?;
    app.info("Encrypted backup saved.");
    Ok(Value::Null)
}

#[cfg(test)]
mod browser_tests {
    use super::*;

    fn browser() -> Browser {
        Browser {
            account: None,
            user_id: None,
            refresh: false,
            credential: None,
            queued: None,
            saved: false,
            filling: false,
            filled: false,
            capturing: false,
            auto_scheduled: false,
            tries: 0,
            attempts: HashSet::new(),
            cancel: CancellationToken::new(),
            close_task: None,
            fill_generation: 0,
            page_generation: 0,
            session_status: None,
            tabs: vec![BrowserTab {
                id: 1,
                title: "Roblox".into(),
                url: HOME_URL.into(),
            }],
            active_tab: 1,
            next_tab: 2,
        }
    }

    #[test]
    fn browser_cookie_normalizes_imports_and_uses_roblox_scope() {
        let token = "fictional-browser-cookie-1234567890123456789";
        let cookie = browser_cookie(&format!(".ROBLOSECURITY={token}; Path=/")).unwrap();
        assert_eq!(cookie.value(), token);
        assert_eq!(cookie.domain(), Some("roblox.com"));
        assert_eq!(cookie.path(), Some("/"));
        assert_eq!(cookie.http_only(), Some(true));
        assert_eq!(cookie.secure(), Some(true));
        assert!(browser_cookie("invalid").is_err());
    }

    #[test]
    fn webview_cookie_install_replaces_host_and_path_scoped_stale_sessions() {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let mut builder = tao::event_loop::EventLoopBuilder::<UserEvent>::with_user_event();
        builder.with_any_thread(true);
        let events = builder.build();
        let window = WindowBuilder::new()
            .with_visible(false)
            .build(&events)
            .unwrap();
        let dir = std::env::temp_dir().join(format!(
            "orbit-browser-cookie-test-{}",
            Uuid::new_v4().simple()
        ));
        let mut context = WebContext::new(Some(dir));
        let site = WebViewBuilder::new_with_web_context(&mut context)
            .build_as_child(&window)
            .unwrap();
        for (domain, path) in [
            (".roblox.com", "/"),
            ("www.roblox.com", "/"),
            ("www.roblox.com", "/home"),
        ] {
            let cookie =
                wry::cookie::Cookie::build((".ROBLOSECURITY", "old-fictional-cookie-1234567890"))
                    .domain(domain)
                    .path(path)
                    .secure(true)
                    .build();
            site.set_cookie(&cookie).unwrap();
        }
        unsafe {
            let manager = browser_cookie_manager(&site).unwrap();
            let old = manager
                .CreateCookie(
                    &HSTRING::from(".ROBLOSECURITY"),
                    &HSTRING::from("old-domain-cookie-123456789012345"),
                    &HSTRING::from(".roblox.com"),
                    &HSTRING::from("/"),
                )
                .unwrap();
            manager.AddOrUpdateCookie(&old).unwrap();
        }
        let unrelated = wry::cookie::Cookie::build(("not-a-login", "keep"))
            .domain(".roblox.com")
            .path("/")
            .build();
        site.set_cookie(&unrelated).unwrap();
        install_browser_session(&site, "new-fictional-cookie-1234567890123456789").unwrap();
        let cookies = site.cookies().unwrap();
        let auth: Vec<_> = cookies
            .iter()
            .filter(|c| c.name() == ".ROBLOSECURITY")
            .collect();
        assert_eq!(auth.len(), 1);
        assert_eq!(auth[0].value(), "new-fictional-cookie-1234567890123456789");
        assert!(cookies.iter().any(|c| c.name() == "not-a-login"));
        let api_cookies = site.cookies_for_url("https://users.roblox.com/").unwrap();
        assert!(api_cookies.iter().any(|c| c.name() == ".ROBLOSECURITY"
            && c.value() == "new-fictional-cookie-1234567890123456789"));
        install_browser_session(&site, "replacement-fictional-cookie-1234567890123456").unwrap();
        let cookies = site.cookies_for_url(HOME_URL).unwrap();
        assert_eq!(
            cookies
                .iter()
                .find(|c| c.name() == ".ROBLOSECURITY")
                .unwrap()
                .value(),
            "replacement-fictional-cookie-1234567890123456"
        );
    }

    #[test]
    fn account_browser_addresses_allow_websites_without_enabling_app_protocols() {
        assert_eq!(browser_address("www.roblox.com/home").unwrap(), HOME_URL);
        assert_eq!(
            browser_address("https://example.com/path?q=test").unwrap(),
            "https://example.com/path?q=test"
        );
        assert_eq!(browser_address(" ").unwrap(), "about:blank");
        for input in [
            "javascript:alert(1)",
            "file:///C:/secret.txt",
            "data:text/html,test",
            "https://user:pass@example.com/",
            "https://exam\nple.com/",
        ] {
            assert!(browser_address(input).is_err(), "{input}");
        }
        assert!(browser_navigation("https://example.com/", true));
        assert!(!browser_navigation("https://example.com/", false));
        assert!(browser_navigation(HOME_URL, false));
        assert!(!browser_navigation("file:///C:/secret.txt", true));
    }

    #[test]
    fn account_tabs_share_the_selected_profile_and_survive_switching_and_closing() {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let mut builder = tao::event_loop::EventLoopBuilder::<UserEvent>::with_user_event();
        builder.with_any_thread(true);
        let events = builder.build();
        let proxy = events.create_proxy();
        let window = WindowBuilder::new()
            .with_visible(false)
            .build(&events)
            .unwrap();
        let wid = window.id();
        let dir = std::env::temp_dir().join(format!("orbit-tabs-test-{}", Uuid::new_v4().simple()));
        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let app = App::new(crate::vault::Vault::new(&dir), proxy.clone(), true);
        let mut shell = Shell::new(app, runtime.handle().clone(), proxy.clone());
        let mut toolbar_context = WebContext::new(Some(dir.join("toolbar")));
        let toolbar = WebViewBuilder::new_with_web_context(&mut toolbar_context)
            .build_as_child(&window)
            .unwrap();
        let mut site_context = WebContext::new(Some(dir.join("selected-account")));
        let site = browser_view(&mut site_context, &window, wid, 1, true, proxy).unwrap();
        let token = "fictional-tab-session-12345678901234567890";
        install_browser_session(&site, token).unwrap();
        let mut browser = browser();
        browser.account = Some(Uuid::new_v4());
        browser.user_id = Some(42);
        shell.wins.insert(
            wid,
            Win {
                views: vec![toolbar, site],
                _ctx: vec![toolbar_context, site_context],
                window,
                kind: Kind::Browser(browser),
            },
        );
        shell.new_browser_tab(wid, "about:blank").unwrap();
        assert_eq!(shell.wins[&wid].views.len(), 3);
        assert_eq!(shell.browser_mut(wid).unwrap().active_tab, 2);
        assert!(
            shell
                .site(wid)
                .unwrap()
                .cookies_for_url(HOME_URL)
                .unwrap()
                .iter()
                .any(|c| c.name() == ".ROBLOSECURITY" && c.value() == token)
        );
        shell.select_browser_tab(wid, 1).unwrap();
        assert_eq!(shell.browser_mut(wid).unwrap().view_index(), 1);
        shell.select_browser_tab(wid, 2).unwrap();
        shell.close_browser_tab(wid, 1).unwrap();
        assert_eq!(shell.wins[&wid].views.len(), 2);
        assert_eq!(shell.browser_mut(wid).unwrap().active_tab, 2);
        assert_eq!(shell.browser_mut(wid).unwrap().view_index(), 1);
        shell.close_browser_tab(wid, 2).unwrap();
        assert_eq!(shell.browser_mut(wid).unwrap().tabs.len(), 1);
        assert_eq!(shell.browser_mut(wid).unwrap().tabs[0].url, "about:blank");
        let mut other_context = WebContext::new(Some(dir.join("another-account")));
        let other = WebViewBuilder::new_with_web_context(&mut other_context)
            .build_as_child(&shell.wins[&wid].window)
            .unwrap();
        assert!(
            !other
                .cookies_for_url(HOME_URL)
                .unwrap()
                .iter()
                .any(|c| c.name() == ".ROBLOSECURITY")
        );
        drop(other);
        drop(other_context);
        shell.close_window(wid);
    }

    fn pump(
        events: &mut tao::event_loop::EventLoop<UserEvent>,
        shell: &mut Shell,
        owner: WindowId,
        limit: Duration,
    ) -> Option<Value> {
        use tao::event::Event;
        use tao::event_loop::ControlFlow;
        use tao::platform::run_return::EventLoopExtRunReturn;
        let deadline = std::time::Instant::now() + limit;
        let mut reply = None;
        events.run_return(|event, target, flow| {
            let tick = std::time::Instant::now() + Duration::from_millis(50);
            *flow = ControlFlow::WaitUntil(tick);
            match event {
                Event::UserEvent(UserEvent::Post(wid, json)) if wid == owner => {
                    reply = serde_json::from_str(&json).ok();
                }
                Event::UserEvent(event) => shell.handle(target, event),
                _ => {}
            }
            if reply.is_some() || std::time::Instant::now() >= deadline {
                *flow = ControlFlow::Exit;
            }
        });
        reply
    }

    #[test]
    fn removing_an_account_closes_its_browser_and_deletes_its_session_data() {
        use tao::platform::windows::EventLoopBuilderExtWindows;
        let mut builder = tao::event_loop::EventLoopBuilder::<UserEvent>::with_user_event();
        builder.with_any_thread(true);
        let mut events = builder.build();
        let proxy = events.create_proxy();
        let hidden = || WindowBuilder::new().with_visible(false);
        let owner = hidden().build(&events).unwrap();
        let window = hidden().build(&events).unwrap();
        let wid = window.id();
        let dir = std::env::temp_dir().join(format!("orbit-remove-test-{}", Uuid::new_v4()));
        let account = Account {
            user_id: 42,
            username: "fictional".into(),
            ..Default::default()
        };
        let id = account.id;
        let mut vault = crate::vault::Vault::new(&dir);
        vault
            .change(|data| {
                data.accounts.push(account);
                Ok(())
            })
            .unwrap();
        let profiles = dir.join("Browsers");
        let profile = profiles.join(id.simple().to_string());
        let added_through = profiles.join("sign-in-new");
        std::fs::create_dir_all(&added_through).unwrap();
        std::fs::write(added_through.join("leftover"), "fictional").unwrap();

        let runtime = tokio::runtime::Runtime::new().unwrap();
        let _guard = runtime.enter();
        let app = App::new(vault, proxy.clone(), true);
        let mut shell = Shell::new(app.clone(), runtime.handle().clone(), proxy.clone());
        let mut context = WebContext::new(Some(profile.clone()));
        let site = browser_view(&mut context, &window, wid, 1, true, proxy).unwrap();
        install_browser_session(&site, "fictional-removal-session-1234567890").unwrap();
        let mut open = browser();
        open.account = Some(id);
        shell.wins.insert(
            wid,
            Win {
                views: vec![site],
                _ctx: vec![context],
                window,
                kind: Kind::Browser(open),
            },
        );
        pump(&mut events, &mut shell, owner.id(), Duration::from_secs(2));
        assert!(profile.exists(), "the open browser has a profile on disk");

        shell.main_ipc(
            &events,
            owner.id(),
            "1".into(),
            "remove".into(),
            json!({ "ids": [id] }),
        );
        let reply = pump(&mut events, &mut shell, owner.id(), Duration::from_secs(30));
        let window_closed = !shell.wins.contains_key(&wid);
        let profile_deleted = !profile.exists();
        let added_through_deleted = !added_through.exists();
        shell.wins.clear();

        assert!(app.find(id).is_err(), "the account left the vault");
        assert!(window_closed, "its browser window was closed");
        assert!(profile_deleted, "its browser profile was deleted");
        assert!(added_through_deleted, "the add-account profile was deleted");
        assert_eq!(reply.unwrap()["ok"], true);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[tokio::test]
    async fn a_profile_that_stays_locked_is_reported() {
        use std::os::windows::fs::OpenOptionsExt;
        let dir = std::env::temp_dir().join(format!("orbit-locked-test-{}", Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        let held = std::fs::OpenOptions::new()
            .create(true)
            .truncate(true)
            .write(true)
            .share_mode(0)
            .open(dir.join("Cookies"))
            .unwrap();
        let left = delete_profiles(vec![dir.clone()], 2).await;
        assert_eq!(left, [dir.clone()]);
        assert!(leftover_message(&left).contains("could not delete"));
        drop(held);
        assert!(delete_profiles(vec![dir.clone()], 2).await.is_empty());
        assert!(!dir.exists());
    }

    #[test]
    fn closing_browser_cancels_in_flight_capture() {
        let browser = browser();
        let capture = browser.cancel.clone();
        drop(browser);
        assert!(capture.is_cancelled());
    }

    #[test]
    fn another_saved_login_can_fill_after_a_successful_fill() {
        let mut browser = browser();
        let first = browser.begin_fill(Uuid::new_v4());
        assert!(browser.mark_filled(first));
        assert!(!browser.filling);
        let credential = Uuid::new_v4();
        let second = browser.begin_fill(credential);
        assert!(browser.filling && !browser.filled);
        assert_eq!(browser.credential, Some(credential));
        assert!(!browser.fill_active(first));
        assert!(!browser.mark_filled(first));
        assert!(browser.filling && !browser.filled);
        assert!(browser.mark_filled(second));
    }

    #[tokio::test]
    async fn closing_browser_aborts_its_old_queue_watcher() {
        use std::sync::atomic::{AtomicBool, Ordering};
        let parent = CancellationToken::new();
        let wake = parent.clone();
        let fired = Arc::new(AtomicBool::new(false));
        let callback = fired.clone();
        let mut browser = browser();
        browser.cancel = parent.child_token();
        browser.close_task = Some(tokio::spawn(async move {
            wake.cancelled().await;
            callback.store(true, Ordering::SeqCst);
        }));
        tokio::task::yield_now().await;
        drop(browser);
        assert!(!parent.is_cancelled());
        parent.cancel();
        tokio::task::yield_now().await;
        assert!(!fired.load(Ordering::SeqCst));
    }
}
