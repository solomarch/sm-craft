//! Instance worlds, servers.dat (binary NBT), resourcepacks, and shaderpacks management.
//! Operations here write straight to the instance game directory even while the game is running.
use crate::paths::{atomic_write, is_valid_segment, safe_filename, Paths};
use anyhow::{anyhow, bail, Result};
use std::io::Cursor;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct PackItem {
    pub name: String,
    pub path: PathBuf,
    pub size_bytes: u64,
    pub is_dir: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerEntry {
    pub name: String,
    pub ip: String,
    pub icon: Option<String>,
}

fn dir_size_limited(dir: &Path, depth: u8) -> u64 {
    if depth > 4 {
        return 0;
    }
    let Ok(rd) = std::fs::read_dir(dir) else { return 0 };
    let mut sum = 0u64;
    for e in rd.flatten() {
        if let Ok(m) = e.metadata() {
            if m.is_dir() {
                sum = sum.saturating_add(dir_size_limited(&e.path(), depth + 1));
            } else {
                sum = sum.saturating_add(m.len());
            }
        }
    }
    sum
}

fn copy_dir_recursive(src: &Path, dst: &Path) -> Result<()> {
    std::fs::create_dir_all(dst)?;
    for e in std::fs::read_dir(src)?.flatten() {
        let ty = e.file_type()?;
        if ty.is_symlink() {
            continue;
        }
        let to = dst.join(e.file_name());
        if ty.is_dir() {
            copy_dir_recursive(&e.path(), &to)?;
        } else {
            std::fs::copy(e.path(), &to)?;
        }
    }
    Ok(())
}

fn pack_dir(paths: &Paths, instance: &str, folder: &str) -> Result<PathBuf> {
    if !is_valid_segment(instance) {
        bail!("Invalid instance ID");
    }
    Ok(paths.game_dir(instance).join(folder))
}

fn list_pack_folder(paths: &Paths, instance: &str, folder: &str) -> Vec<PackItem> {
    let Ok(dir) = pack_dir(paths, instance, folder) else { return vec![] };
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut items = Vec::new();
    for e in rd.flatten() {
        let path = e.path();
        let name = e.file_name().to_string_lossy().to_string();
        if name.starts_with('.') {
            continue;
        }
        let Ok(meta) = e.metadata() else { continue };
        let is_dir = meta.is_dir();
        let lower = name.to_ascii_lowercase();
        if !is_dir && !lower.ends_with(".zip") {
            continue;
        }
        let size_bytes = if is_dir { dir_size_limited(&path, 0) } else { meta.len() };
        items.push(PackItem { name, path, size_bytes, is_dir });
    }
    items.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    items
}

fn install_pack_into(paths: &Paths, instance: &str, folder: &str, src: &Path) -> Result<String> {
    let dst_root = pack_dir(paths, instance, folder)?;
    std::fs::create_dir_all(&dst_root)?;
    let raw_name = src
        .file_name()
        .map(|s| s.to_string_lossy().to_string())
        .ok_or_else(|| anyhow!("Missing pack filename"))?;
    let clean = safe_filename(&raw_name).ok_or_else(|| anyhow!("Invalid pack filename"))?;
    let mut dst = dst_root.join(&clean);
    if dst.exists() {
        let stem = Path::new(&clean)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or(&clean);
        let ext = Path::new(&clean).extension().and_then(|s| s.to_str());
        let mut n = 2usize;
        loop {
            let candidate = match ext {
                Some(e) if !src.is_dir() => format!("{stem} ({n}).{e}"),
                _ => format!("{clean} ({n})"),
            };
            dst = dst_root.join(&candidate);
            if !dst.exists() {
                break;
            }
            n += 1;
        }
    }
    if src.is_dir() {
        copy_dir_recursive(src, &dst)?;
    } else {
        if !clean.to_ascii_lowercase().ends_with(".zip") {
            bail!("Pack archives must be a .zip file or folder");
        }
        std::fs::copy(src, &dst)?;
    }
    Ok(dst.file_name().unwrap().to_string_lossy().to_string())
}

fn remove_pack_from(paths: &Paths, instance: &str, folder: &str, name: &str) -> Result<()> {
    let clean = safe_filename(name).ok_or_else(|| anyhow!("Invalid pack filename"))?;
    let target = pack_dir(paths, instance, folder)?.join(clean);
    if !target.exists() {
        bail!("Pack not found: {name}");
    }
    if target.is_dir() {
        std::fs::remove_dir_all(&target)?;
    } else {
        std::fs::remove_file(&target)?;
    }
    Ok(())
}

pub fn list_resourcepacks(paths: &Paths, instance: &str) -> Vec<PackItem> {
    list_pack_folder(paths, instance, "resourcepacks")
}

pub fn install_resourcepack(paths: &Paths, instance: &str, src: &Path) -> Result<String> {
    install_pack_into(paths, instance, "resourcepacks", src)
}

pub fn remove_resourcepack(paths: &Paths, instance: &str, name: &str) -> Result<()> {
    remove_pack_from(paths, instance, "resourcepacks", name)
}

pub fn list_shaderpacks(paths: &Paths, instance: &str) -> Vec<PackItem> {
    list_pack_folder(paths, instance, "shaderpacks")
}

pub fn install_shaderpack(paths: &Paths, instance: &str, src: &Path) -> Result<String> {
    install_pack_into(paths, instance, "shaderpacks", src)
}

pub const BUNDLED_RESOURCEPACK_NAME: &str = "SM-Craft-OLED-Pack.zip";
pub const BUNDLED_SHADERPACK_NAME: &str = "SM-Craft-OLED-Lite.zip";

const BUNDLED_RESOURCEPACK_BYTES: &[u8] = include_bytes!("../assets/smcraft-oled-resources.zip");
const BUNDLED_SHADERPACK_BYTES: &[u8] = include_bytes!("../assets/smcraft-oled-lite-shaders.zip");

/// Ensures the bundled SM Craft OLED resource pack and lightweight shader pack exist in an instance.
/// Uses a marker file so user-deleted bundled packs are not recreated on subsequent runs.
pub fn ensure_bundled_packs(paths: &Paths, instance: &str) -> Result<(bool, bool)> {
    let rp_dir = pack_dir(paths, instance, "resourcepacks")?;
    let sp_dir = pack_dir(paths, instance, "shaderpacks")?;
    std::fs::create_dir_all(&rp_dir)?;
    std::fs::create_dir_all(&sp_dir)?;
    let marker = paths.game_dir(instance).join(".smcraft-bundled");
    let first_sync = !marker.exists();
    let rp_path = rp_dir.join(BUNDLED_RESOURCEPACK_NAME);
    let sp_path = sp_dir.join(BUNDLED_SHADERPACK_NAME);
    let mut wrote_rp = false;
    let mut wrote_sp = false;
    if first_sync && !rp_path.exists() {
        atomic_write(&rp_path, BUNDLED_RESOURCEPACK_BYTES)?;
        wrote_rp = true;
    }
    let sp_needs_upgrade = match sp_path.metadata() {
        Ok(m) => m.len() < 3000 && m.len() != BUNDLED_SHADERPACK_BYTES.len() as u64,
        Err(_) => first_sync,
    };
    if sp_needs_upgrade {
        atomic_write(&sp_path, BUNDLED_SHADERPACK_BYTES)?;
        wrote_sp = true;
    }
    if first_sync {
        std::fs::write(&marker, b"1")?;
    }
    Ok((wrote_rp, wrote_sp))
}

pub fn remove_shaderpack(paths: &Paths, instance: &str, name: &str) -> Result<()> {
    remove_pack_from(paths, instance, "shaderpacks", name)
}

// ---------- Uncompressed Binary NBT reader/writer for Minecraft `servers.dat` ----------

#[derive(Debug, Clone)]
enum NbtVal {
    Byte(i8),
    Short(i16),
    Int(i32),
    Long(i64),
    Float(f32),
    Double(f64),
    ByteArray(Vec<u8>),
    String(String),
    List(u8, Vec<NbtVal>),
    Compound(Vec<(String, NbtVal)>),
    IntArray(Vec<i32>),
    LongArray(Vec<i64>),
}

impl NbtVal {
    fn tag_id(&self) -> u8 {
        match self {
            NbtVal::Byte(_) => 1,
            NbtVal::Short(_) => 2,
            NbtVal::Int(_) => 3,
            NbtVal::Long(_) => 4,
            NbtVal::Float(_) => 5,
            NbtVal::Double(_) => 6,
            NbtVal::ByteArray(_) => 7,
            NbtVal::String(_) => 8,
            NbtVal::List(_, _) => 9,
            NbtVal::Compound(_) => 10,
            NbtVal::IntArray(_) => 11,
            NbtVal::LongArray(_) => 12,
        }
    }
}

fn read_u8(c: &mut Cursor<&[u8]>) -> Result<u8> {
    use std::io::Read;
    let mut b = [0u8; 1];
    c.read_exact(&mut b)?;
    Ok(b[0])
}
fn read_i16(c: &mut Cursor<&[u8]>) -> Result<i16> {
    use std::io::Read;
    let mut b = [0u8; 2];
    c.read_exact(&mut b)?;
    Ok(i16::from_be_bytes(b))
}
fn read_u16(c: &mut Cursor<&[u8]>) -> Result<u16> {
    use std::io::Read;
    let mut b = [0u8; 2];
    c.read_exact(&mut b)?;
    Ok(u16::from_be_bytes(b))
}
fn read_i32(c: &mut Cursor<&[u8]>) -> Result<i32> {
    use std::io::Read;
    let mut b = [0u8; 4];
    c.read_exact(&mut b)?;
    Ok(i32::from_be_bytes(b))
}
fn read_i64(c: &mut Cursor<&[u8]>) -> Result<i64> {
    use std::io::Read;
    let mut b = [0u8; 8];
    c.read_exact(&mut b)?;
    Ok(i64::from_be_bytes(b))
}
fn read_str(c: &mut Cursor<&[u8]>) -> Result<String> {
    use std::io::Read;
    let len = read_u16(c)? as usize;
    let mut buf = vec![0u8; len];
    c.read_exact(&mut buf)?;
    Ok(String::from_utf8_lossy(&buf).to_string())
}

fn read_payload(c: &mut Cursor<&[u8]>, tag: u8, depth: u8) -> Result<NbtVal> {
    use std::io::Read;
    if depth > 24 {
        bail!("NBT nesting limit exceeded");
    }
    match tag {
        1 => Ok(NbtVal::Byte(read_u8(c)? as i8)),
        2 => Ok(NbtVal::Short(read_i16(c)?)),
        3 => Ok(NbtVal::Int(read_i32(c)?)),
        4 => Ok(NbtVal::Long(read_i64(c)?)),
        5 => Ok(NbtVal::Float(f32::from_bits(read_i32(c)? as u32))),
        6 => Ok(NbtVal::Double(f64::from_bits(read_i64(c)? as u64))),
        7 => {
            let n = read_i32(c)?.max(0) as usize;
            let mut b = vec![0u8; n];
            c.read_exact(&mut b)?;
            Ok(NbtVal::ByteArray(b))
        }
        8 => Ok(NbtVal::String(read_str(c)?)),
        9 => {
            let elem = read_u8(c)?;
            let n = read_i32(c)?.max(0) as usize;
            if n > 100_000 {
                bail!("NBT list too large");
            }
            let mut out = Vec::with_capacity(n);
            for _ in 0..n {
                out.push(read_payload(c, elem, depth + 1)?);
            }
            Ok(NbtVal::List(elem, out))
        }
        10 => {
            let mut entries = Vec::new();
            loop {
                let t = read_u8(c)?;
                if t == 0 {
                    break;
                }
                let name = read_str(c)?;
                let val = read_payload(c, t, depth + 1)?;
                entries.push((name, val));
            }
            Ok(NbtVal::Compound(entries))
        }
        11 => {
            let n = read_i32(c)?.max(0) as usize;
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(read_i32(c)?);
            }
            Ok(NbtVal::IntArray(v))
        }
        12 => {
            let n = read_i32(c)?.max(0) as usize;
            let mut v = Vec::with_capacity(n);
            for _ in 0..n {
                v.push(read_i64(c)?);
            }
            Ok(NbtVal::LongArray(v))
        }
        other => bail!("Unsupported NBT tag id {other}"),
    }
}

