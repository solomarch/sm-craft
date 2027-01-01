//! Interactive binary-search mod bisector to isolate crashing mods across rounds.

use crate::paths::Paths;
use anyhow::{anyhow, Result};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Outcome {
    Works,
    Broken,
    Unsure,
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct BisectState {
    pub active: bool,
    pub round: u32,
    pub suspects: Vec<String>,
    /// Subset of `suspects` currently disabled for this round's test.
    pub disabled_half: Vec<String>,
    pub culprit: Option<String>,
}

fn state_path(paths: &Paths, id: &str) -> PathBuf {
    paths.instance_dir(id).join("bisect.json")
}

fn mods_dir(paths: &Paths, id: &str) -> PathBuf {
    paths.game_dir(id).join("mods")
}

pub fn load(paths: &Paths, id: &str) -> Option<BisectState> {
    let raw = std::fs::read_to_string(state_path(paths, id)).ok()?;
    serde_json::from_str(&raw).ok()
}

fn save(paths: &Paths, id: &str, st: &BisectState) -> Result<()> {
    let p = state_path(paths, id);
    if let Some(parent) = p.parent() {
        std::fs::create_dir_all(parent)?;
    }
    Ok(crate::paths::atomic_write(&p, serde_json::to_vec_pretty(st)?.as_slice())?)
}

fn set_enabled(mods: &Path, jar: &str, enabled: bool) {
    let en = mods.join(jar);
    let dis = mods.join(format!("{jar}.disabled"));
    if enabled {
        if !en.exists() && dis.exists() {
            let _ = std::fs::rename(&dis, &en);
        }
    } else if en.exists() && !dis.exists() {
        let _ = std::fs::rename(&en, &dis);
    }
}

fn is_protected(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    lower == "smcraft-client.jar"
        || lower == "solocraft-client.jar"
        || lower.starts_with("fabric-api-")
        || lower.starts_with("fabric-api.")
}

pub fn start(paths: &Paths, id: &str) -> Result<BisectState> {
    let mods = mods_dir(paths, id);
    let mut suspects = Vec::new();
    if let Ok(rd) = std::fs::read_dir(&mods) {
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().to_string();
            if name.ends_with(".jar") && e.path().is_file() && !is_protected(&name) {
                suspects.push(name);
            }
        }
    }
    suspects.sort();
    if suspects.len() < 2 {
        return Err(anyhow!("Need at least 2 enabled non-API mods to bisect."));
    }
    let mid = suspects.len() / 2;
    let disabled_half: Vec<String> = suspects[..mid].to_vec();
    for jar in &disabled_half {
        set_enabled(&mods, jar, false);
    }
    let st = BisectState {
        active: true,
        round: 1,
        suspects,
        disabled_half,
        culprit: None,
    };
    save(paths, id, &st)?;
    Ok(st)
}

pub fn step(paths: &Paths, id: &str, outcome: Outcome) -> Result<BisectState> {
    let mut st = load(paths, id).ok_or_else(|| anyhow!("No active mod bisect session"))?;
    let mods = mods_dir(paths, id);
    if outcome == Outcome::Unsure {
        // Rotate split: re-enable current disabled_half and disable the other half to re-test.
        let other: Vec<String> = st
            .suspects
            .iter()
            .filter(|j| !st.disabled_half.contains(j))
            .cloned()
            .collect();
        for jar in &st.disabled_half {
            set_enabled(&mods, jar, true);
        }
        for jar in &other {
            set_enabled(&mods, jar, false);
        }
        st.disabled_half = other;
        st.round += 1;
        save(paths, id, &st)?;
        return Ok(st);
    }

    // Works => crash was in disabled_half; Broken => crash is in the remaining enabled half.
    let next_suspects: Vec<String> = match outcome {
        Outcome::Works => st.disabled_half.clone(),
        Outcome::Broken => st
            .suspects
            .iter()
            .filter(|j| !st.disabled_half.contains(j))
            .cloned()
            .collect(),
        Outcome::Unsure => unreachable!(),
    };

    // Re-enable all previous suspects cleanly before applying the next split.
    for jar in &st.suspects {
        set_enabled(&mods, jar, true);
    }

    if next_suspects.len() <= 1 {
        let culprit = next_suspects.into_iter().next();
        let done = BisectState {
            active: false,
            round: st.round,
            suspects: vec![],
            disabled_half: vec![],
            culprit,
        };
        let _ = std::fs::remove_file(state_path(paths, id));
        return Ok(done);
    }

    let mid = next_suspects.len() / 2;
    let next_disabled: Vec<String> = next_suspects[..mid].to_vec();
    for jar in &next_disabled {
        set_enabled(&mods, jar, false);
    }
    let next = BisectState {
        active: true,
        round: st.round + 1,
        suspects: next_suspects,
        disabled_half: next_disabled,
        culprit: None,
    };
    save(paths, id, &next)?;
    Ok(next)
}

pub fn restore_all(paths: &Paths, id: &str) -> Result<()> {
    let mods = mods_dir(paths, id);
    if let Some(st) = load(paths, id) {
        for jar in &st.suspects {
            set_enabled(&mods, jar, true);
        }
    }
    let _ = std::fs::remove_file(state_path(paths, id));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn binary_search_isolates_culprit_and_restores_all() {
        let base = std::env::temp_dir().join(format!("smcraft-bisect-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let paths = Paths::new(base.clone());
        let mods = mods_dir(&paths, "pack");
        std::fs::create_dir_all(&mods).unwrap();
        for name in ["a.jar", "b.jar", "bad.jar", "d.jar"] {
            std::fs::write(mods.join(name), b"x").unwrap();
        }
        let s1 = start(&paths, "pack").unwrap();
        assert_eq!(s1.round, 1);
        assert_eq!(s1.disabled_half, vec!["a.jar", "b.jar"]);
        assert!(mods.join("a.jar.disabled").exists());
        assert!(mods.join("bad.jar").exists());

        // "bad.jar" is in the enabled half, so game is still Broken
        let s2 = step(&paths, "pack", Outcome::Broken).unwrap();
        assert!(s2.active);
        assert_eq!(s2.suspects, vec!["bad.jar", "d.jar"]);
        assert_eq!(s2.disabled_half, vec!["bad.jar"]);

        // Now "bad.jar" is disabled, so game Works -> culprit isolated!
        let s3 = step(&paths, "pack", Outcome::Works).unwrap();
        assert!(!s3.active);
        assert_eq!(s3.culprit.as_deref(), Some("bad.jar"));
        for name in ["a.jar", "b.jar", "bad.jar", "d.jar"] {
            assert!(mods.join(name).exists(), "{name} should be restored");
        }
        let _ = std::fs::remove_dir_all(&base);
    }
}
