use std::{env, fs, path::PathBuf, process::Command};
fn main() {
    println!("cargo:rerun-if-changed=desktop/app.manifest");
    println!("cargo:rerun-if-changed=assets/app.ico");
    if env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    let root = PathBuf::from(env::var_os("CARGO_MANIFEST_DIR").unwrap());
    // RC's filename parser can lose non-ASCII paths even though CreateProcessW
    // accepts them. Keep every RC argument and resource filename relative to
    // OUT_DIR; setting the working directory uses the Unicode Windows API.
    fs::copy(root.join("assets/app.ico"), out.join("app.ico"))
        .expect("cannot copy the application icon into OUT_DIR");
    fs::copy(root.join("desktop/app.manifest"), out.join("app.manifest"))
        .expect("cannot copy the application manifest into OUT_DIR");
    fs::write(
        out.join("app.rc"),
        "#pragma code_page(65001)\n1 ICON \"app.ico\"\n1 24 \"app.manifest\"\n",
    )
    .expect("cannot write the application resource script");
    let res = out.join("app.res");
    let output = Command::new("rc.exe")
        .current_dir(&out)
        .arg("/nologo")
        .arg("/c65001")
        .arg("/foapp.res")
        .arg("app.rc")
        .output()
        .expect("rc.exe is required to embed app.manifest and app.ico; run scripts/rust.ps1 with the Windows SDK installed");
    assert!(
        output.status.success(),
        "rc.exe failed ({}); the manifest and icon must be embedded:\n{}\n{}",
        output.status,
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr),
    );
    assert!(
        fs::metadata(&res).is_ok_and(|file| file.len() > 0),
        "rc.exe did not produce app.res; refusing to build without the manifest",
    );
    println!("cargo:rustc-link-arg={}", res.display());
    if env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        // RT_MANIFEST/1 is already in app.res. Do not let LINK replace it with
        // its generated UAC-only manifest (losing PerMonitorV2/longPathAware).
        println!("cargo:rustc-link-arg=/MANIFEST:NO");
    }
}
