// it's free real estate
use std::{env, fs, path::PathBuf};

fn main() {
    println!("cargo:rerun-if-changed=../src/ui.rs");
    let source = fs::read_to_string("../src/ui.rs").expect("read shared auxiliary UI host");
    let hook = "    pub fn post(&self, wid: WindowId, json: &str) {";
    assert_eq!(
        source.matches(hook).count(),
        1,
        "shared UI post hook changed; review native adapter"
    );
    let mut adapted = source.replacen(
        hook,
        &format!("{hook}\n        if crate::bridge::deliver(wid, json) {{ return; }}"),
        1,
    );
    assert_eq!(
        source.split("#[cfg(test)]").next().unwrap().matches("WindowBuilder::new()").count(),
        1,
        "shared auxiliary window builder changed; review native adapter"
    );
    assert!(
        source.contains("use tao::platform::windows::WindowExtWindows;"),
        "shared auxiliary imports changed; review native adapter"
    );
    // Tao and winit otherwise register incompatible procedures under "Window Class".
    adapted = adapted
        .replace(
            "use tao::platform::windows::WindowExtWindows;",
            "use tao::platform::windows::{WindowExtWindows, WindowBuilderExtWindows};",
        )
        .replace(
            "WindowBuilder::new()",
            "WindowBuilder::new().with_window_classname(\"AccountsSlintAuxiliary\")",
        );
    adapted.push_str(
        r#"
impl Shell {
    pub fn native_connect(&mut self, id: WindowId) { self.main = Some(id); }
    pub fn native_message(&mut self, target: &Target, wid: WindowId, body: &str) {
        let Ok(doc) = serde_json::from_str::<Value>(body) else { return };
        self.main_ipc(target, wid,
            doc["id"].as_str().unwrap_or("").into(),
            doc["action"].as_str().unwrap_or("").into(),
            doc["payload"].clone());
    }
    pub fn native_is_review(&self, id: WindowId) -> bool {
        self.wins.get(&id).is_some_and(|w| matches!(w.kind, Kind::Review { .. }))
    }
}
"#,
    );
    let output = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(output.join("auxiliary.rs"), adapted).expect("write auxiliary adapter");
    let config = slint_build::CompilerConfiguration::new().with_style("fluent".into());
    slint_build::compile_with_config("ui/main.slint", config)
        .expect("compile native application UI");
}
