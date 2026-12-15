// hello there (general kenobi)
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#[path = "../fixture.rs"]
mod fixture;
use std::{
    path::PathBuf,
    time::{Duration, Instant},
};
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    window::WindowBuilder,
};
use wry::{WebContext, WebViewBuilder};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let event_loop = EventLoop::new();
    let window = WindowBuilder::new()
        .with_title("Accounts / WebView baseline")
        .with_inner_size(LogicalSize::new(1080., 720.))
        .build(&event_loop)?;
    let profile = fixture::argument("--profile")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            std::env::temp_dir().join(format!("accounts-webview-prototype-{}", std::process::id()))
        });
    std::fs::create_dir_all(&profile)?;
    let mut context = WebContext::new(Some(profile));
    let html = include_str!("../../ui/webview.html").replace(
        "__FIXTURE__",
        &serde_json::to_string(&fixture::accounts(fixture::sample_count()))?,
    );
    let ready = fixture::argument("--ready-file");
    let webview = WebViewBuilder::new_with_web_context(&mut context)
        .with_html(&html)
        .with_ipc_handler(move |request| {
            if request.body() == "ready" {
                if let Some(path) = &ready {
                    let _ = std::fs::write(path, b"ready");
                }
            }
        })
        .build(&window)?;
    let deadline = Instant::now()
        + Duration::from_secs(
            fixture::argument("--quit-after")
                .and_then(|v| v.parse().ok())
                .unwrap_or(3600),
        );
    event_loop.run(move |event, _, flow| {
        let _keep_alive = (&webview, &context);
        *flow = ControlFlow::WaitUntil(deadline);
        if Instant::now() >= deadline {
            *flow = ControlFlow::Exit;
        }
        if let Event::WindowEvent {
            event: WindowEvent::CloseRequested,
            ..
        } = event
        {
            *flow = ControlFlow::Exit;
        }
    });
}
