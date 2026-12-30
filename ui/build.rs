fn find_rc() -> (std::path::PathBuf, Vec<std::path::PathBuf>) {
    if std::process::Command::new("rc.exe").arg("/?").output().is_ok() {
        return (std::path::PathBuf::from("rc.exe"), Vec::new());
    }
    let kits = std::path::Path::new(r"C:\Program Files (x86)\Windows Kits\10");
    if let Ok(entries) = std::fs::read_dir(kits.join("bin")) {
        let mut candidates: Vec<_> = entries
            .flatten()
            .filter_map(|e| {
                let rc = e.path().join("x64").join("rc.exe");
                rc.is_file().then(|| (e.file_name(), rc))
            })
            .collect();
        candidates.sort_by(|a, b| a.0.cmp(&b.0));
        if let Some((ver, newest)) = candidates.pop() {
            let inc_root = kits.join("Include").join(ver);
            let incs = [inc_root.join("um"), inc_root.join("shared")]
                .into_iter()
                .filter(|p| p.is_dir())
                .collect();
            return (newest, incs);
        }
    }
    (std::path::PathBuf::from("rc.exe"), Vec::new())
}

fn main() {
    #[cfg(target_os = "windows")]
    {
        println!("cargo:rerun-if-changed=windows/app.rc");
        println!("cargo:rerun-if-changed=windows/icon.ico");
        println!("cargo:rerun-if-env-changed=CARGO_PKG_VERSION");

        let ver = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".into());
        let maj = std::env::var("CARGO_PKG_VERSION_MAJOR").unwrap_or_else(|_| "0".into());
        let min = std::env::var("CARGO_PKG_VERSION_MINOR").unwrap_or_else(|_| "0".into());
        let pat = std::env::var("CARGO_PKG_VERSION_PATCH").unwrap_or_else(|_| "0".into());

        let out_dir = std::env::var("OUT_DIR").expect("OUT_DIR not set");
        let res_path = std::path::Path::new(&out_dir).join("app.res");
        let (rc, incs) = find_rc();
        let mut cmd = std::process::Command::new(&rc);
        cmd.arg("/nologo");
        for inc in &incs {
            cmd.arg("/I").arg(inc);
        }
        let status = cmd
            .args([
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
