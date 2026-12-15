// the aliens are probably just as confused
use std::{env, fs, path::PathBuf, process::Command};

fn main() {
    println!("cargo:rerun-if-changed=../assets/orbit.ico");
    let target = env::var("TARGET").unwrap();
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let script = out.join("orbit.rc");
    fs::write(&script, "1 ICON \"../assets/orbit.ico\"\n").unwrap();
    let resource = out.join("orbit.res");
    let mut rc = find_msvc_tools::find(&target, "rc.exe").unwrap_or_else(|| Command::new("rc.exe"));
    let status = rc
        .args(["/nologo", "/fo"])
        .arg(&resource)
        .arg(script)
        .status()
        .expect("Windows SDK resource compiler (rc.exe) required");
    assert!(status.success(), "Could not compile Orbit icon");
    println!("cargo:rustc-link-arg={}", resource.display());
}
