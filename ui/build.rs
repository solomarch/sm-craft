fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=windows/app.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

        let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let maj = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".into());
        let min = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".into());
        let pat = std::env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".into());

        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
        let res_path = std::path::Path::new(&out_dir).join("app.res");
        let status = std::process::Command::new("rc.exe")
            .args([
                "/nologo",
                &format!("/dVER_MAJOR={maj}"),
                &format!("/dVER_MINOR={min}"),
                &format!("/dVER_PATCH={pat}"),
                &format!("/dVER_STR=\"{ver}\""),
                "/fo",
            ])
            .arg(&res_path)
            .arg("windows/app.rc")
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
            Ok(s) => {
                println!("cargo:warning=rc.exe exited with status {s}; exe icon/metadata not embedded");
            }
            Err(e) => {
                println!("cargo:warning=rc.exe not found ({e}); exe icon/metadata not embedded");
            }
        }
    }
}
