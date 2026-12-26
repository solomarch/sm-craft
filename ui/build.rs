fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=windows/app.rc");
        println!("cargo:rerun-if-changed=assets/icon.ico");
        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
        let res_path = std::path::Path::new(&out_dir).join("app.res");
        let status = std::process::Command::new("rc.exe")
            .args(["/nologo", "/fo"])
            .arg(&res_path)
            .arg("windows/app.rc")
            .status();
        match status {
            Ok(s) if s.success() => {
                println!("cargo:rustc-link-arg-bins={}", res_path.display());
            }
            Ok(s) => {
                println!("cargo:warning=rc.exe exited with status {s}; exe icon not embedded");
            }
            Err(e) => {
                println!("cargo:warning=rc.exe not found ({e}); exe icon not embedded");
            }
        }
    }
}
