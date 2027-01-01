use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static TMP_SEQ: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Debug)]
pub struct Paths {
    pub root: PathBuf,
}

impl Paths {
    pub fn new(root: PathBuf) -> Self {
        Paths { root }
    }

    pub fn default_root() -> PathBuf {
        let base = dirs::data_dir().unwrap_or_else(|| PathBuf::from("."));
        let sm = base.join("SMCraft");
        let legacy = base.join("SoloCraft");
        if !sm.exists() && legacy.exists() {
            legacy
        } else {
            sm
        }
    }

    pub fn instances(&self) -> PathBuf {
        self.root.join("instances")
    }
    pub fn instance_dir(&self, id: &str) -> PathBuf {
        self.instances().join(id)
    }
    pub fn servers(&self) -> PathBuf {
        self.root.join("servers")
    }
    pub fn standalone_server_dir(&self, id: &str) -> PathBuf {
        self.servers().join(id)
    }
    pub fn standalone_server_file(&self, id: &str) -> PathBuf {
        self.standalone_server_dir(id).join("server.json")
    }
    pub fn instance_file(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join("instance.json")
    }
    pub fn game_dir(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join(".minecraft")
    }
    pub fn natives_dir(&self, id: &str) -> PathBuf {
        self.instance_dir(id).join("natives")
    }
    pub fn libraries(&self) -> PathBuf {
        self.root.join("libraries")
    }
    pub fn assets(&self) -> PathBuf {
        self.root.join("assets")
    }
    pub fn versions(&self) -> PathBuf {
        self.root.join("versions")
    }
    pub fn version_dir(&self, id: &str) -> PathBuf {
        self.versions().join(id)
    }
    pub fn version_json(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.json"))
    }
    pub fn client_jar(&self, id: &str) -> PathBuf {
        self.version_dir(id).join(format!("{id}.jar"))
    }
    pub fn java_dir(&self) -> PathBuf {
        self.root.join("java")
    }
    pub fn meta(&self) -> PathBuf {
        self.root.join("meta")
    }
    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }
    pub fn accounts_file(&self) -> PathBuf {
        self.root.join("accounts.json")
    }

    pub fn ensure_base(&self) -> std::io::Result<()> {
        for d in [
            self.instances(),
            self.servers(),
            self.libraries(),
            self.assets(),
            self.versions(),
            self.java_dir(),
            self.meta(),
        ] {
            std::fs::create_dir_all(d)?;
        }
        Ok(())
    }
}

pub fn path_str(p: &Path) -> String {
    p.to_string_lossy().to_string()
}

/// Returns true if `name` is a reserved Windows device filename (with or without extension).
pub fn is_windows_reserved(name: &str) -> bool {
    let stem = name.split('.').next().unwrap_or(name).trim_end().to_ascii_uppercase();
    matches!(
        stem.as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

/// Validates a single path segment (file name, instance ID, version ID, or directory name).
pub fn is_valid_segment(s: &str) -> bool {
    if s.is_empty() || s.len() > 200 || s == "." || s == ".." {
        return false;
    }
    if s.ends_with('.') || s.ends_with(' ') || s.starts_with(' ') {
        return false;
    }
    if s.chars()
        .any(|c| matches!(c, '/' | '\\' | ':' | '\0' | '<' | '>' | '"' | '|' | '?' | '*') || c.is_control())
    {
        return false;
    }
    !is_windows_reserved(s)
}

/// Returns `Some(name)` when `name` is a safe single filename with no path traversal.
pub fn safe_filename(name: &str) -> Option<String> {
    if is_valid_segment(name) {
        Some(name.to_string())
    } else {
        None
    }
}

/// Validates a relative archive/asset path and normalizes separators cleanly.
/// Rejects absolute paths, drive letters/ADS (`:`), `..`, `.`, control chars, and Windows reserved names.
pub fn safe_rel(raw: &str) -> Option<PathBuf> {
    if raw.is_empty() || raw.contains(':') || raw.chars().any(|c| c.is_control()) {
        return None;
    }
    if raw.starts_with('/') || raw.starts_with('\\') {
        return None;
    }
    let mut out = PathBuf::new();
    for part in raw.split(|c| c == '/' || c == '\\') {
        if part.is_empty() || part == "." {
            continue;
        }
        if part == ".." || !is_valid_segment(part) {
            return None;
        }
        out.push(part);
    }
    if out.as_os_str().is_empty() {
        None
    } else {
        Some(out)
    }
}

/// Generates a unique temp file path adjacent to `dest` so concurrent writers never collide.
pub fn unique_tmp_path(dest: &Path, suffix: &str) -> PathBuf {
    let seq = TMP_SEQ.fetch_add(1, Ordering::Relaxed);
    let pid = std::process::id();
    let name = dest
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("file");
    let dir = dest.parent().unwrap_or_else(|| Path::new("."));
    dir.join(format!(".{name}.{pid}.{seq}.{suffix}"))
}

/// Writes `bytes` to `dest` atomically using a unique sibling temp file and replace-rename.
/// Never deletes `dest` before the rename succeeds.
pub fn atomic_write(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write_inner(dest, bytes, false)
}

/// Same as `atomic_write`, but restricts permissions to owner-only (`0o600`) on Unix.
pub fn atomic_write_private(dest: &Path, bytes: &[u8]) -> std::io::Result<()> {
    atomic_write_inner(dest, bytes, true)
}

fn atomic_write_inner(dest: &Path, bytes: &[u8], private: bool) -> std::io::Result<()> {
    if let Some(parent) = dest.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)?;
        }
    }
    let tmp = unique_tmp_path(dest, "tmp");
    let write_res = (|| -> std::io::Result<()> {
        let mut opts = std::fs::OpenOptions::new();
        opts.write(true).create_new(true);
        #[cfg(unix)]
        if private {
            use std::os::unix::fs::OpenOptionsExt;
            opts.mode(0o600);
        }
        let mut f = opts.open(&tmp)?;
        f.write_all(bytes)?;
        f.sync_all()?;
        Ok(())
    })();
    if let Err(e) = write_res {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    let _ = private;
    if let Err(e) = std::fs::rename(&tmp, dest) {
        let _ = std::fs::remove_file(&tmp);
        return Err(e);
    }
    Ok(())
}

