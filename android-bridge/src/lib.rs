use jni::objects::{JClass, JString};
use jni::sys::{jboolean, jint, jstring};
use jni::JNIEnv;
use once_cell::sync::OnceCell;
use serde::Serialize;
use solocraft_core::events::EventSink;
use solocraft_core::models::{GameState, LogLine, Progress, Settings};
use solocraft_core::modrinth::{SearchQuery, VersionMigrationPlan};
use solocraft_core::{curseforge, install, java, launch, loaders, modrinth, storage, versions, Engine};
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

fn rt() -> &'static Runtime {
    RT.get_or_init(|| Runtime::new().expect("tokio runtime"))
}

fn get_str(env: &mut JNIEnv, s: &JString) -> String {
    env.get_string(s).map(|x| x.into()).unwrap_or_default()
}

fn ret_json<T: Serialize>(env: &mut JNIEnv, res: Result<T, String>) -> jstring {
    let json = match res {
        Ok(data) => serde_json::to_string(&OkResp { ok: true, data })
            .unwrap_or_else(|e| serde_json::to_string(&ErrResp { ok: false, error: e.to_string() }).unwrap()),
        Err(error) => serde_json::to_string(&ErrResp { ok: false, error }).unwrap(),
    };
    env.new_string(json).expect("jstring").into_raw()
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
    let dir = PathBuf::from(get_str(&mut env, &data_dir));
    let res = if ENGINE.get().is_some() {
        Ok("already initialized")
    } else {
        Engine::new(dir)
            .map(|e| {
                let _ = ENGINE.set(e);
                "ok"
            })
            .map_err(|e| format!("{e:#}"))
    };
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listInstances(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = engine().map(|e| e.store.list_instances());
    ret_json(&mut env, res)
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
    let name = get_str(&mut env, &name);
    let mc = get_str(&mut env, &mc_version);
    let grp = get_str(&mut env, &group);
    let ldr = get_str(&mut env, &loader);
    let mut lv = get_str(&mut env, &loader_version);
    let res = engine().and_then(|e| {
        rt().block_on(async {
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
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_deleteInstance(
    mut env: JNIEnv,
    _cls: JClass,
    id: JString,
) -> jstring {
    let id = get_str(&mut env, &id);
    let res = engine().and_then(|e| e.store.delete_instance(&id).map_err(|er| format!("{er:#}")));
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listVersions(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = engine().and_then(|e| {
        rt().block_on(versions::list_versions(e.paths())).map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listMods(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
) -> jstring {
    let id = get_str(&mut env, &inst_id);
    let res = engine().and_then(|e| {
        rt().block_on(modrinth::list_mods(e.paths(), &id)).map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_setModEnabled(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    filename: JString,
    enabled: jboolean,
) -> jstring {
    let id = get_str(&mut env, &inst_id);
    let file = get_str(&mut env, &filename);
    let en = enabled != 0;
    let res = engine().and_then(|e| {
        modrinth::set_mod_enabled(e.paths(), &id, &file, en).map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_removeMod(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    filename: JString,
) -> jstring {
    let id = get_str(&mut env, &inst_id);
    let file = get_str(&mut env, &filename);
    let res = engine().and_then(|e| {
        modrinth::remove_mod(e.paths(), &id, &file).map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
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
    let src = get_str(&mut env, &source);
    let q = get_str(&mut env, &query);
    let mc = get_str(&mut env, &mc_version);
    let ldr = get_str(&mut env, &loader);
    let srt = get_str(&mut env, &sort);
    let off = (offset.max(0)) as u32;
    let res = engine().and_then(|e| {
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
        rt().block_on(async {
            if src == "curseforge" {
                curseforge::search(&e.store, &sq).await.map_err(|er| format!("{er:#}"))
            } else {
                modrinth::search(&sq).await.map_err(|er| format!("{er:#}"))
            }
        })
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_installMod(
    mut env: JNIEnv,
    _cls: JClass,
    source: JString,
    inst_id: JString,
    project_id: JString,
) -> jstring {
    let src = get_str(&mut env, &source);
    let id = get_str(&mut env, &inst_id);
    let pid = get_str(&mut env, &project_id);
    let res = engine().and_then(|e| {
        let inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let sink = NullSink;
        rt().block_on(async {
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
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_planVersionChange(
    mut env: JNIEnv,
    _cls: JClass,
    inst_id: JString,
    mc_version: JString,
    loader: JString,
) -> jstring {
    let id = get_str(&mut env, &inst_id);
    let mc = get_str(&mut env, &mc_version);
    let ldr = get_str(&mut env, &loader);
    let res = engine().and_then(|e| {
        rt().block_on(modrinth::plan_version_migration(&e.store, &id, &mc, &ldr))
            .map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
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
    let id = get_str(&mut env, &inst_id);
    let mc = get_str(&mut env, &mc_version);
    let ldr = get_str(&mut env, &loader);
    let pj = get_str(&mut env, &plan_json);
    let copy = as_copy != 0;
    let res = engine().and_then(|e| {
        let src_inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let (target_id, mut inst) = if copy {
            let copy_name = format!("{} ({})", src_inst.name, mc);
            let copied = e.store.duplicate_instance(&id, &copy_name).map_err(|er| format!("{er:#}"))?;
            let cid = copied.id.clone();
            (cid, copied)
        } else {
            (id.clone(), src_inst)
        };
        rt().block_on(async {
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
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_listAccounts(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = engine().map(|e| e.store.load_accounts());
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_addOfflineAccount(
    mut env: JNIEnv,
    _cls: JClass,
    username: JString,
) -> jstring {
    let user = get_str(&mut env, &username);
    let res = engine().and_then(|e| e.store.add_offline_account(&user).map_err(|er| format!("{er:#}")));
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_setActiveAccount(
    mut env: JNIEnv,
    _cls: JClass,
    id: JString,
) -> jstring {
    let id = get_str(&mut env, &id);
    let res = engine().and_then(|e| e.store.set_active_account(&id).map_err(|er| format!("{er:#}")));
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_getSettings(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = engine().map(|e| e.store.load_settings());
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_saveSettings(
    mut env: JNIEnv,
    _cls: JClass,
    json: JString,
) -> jstring {
    let raw = get_str(&mut env, &json);
    let res = engine().and_then(|e| {
        let s: Settings = serde_json::from_str(&raw).map_err(|er| format!("{er}"))?;
        e.store.save_settings(&s).map_err(|er| format!("{er:#}"))
    });
    ret_json(&mut env, res)
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_storageUsage(
    mut env: JNIEnv,
    _cls: JClass,
) -> jstring {
    let res = engine().map(|e| storage::usage(&e.paths().root));
    ret_json(&mut env, res)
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
    let id = get_str(&mut env, &inst_id);
    let res = engine().and_then(|e| {
        let paths = e.paths().clone();
        let inst = e.store.get_instance(&id).map_err(|er| format!("{er:#}"))?;
        let account = match e.store.resolve_account(&inst) {
            Some(a) => a,
            None => e.store.add_offline_account("Player").map_err(|er| format!("{er:#}"))?,
        };
        let sink = NullSink;
        rt().block_on(async {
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
                game_dir: game_dir.to_string_lossy().to_string(),
                assets_dir: paths.assets().to_string_lossy().to_string(),
                natives_dir: natives_dir.to_string_lossy().to_string(),
                player_name: account.username,
            })
        })
    });
    ret_json(&mut env, res)
}
