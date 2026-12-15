pub const BRIDGE: &str = "(()=>{const l=new EventTarget();window.__bridge={postMessage:o=>window.ipc.postMessage(JSON.stringify(o)),addEventListener:(t,f)=>l.addEventListener(t,e=>f({data:e.detail}))};window.__deliver=d=>l.dispatchEvent(new CustomEvent('message',{detail:d}));})();";

pub const HOST: &str = "orbit.localhost";

pub fn file(path: &str) -> Option<(&'static [u8], &'static str)> {
    Some(match path {
        "/index.html" => (
            include_bytes!("../ui/index.html"),
            "text/html; charset=utf-8",
        ),
        "/app.js" => (
            include_bytes!("../ui/app.js"),
            "text/javascript; charset=utf-8",
        ),
        "/relay.css" => (include_bytes!("../ui/relay.css"), "text/css; charset=utf-8"),
        "/tools.js" => (
            include_bytes!("../ui/tools.js"),
            "text/javascript; charset=utf-8",
        ),
        "/tools.css" => (include_bytes!("../ui/tools.css"), "text/css; charset=utf-8"),
        "/pm.html" => (include_bytes!("../ui/pm.html"), "text/html; charset=utf-8"),
        "/review.html" => (
            include_bytes!("../ui/review.html"),
            "text/html; charset=utf-8",
        ),
        "/quick.html" => (
            include_bytes!("../ui/quick.html"),
            "text/html; charset=utf-8",
        ),
        "/toolbar.html" => (
            include_bytes!("../ui/toolbar.html"),
            "text/html; charset=utf-8",
        ),
        _ => return None,
    })
}

pub fn url(page: &str) -> String {
    format!("http://{HOST}/{page}")
}

pub fn from_page(uri: &str, page: &str) -> bool {
    url::Url::parse(uri).is_ok_and(|u| {
        u.scheme() == "http"
            && u.host_str() == Some(HOST)
            && u.port().is_none()
            && u.path() == format!("/{page}")
    })
}
