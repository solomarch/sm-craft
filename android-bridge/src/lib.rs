use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};
use jni::JNIEnv;
use once_cell::sync::OnceCell;
use serde::Serialize;
use solocraft_core::events::EventSink;
use solocraft_core::models::{GameState, LogLine, Progress, Settings};
use solocraft_core::modrinth::{SearchQuery, VersionMigrationPlan};
use solocraft_core::{curseforge, install, java, launch, loaders, modrinth, storage, versions, Engine};
use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::PathBuf;
use std::sync::Arc;
use tokio::runtime::Runtime;

static RT: OnceCell<Runtime> = OnceCell::new();
static ENGINE: OnceCell<Arc<Engine>> = OnceCell::new();

struct NullSink;
impl EventSink for NullSink {
    fn progress(&self, _p: Progress) {}
    fn log(&self, _l: LogLine) {}
    fn state(&self, _s: GameState) {}
}

#[derive(Serialize)]
struct OkResp<T: Serialize> {
    ok: bool,
    data: T,
}

#[derive(Serialize)]
struct ErrResp {
    ok: bool,
    error: String,
}

fn rt() -> Result<&'static Runtime, String> {
    RT.get_or_try_init(|| Runtime::new().map_err(|e| format!("Failed to start async runtime: {e}")))
}

fn get_str(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|x| x.into()).unwrap_or_default()
}

fn ret_json<T: Serialize>(env: &mut JNIEnv, res: Result<T, String>) -> jstring {
    let json = match res {
        Ok(data) => serde_json::to_string(&OkResp { ok: true, data }).unwrap_or_else(|e| {
            serde_json::to_string(&ErrResp {
                ok: false,
                error: e.to_string(),
            })
            .unwrap_or_else(|_| r#"{"ok":false,"error":"Serialization error"}"#.to_string())
        }),
        Err(error) => serde_json::to_string(&ErrResp { ok: false, error })
            .unwrap_or_else(|_| r#"{"ok":false,"error":"Serialization error"}"#.to_string()),
    };
    env.new_string(json)
        .map(|s| s.into_raw())
        .unwrap_or(std::ptr::null_mut())
}

fn panic_message(payload: Box<dyn std::any::Any + Send>) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        format!("Internal panic: {s}")
    } else if let Some(s) = payload.downcast_ref::<String>() {
        format!("Internal panic: {s}")
    } else {
        "Internal panic".to_string()
    }
}

fn jni_call<T: Serialize>(
    env: &mut JNIEnv,
    f: impl FnOnce(&mut JNIEnv) -> Result<T, String>,
) -> jstring {
    let res = match catch_unwind(AssertUnwindSafe(|| f(env))) {
        Ok(r) => r,
        Err(payload) => Err(panic_message(payload)),
    };
    ret_json(env, res)
}