fn write_str(out: &mut Vec<u8>, s: &str) {
    let b = s.as_bytes();
    let len = b.len().min(u16::MAX as usize) as u16;
    out.extend_from_slice(&len.to_be_bytes());
    out.extend_from_slice(&b[..len as usize]);
}

fn write_payload(out: &mut Vec<u8>, val: &NbtVal) {
    match val {
        NbtVal::Byte(v) => out.push(*v as u8),
        NbtVal::Short(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtVal::Int(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtVal::Long(v) => out.extend_from_slice(&v.to_be_bytes()),
        NbtVal::Float(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        NbtVal::Double(v) => out.extend_from_slice(&v.to_bits().to_be_bytes()),
        NbtVal::ByteArray(b) => {
            out.extend_from_slice(&(b.len() as i32).to_be_bytes());
            out.extend_from_slice(b);
        }
        NbtVal::String(s) => write_str(out, s),
        NbtVal::List(elem, items) => {
            out.push(*elem);
            out.extend_from_slice(&(items.len() as i32).to_be_bytes());
            for item in items {
                write_payload(out, item);
            }
        }
        NbtVal::Compound(fields) => {
            for (k, v) in fields {
                out.push(v.tag_id());
                write_str(out, k);
                write_payload(out, v);
            }
            out.push(0);
        }
        NbtVal::IntArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
        NbtVal::LongArray(v) => {
            out.extend_from_slice(&(v.len() as i32).to_be_bytes());
            for x in v {
                out.extend_from_slice(&x.to_be_bytes());
            }
        }
    }
}

fn read_servers_nbt(path: &Path) -> Vec<(String, NbtVal)> {
    let Ok(bytes) = std::fs::read(path) else {
        return Vec::new();
    };
    let mut c = Cursor::new(bytes.as_slice());
    let Ok(tag) = read_u8(&mut c) else { return Vec::new() };
    if tag != 10 {
        return Vec::new();
    }
    if read_str(&mut c).is_err() {
        return Vec::new();
    }
    match read_payload(&mut c, 10, 0) {
        Ok(NbtVal::Compound(fields)) => fields,
        _ => Vec::new(),
    }
}

fn write_servers_nbt(path: &Path, root_fields: Vec<(String, NbtVal)>) -> Result<()> {
    let mut out = Vec::with_capacity(256);
    out.push(10);
    write_str(&mut out, "");
    write_payload(&mut out, &NbtVal::Compound(root_fields));
    Ok(atomic_write(path, &out)?)
}

fn servers_dat_path(paths: &Paths, instance: &str) -> Result<PathBuf> {
    if !is_valid_segment(instance) {
        bail!("Invalid instance ID");
    }
    Ok(paths.game_dir(instance).join("servers.dat"))
}

pub fn list_servers(paths: &Paths, instance: &str) -> Vec<ServerEntry> {
    let Ok(dat) = servers_dat_path(paths, instance) else { return vec![] };
    let fields = read_servers_nbt(&dat);
    let Some((_, NbtVal::List(_, items))) = fields.into_iter().find(|(k, _)| k == "servers") else {
        return vec![];
    };
    items
        .into_iter()
        .filter_map(|item| {
            let NbtVal::Compound(f) = item else { return None };
            let mut name = String::new();
            let mut ip = String::new();
            let mut icon = None;
            for (k, v) in f {
                if let NbtVal::String(s) = v {
                    match k.as_str() {
                        "name" => name = s,
                        "ip" => ip = s,
                        "icon" => icon = Some(s),
                        _ => {}
                    }
                }
            }
            if ip.trim().is_empty() {
                None
            } else {
                Some(ServerEntry {
                    name: if name.trim().is_empty() { ip.clone() } else { name },
                    ip,
                    icon,
                })
            }
        })
        .collect()
}

pub fn add_server(paths: &Paths, instance: &str, name: &str, ip: &str) -> Result<()> {
    let ip = ip.trim();
    if ip.is_empty() {
        bail!("Server address cannot be empty");
    }
    let clean_name = if name.trim().is_empty() { ip } else { name.trim() };
    let dat = servers_dat_path(paths, instance)?;
    if let Some(p) = dat.parent() {
        std::fs::create_dir_all(p)?;
    }
    let mut root_fields = read_servers_nbt(&dat);
    let mut list = match root_fields.iter().position(|(k, _)| k == "servers") {
        Some(idx) => match root_fields.remove(idx).1 {
            NbtVal::List(_, items) => items,
            _ => Vec::new(),
        },
        None => Vec::new(),
    };
    list.push(NbtVal::Compound(vec![
        ("ip".into(), NbtVal::String(ip.to_string())),
        ("name".into(), NbtVal::String(clean_name.to_string())),
    ]));
    root_fields.push(("servers".into(), NbtVal::List(10, list)));
    write_servers_nbt(&dat, root_fields)
}

pub fn remove_server(paths: &Paths, instance: &str, idx: usize) -> Result<()> {
    let dat = servers_dat_path(paths, instance)?;
    let mut root_fields = read_servers_nbt(&dat);
    let Some(pos) = root_fields.iter().position(|(k, _)| k == "servers") else {
        return Ok(());
    };
    let NbtVal::List(_, mut items) = root_fields.remove(pos).1 else {
        return Ok(());
    };
    if idx < items.len() {
        items.remove(idx);
    }
    root_fields.push(("servers".into(), NbtVal::List(10, items)));
    write_servers_nbt(&dat, root_fields)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn servers_dat_nbt_round_trip() {
        let root = std::env::temp_dir().join(format!("sc-srvdat-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let paths = Paths::new(root.clone());
        let inst_id = "test-inst";
        std::fs::create_dir_all(paths.game_dir(inst_id)).unwrap();

        assert!(list_servers(&paths, inst_id).is_empty());
        add_server(&paths, inst_id, "Hypixel", "mc.hypixel.net").unwrap();
        add_server(&paths, inst_id, "", "play.example.org:25566").unwrap();

        let list = list_servers(&paths, inst_id);
        assert_eq!(list.len(), 2);
        assert_eq!(list[0].name, "Hypixel");
        assert_eq!(list[0].ip, "mc.hypixel.net");
        assert_eq!(list[1].name, "play.example.org:25566");

        remove_server(&paths, inst_id, 0).unwrap();
        let after = list_servers(&paths, inst_id);
        assert_eq!(after.len(), 1);
        assert_eq!(after[0].ip, "play.example.org:25566");

        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn resourcepacks_and_shaderpacks_install_list_remove() {
        let root = std::env::temp_dir().join(format!("sc-packs-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&root).unwrap();
        let paths = Paths::new(root.clone());
        let inst_id = "test-inst";
        std::fs::create_dir_all(paths.game_dir(inst_id)).unwrap();

        let rp_src = root.join("Faithful.zip");
        std::fs::write(&rp_src, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();
        let sp_src = root.join("Complementary.zip");
        std::fs::write(&sp_src, b"PK\x05\x06\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0\0").unwrap();

        assert_eq!(install_resourcepack(&paths, inst_id, &rp_src).unwrap(), "Faithful.zip");
        assert_eq!(install_shaderpack(&paths, inst_id, &sp_src).unwrap(), "Complementary.zip");
        assert_eq!(list_resourcepacks(&paths, inst_id).len(), 1);
        assert_eq!(list_shaderpacks(&paths, inst_id).len(), 1);

        remove_resourcepack(&paths, inst_id, "Faithful.zip").unwrap();
        remove_shaderpack(&paths, inst_id, "Complementary.zip").unwrap();
        assert!(list_resourcepacks(&paths, inst_id).is_empty());
        assert!(list_shaderpacks(&paths, inst_id).is_empty());

        let (wrote_rp, wrote_sp) = ensure_bundled_packs(&paths, inst_id).unwrap();
        assert!(wrote_rp && wrote_sp);
        assert!(list_resourcepacks(&paths, inst_id).iter().any(|p| p.name == BUNDLED_RESOURCEPACK_NAME));
        assert!(list_shaderpacks(&paths, inst_id).iter().any(|p| p.name == BUNDLED_SHADERPACK_NAME));
        remove_resourcepack(&paths, inst_id, BUNDLED_RESOURCEPACK_NAME).unwrap();
        remove_shaderpack(&paths, inst_id, BUNDLED_SHADERPACK_NAME).unwrap();
        assert_eq!(ensure_bundled_packs(&paths, inst_id).unwrap(), (false, false));

        let _ = std::fs::remove_dir_all(&root);
    }
}