/// Validates a URL uses `https://` or (only in test / explicit loopback) matches an allowlisted host.
pub fn url_matches_host(url: &str, allowed_hosts: &[&str], allow_loopback_http: bool) -> bool {
    let lower = url.to_ascii_lowercase();
    let (rest, is_http) = if let Some(r) = lower.strip_prefix("https://") {
        (r, false)
    } else if allow_loopback_http {
        if let Some(r) = lower.strip_prefix("http://") {
            (r, true)
        } else {
            return false;
        }
    } else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    if authority.is_empty() || authority.contains('@') {
        return false;
    }
    let host = if let Some(after_bracket) = authority.strip_prefix('[') {
        let Some(end) = after_bracket.find(']') else {
            return false;
        };
        let port_part = &after_bracket[end + 1..];
        if !port_part.is_empty() && !port_part.starts_with(':') {
            return false;
        }
        &after_bracket[..end]
    } else {
        authority.split(':').next().unwrap_or("")
    };
    if is_http {
        return matches!(host, "127.0.0.1" | "localhost" | "::1");
    }
    allowed_hosts.iter().any(|h| host == *h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn segment_and_rel_validation() {
        assert!(is_valid_segment("my-instance_1.21.4"));
        assert!(is_valid_segment("a..b.log"));
        assert!(!is_valid_segment(""));
        assert!(!is_valid_segment(".."));
        assert!(!is_valid_segment("."));
        assert!(!is_valid_segment("a/b"));
        assert!(!is_valid_segment("a\\b"));
        assert!(!is_valid_segment("CON"));
        assert!(!is_valid_segment("nul.txt"));
        assert!(!is_valid_segment("foo "));
        assert!(!is_valid_segment("foo."));

        assert_eq!(safe_rel("mods/foo.jar"), Some(PathBuf::from("mods").join("foo.jar")));
        assert!(safe_rel("../evil.jar").is_none());
        assert!(safe_rel("mods/../evil.jar").is_none());
        assert!(safe_rel("/etc/passwd").is_none());
        assert!(safe_rel("C:\\Windows\\evil").is_none());
        assert!(safe_rel("mods/CON.jar").is_none());
    }

    #[test]
    fn url_host_boundary() {
        assert!(url_matches_host("https://cdn.modrinth.com/data/x.jar", &["cdn.modrinth.com"], false));
        assert!(!url_matches_host("https://cdn.modrinth.com.evil.com/x.jar", &["cdn.modrinth.com"], false));
        assert!(!url_matches_host("https://user@cdn.modrinth.com/x.jar", &["cdn.modrinth.com"], false));
        assert!(url_matches_host("http://127.0.0.1:8080/api", &[], true));
        assert!(!url_matches_host("http://127.0.0.1.evil.com/api", &[], true));
        assert!(!url_matches_host("http://127.0.0.1:8080/api", &[], false));
    }
}