fn engine() -> Result<&'static Arc<Engine>, String> {
    ENGINE.get().ok_or_else(|| "Engine not initialized".to_string())
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_init(
    mut env: JNIEnv,
    _cls: JClass,
    data_dir: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let dir = PathBuf::from(get_str(env, &data_dir));
        if let Some(existing) = ENGINE.get() {
            return if existing.paths().root == dir {
                Ok("already initialized")
            } else {
                Err(format!(
                    "Engine already initialized with a different data_dir: {}",
                    existing.paths().root.display()
                ))
            };
        }
        let created = Engine::new(dir.clone()).map_err(|e| format!("{e:#}"))?;
        if ENGINE.set(created).is_err() {
            if let Some(existing) = ENGINE.get() {
                if existing.paths().root != dir {
                    return Err(format!(
                        "Engine already initialized with a different data_dir: {}",
                        existing.paths().root.display()
                    ));
                }
            }
            Ok("already initialized")
        } else {
            Ok("ok")
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listInstances(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    jni_call(&mut env, |_env| engine().map(|e| e.store.list_instances()))
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_createInstance(
    mut env: JNIEnv,
    _cls: JClass,
    name: JString,
    mc_version: JString,
    group: JString,
    loader: JString,
    loader_version: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let name = get_str(env, &name);
        let mc = get_str(env, &mc_version);
        let grp = get_str(env, &group);
        let ldr = get_str(env, &loader);
        let mut lv = get_str(env, &loader_version);
        let e = engine()?;
        let runtime = rt()?;
        runtime.block_on(async {
            if ldr != "vanilla" && lv.trim().is_empty() {
                lv = loaders::latest_loader_version(&ldr, &mc)
                    .await
                    .map_err(|er| format!("{er:#}"))?;
            }
            let mut inst = e.store.create_instance(&name, &mc, &grp).map_err(|er| format!("{er:#}"))?;
            if ldr != "vanilla" {
                inst.loader = ldr;
                inst.loader_version = lv;
                e.store.save_instance(&inst).map_err(|er| format!("{er:#}"))?;
            }
            Ok(inst)
        })
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_deleteInstance(
    mut env: JNIEnv,
    _cls: JClass,
    id: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &id);
        engine()?.store.delete_instance(&id).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listVersions(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    jni_call(&mut env, |_env| {
        let e = engine()?;
        let runtime = rt()?;
        runtime
            .block_on(versions::list_versions(e.paths()))
            .map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listMods(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let e = engine()?;
        let runtime = rt()?;
        runtime
            .block_on(modrinth::list_mods(e.paths(), &id))
            .map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_setModEnabled(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    filename: JString,
    enabled: jboolean,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let file = get_str(env, &filename);
        let en = enabled != 0;
        let e = engine()?;
        modrinth::set_mod_enabled(e.paths(), &id, &file, en).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_removeMod(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    filename: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let file = get_str(env, &filename);
        let e = engine()?;
        modrinth::remove_mod(e.paths(), &id, &file).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_searchMods(
    mut env: JNIEnv,
    _cls: JClass,
    source: JString,
    query: JString,
    mc_version: JString,
    loader: JString,
    sort: JString,
    offset: jint,
) -> jstring {
    jni_call(&mut env, |env| {
        let src = get_str(env, &source);
        let q = get_str(env, &query);
        let mc = get_str(env, &mc_version);
        let ldr = get_str(env, &loader);
        let srt = get_str(env, &sort);
        let off = (offset.max(0)) as u32;
        let e = engine()?;
        let runtime = rt()?;
        let sq = SearchQuery {
            query: q,
            project_type: "mod".into(),
            mc_version: if mc.is_empty() { None } else { Some(mc) },
            loader: if ldr.is_empty() || ldr == "vanilla" { None } else { Some(ldr) },
            categories: vec![],
            sort: if srt.is_empty() { "downloads".into() } else { srt },
            offset: off,
            limit: 20,
        };
        runtime.block_on(async {
            if src == "curseforge" {
                curseforge::search(&e.store, &sq).await.map_err(|er| format!("{er:#}"))
            } else {
                modrinth::search(&sq).await.map_err(|er| format!("{er:#}"))
            }
        })
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_installMod(
    mut env: JNIEnv,
    _cls: JClass,
    source: JString,
    inst_id: JString,
    project_id: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let src = get_str(env, &source);
        let id = get_str(env, &inst_id);
        let pid = get_str(env, &project_id);
        let e = engine()?;
        let runtime = rt()?;
        let inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let sink = NullSink;
        runtime.block_on(async {
            if src == "curseforge" {
                curseforge::install_mod(&e.store, &inst, &pid, &sink)
                    .await
                    .map_err(|er| format!("{er:#}"))
            } else {
                modrinth::install_mod(e.paths(), &inst, &pid, &sink)
                    .await
                    .map_err(|er| format!("{er:#}"))
            }
        })
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_planVersionChange(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    mc_version: JString,
    loader: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let mc = get_str(env, &mc_version);
        let ldr = get_str(env, &loader);
        let e = engine()?;
        let runtime = rt()?;
        runtime
            .block_on(modrinth::plan_version_migration(&e.store, &id, &mc, &ldr))
            .map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_applyVersionChange(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    mc_version: JString,
    loader: JString,
    plan_json: JString,
    as_copy: jboolean,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let mc = get_str(env, &mc_version);
        let ldr = get_str(env, &loader);
        let pj = get_str(env, &plan_json);
        let copy = as_copy != 0;
        let e = engine()?;
        let src_inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let (target_id, mut inst) = if copy {
            let copy_name = format!("{} ({})", src_inst.name, mc);
            let copied = e.store.duplicate_instance(&id, &copy_name).map_err(|er| format!("{er:#}"))?;
            let cid = copied.id.clone();
            (cid, copied)
        } else {
            (id.clone(), src_inst)
        };
        let op_res = rt().and_then(|runtime| {
            runtime.block_on(async {
                let lv = if ldr != "vanilla" {
                    loaders::latest_loader_version(&ldr, &mc)
                        .await
                        .map_err(|er| format!("{er:#}"))?
                } else {
                    String::new()
                };
                if !pj.trim().is_empty() && pj.trim() != "null" {
                    let plan: VersionMigrationPlan =
                        serde_json::from_str(&pj).map_err(|er| format!("Invalid plan: {er}"))?;
                    let sink = NullSink;
                    modrinth::apply_version_migration(e.paths(), &target_id, &plan, &sink)
                        .await
                        .map_err(|er| format!("{er:#}"))?;
                }
                inst.mc_version = mc;
                inst.loader = ldr;
                inst.loader_version = lv;
                e.store.save_instance(&inst).map_err(|er| format!("{er:#}"))?;
                Ok(inst)
            })
        });
        if op_res.is_err() && copy {
            let _ = e.store.delete_instance(&target_id);
        }
        op_res
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listAccounts(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    jni_call(&mut env, |_env| engine().map(|e| e.store.load_accounts()))
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_addOfflineAccount(
    mut env: JNIEnv,
    _cls: JClass,
    username: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let user = get_str(env, &username);
        engine()?.store.add_offline_account(&user).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_setActiveAccount(
    mut env: JNIEnv,
    _cls: JClass,
    id: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &id);
        engine()?.store.set_active_account(&id).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_getSettings(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    jni_call(&mut env, |_env| engine().map(|e| e.store.load_settings()))
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_saveSettings(
    mut env: JNIEnv,
    _cls: JClass,
    json: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let raw = get_str(env, &json);
        let e = engine()?;
        let s: Settings = serde_json::from_str(&raw).map_err(|er| format!("{er}"))?;
        e.store.save_settings(&s).map_err(|er| format!("{er:#}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_storageUsage(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    jni_call(&mut env, |_env| engine().map(|e| storage::usage(&e.paths().root)))
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct AndroidLaunchSpec {
    instance_id: String,
    instance_name: String,
    mc_version: String,
    loader: String,
    java_major: u32,
    main_class: String,
    classpath: Vec<String>,
    args: Vec<String>,
    env: BTreeMap<String, String>,
    game_dir: String,
    assets_dir: String,
    natives_dir: String,
    player_name: String,
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_prepareLaunch(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let id = get_str(env, &inst_id);
        let e = engine()?;
        let runtime = rt()?;
        let paths = e.paths().clone();
        let inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let account = match e.store.resolve_account(&inst) {
            Some(a) => a,
            None => e.store.add_offline_account("Player").map_err(|er| format!("{er:#}"))?,
        };
        let sink = NullSink;
        runtime.block_on(async {
            let (version, _loader_ver) = loaders::load_effective_version(&paths, &inst)
                .await
                .map_err(|er| format!("{er:#}"))?;
            let major = java::required_major(&version);
            let game_dir = paths.game_dir(&id);
            tokio::fs::create_dir_all(&game_dir)
                .await
                .map_err(|er| format!("{er:#}"))?;
            let plan = install::install_version(&paths, &version, &game_dir, &sink, &id)
                .await
                .map_err(|er| format!("{er:#}"))?;
            let natives_dir = paths.natives_dir(&id);
            tokio::fs::create_dir_all(&natives_dir)
                .await
                .map_err(|er| format!("{er:#}"))?;
            let built = launch::build(&paths, &inst, &version, &plan, &account, None, &natives_dir, &game_dir);
            Ok(AndroidLaunchSpec {
                instance_id: id,
                instance_name: inst.name,
                mc_version: inst.mc_version,
                loader: inst.loader,
                java_major: major,
                main_class: if version.main_class.is_empty() {
                    "net.minecraft.client.main.Main".into()
                } else {
                    version.main_class.clone()
                },
                classpath: plan.classpath.iter().map(|p| p.to_string_lossy().to_string()).collect(),
                args: built.args,
                env: built.env.into_iter().collect(),
                game_dir: game_dir.to_string_lossy().to_string(),
                assets_dir: paths.assets().to_string_lossy().to_string(),
                natives_dir: natives_dir.to_string_lossy().to_string(),
                player_name: account.username,
            })
        })
    })
}
