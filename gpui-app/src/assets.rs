//! The WebView app's line icons, served to gpui ahead of the component assets.
use gpui::{AssetSource, Result, SharedString};
use std::borrow::Cow;

pub struct Assets;

const ICONS: &[(&str, &str)] = &[
    (
        "game",
        r#"<path d="M7 7h10c3 0 4 5 4 8s-2 4-4 2l-2-2H9l-2 2c-2 2-4 1-4-2S4 7 7 7Z"/><path d="M7 10v4m-2-2h4m7-1h.01m2 2h.01"/>"#,
    ),
    (
        "sliders",
        r#"<path d="M5 3v5m0 4v9m7-18v10m0 4v4m7-18v3m0 4v11M2 8h6m1 9h6m1-11h6"/>"#,
    ),
    ("wave", r#"<path d="M2 12h4l3-8 5 16 3-8h5"/>"#),
    (
        "settings",
        r#"<path d="m9 3-1 3-3 1-2 3 2 2-1 3 2 3h3l2 3h3l1-3 3-1 2-3-2-2 1-3-2-3h-3l-2-3Z"/><circle cx="12" cy="12" r="3"/>"#,
    ),
    ("plus", r#"<path d="M12 5v14M5 12h14"/>"#),
    (
        "search",
        r#"<circle cx="10" cy="10" r="6"/><path d="m15 15 5 5"/>"#,
    ),
    ("play", r#"<path d="m8 4 12 8-12 8Z"/>"#),
    ("arrow", r#"<path d="M5 12h14m-5-5 5 5-5 5"/>"#),
    (
        "refresh",
        r#"<path d="M20 7v5h-5M4 17v-5h5m10-4a8 8 0 0 0-14-2M5 16a8 8 0 0 0 14 2"/>"#,
    ),
    (
        "download",
        r#"<path d="M12 3v12m-4-4 4 4 4-4M4 16v5h16v-5"/>"#,
    ),
    (
        "shield",
        r#"<path d="m12 3 8 3v6c0 4-4 7-8 9-4-2-8-5-8-9V6Z"/><path d="m8 12 3 3 5-6"/>"#,
    ),
    (
        "users",
        r#"<circle cx="9" cy="8" r="3"/><path d="M3 21v-3a6 6 0 0 1 12 0v3m2-17a3 3 0 0 1 0 6m2 11v-4a5 5 0 0 0-3-4"/>"#,
    ),
    (
        "globe",
        r#"<circle cx="12" cy="12" r="9"/><ellipse cx="12" cy="12" rx="4" ry="9"/><path d="M3 12h18"/>"#,
    ),
    ("close", r#"<path d="m6 6 12 12M6 18 18 6"/>"#),
    (
        "stop",
        r#"<rect x="6" y="6" width="12" height="12" rx="2"/>"#,
    ),
    ("check", r#"<path d="m5 12 5 5 9-10"/>"#),
    ("chevron", r#"<path d="m6 9 6 6 6-6"/>"#),
];

fn icon(path: &str) -> Option<String> {
    let name = path.strip_prefix("orbit/")?;
    let (_, body) = ICONS.iter().find(|(key, _)| *key == name)?;
    Some(format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 24 24" fill="none" stroke="black" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">{body}</svg>"#
    ))
}

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        match icon(path) {
            Some(svg) => Ok(Some(Cow::Owned(svg.into_bytes()))),
            None => gpui_kit_assets::Assets.load(path),
        }
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        gpui_kit_assets::Assets.list(path)
    }
}
