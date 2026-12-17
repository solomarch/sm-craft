//! Async operations on top of the core engine. Errors are turned into plain strings for the UI.
use solocraft_core::models::{Instance, VersionEntry};
use solocraft_core::{loaders, versions, Engine};
use std::sync::Arc;

pub type Res<T> = Result<T, String>;

pub fn err<E: std::fmt::Display>(e: E) -> String {
    format!("{e:#}")
}

pub async fn list_versions(engine: Arc<Engine>) -> Res<Vec<VersionEntry>> {
    let paths = engine.paths().clone();
    versions::list_versions(&paths).await.map_err(err)
}

pub async fn list_loader_versions(loader: String, mc: String) -> Res<Vec<String>> {
    if loader == "vanilla" {
        return Ok(vec![]);
    }
    let v = loaders::list_loader_versions(&loader, &mc).await.map_err(err)?;
    Ok(v.into_iter().map(|x| x.version).collect())
}

/// Creates an instance with an optional loader; the loader version is checked against the MC version first.
pub async fn create_instance(
    engine: Arc<Engine>,
    name: String,
    mc: String,
    group: String,
    loader: String,
    loader_version: String,
) -> Res<Instance> {
    let mut lv = loader_version;
    if loader != "vanilla" {
        if lv.trim().is_empty() {
            lv = loaders::latest_loader_version(&loader, &mc).await.map_err(err)?;
        } else {
            let list = loaders::list_loader_versions(&loader, &mc).await.map_err(err)?;
            if !list.iter().any(|v| v.version == lv) {
                return Err(format!("{loader} {lv} does not support Minecraft {mc}"));
            }
        }
    }
    let mut inst = engine.store.create_instance(&name, &mc, &group).map_err(err)?;
    if loader != "vanilla" {
        inst.loader = loader;
        inst.loader_version = lv;
        engine.store.save_instance(&inst).map_err(err)?;
    }
    Ok(inst)
}

pub async fn change_loader(engine: Arc<Engine>, id: String, loader: String, loader_version: String) -> Res<Instance> {
    if engine.is_running(&id) {
        return Err("Stop the game before changing its loader".into());
    }
    let mut inst = engine.store.get_instance(&id).map_err(err)?;
    let mut lv = loader_version;
    if loader != "vanilla" {
        let list = loaders::list_loader_versions(&loader, &inst.mc_version).await.map_err(err)?;
        if lv.trim().is_empty() || !list.iter().any(|v| v.version == lv) {
            lv = loaders::latest_loader_version(&loader, &inst.mc_version).await.map_err(err)?;
        }
    } else {
        lv = String::new();
    }
    inst.loader = loader;
    inst.loader_version = lv;
    engine.store.save_instance(&inst).map_err(err)?;
    Ok(inst)
}

pub fn delete_instance(engine: &Engine, id: &str) -> Res<()> {
    if engine.is_running(id) {
        return Err("Stop the game before deleting this instance".into());
    }
    engine.store.delete_instance(id).map_err(err)
}

/// Opens a folder in the system file manager (creating it first).
pub fn open_dir(dir: std::path::PathBuf) -> Res<()> {
    std::fs::create_dir_all(&dir).map_err(err)?;
    open::that(dir).map_err(err)
}

/// Opens a well-known folder inside an instance. Only these names are accepted.
pub fn open_instance_sub(engine: &Engine, id: &str, kind: &str) -> Res<()> {
    let sub = match kind {
        "game" => "",
        "worlds" => "saves",
        "mods" => "mods",
        "resourcepacks" => "resourcepacks",
        "shaders" => "shaderpacks",
        "screenshots" => "screenshots",
        "config" => "config",
        "logs" => "logs",
        _ => return Err(format!("Unknown folder: {kind}")),
    };
    engine.store.get_instance(id).map_err(err)?;
    let dir = engine.paths().game_dir(id);
    open_dir(if sub.is_empty() { dir } else { dir.join(sub) })
}

/// An instance as shown in a pick list.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Item {
    pub id: String,
    pub label: String,
}
impl std::fmt::Display for Item {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.label)
    }
}

pub fn items(engine: &Engine) -> Vec<Item> {
    let mut l = engine.store.list_instances();
    l.sort_by_key(|i| i.name.to_lowercase());
    l.into_iter().map(|i| Item { label: format!("{} ({} {})", i.name, i.loader, i.mc_version), id: i.id }).collect()
}

/// Picks the most recently played instance (or first alphabetically) as default target.
pub fn default_instance_id(engine: &Engine) -> Option<String> {
    let mut l = engine.store.list_instances();
    l.sort_by(|a, b| {
        b.last_played
            .unwrap_or(0)
            .cmp(&a.last_played.unwrap_or(0))
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    l.into_iter().next().map(|i| i.id)
}

pub const TIERS: [(&str, &str, &str); 4] = [
    ("potato", "Potato", "Weak or old PC: short distances, minimal particles, lowest memory use."),
    ("balanced", "Balanced", "Mid-range PC: smooth with good looks."),
    ("performance", "Performance+", "Strong PC: high FPS with crisp quality and longer view distance."),
    ("maxfps", "Max FPS", "Competitive unlocked FPS: VSync off, AO & shadows off, minimal particles & tight Sodium threads."),
];

pub fn tier_name(id: &str) -> &str {
    TIERS.iter().find(|t| t.0 == id).map(|t| t.1).unwrap_or(id)
}

pub fn format_boost_summary(rep: &solocraft_core::booster::BoostReport) -> String {
    let name = tier_name(&rep.plan.tier);
    let n = rep.mods.as_ref().map(|m| m.installed.len()).unwrap_or(0);
    let mut s = format!("FPS Booster applied ({name}).");
    if n > 0 {
        s.push_str(&format!(" {n} mod{} installed.", if n == 1 { "" } else { "s" }));
    }
    if !rep.notes.is_empty() {
        s.push(' ');
        s.push_str(&rep.notes.join(" "));
    }
    s
}
