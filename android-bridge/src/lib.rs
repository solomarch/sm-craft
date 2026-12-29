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

static SURFACE_DIMS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
static LAST_INPUT: std::sync::Mutex<(i32, i32, f32, f32, bool)> = std::sync::Mutex::new((0, 0, 0.0, 0.0, false));

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_nativeSetSurface(
    mut env: JNIEnv,
    _cls: JClass,
    surface: jni::objects::JObject,
    width: jint,
    height: jint,
) -> jstring {
    jni_call(&mut env, |_env| {
        let packed = (((width.max(0) as u64) & 0xFFFF_FFFF) << 32) | ((height.max(0) as u64) & 0xFFFF_FFFF);
        SURFACE_DIMS.store(packed, std::sync::atomic::Ordering::Relaxed);
        if surface.is_null() {
            return Ok("detached".to_string());
        }
        #[cfg(target_os = "android")]
        {
            std::env::set_var("SMCRAFT_SURFACE_W", width.to_string());
            std::env::set_var("SMCRAFT_SURFACE_H", height.to_string());
        }
        Ok(format!("attached {width}x{height}"))
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_nativeSendInput(
    _env: JNIEnv,
    _cls: JClass,
    kind: jint,
    code: jint,
    x: jni::sys::jfloat,
    y: jni::sys::jfloat,
    down: jboolean,
) {
    if let Ok(mut g) = LAST_INPUT.lock() {
        *g = (kind, code, x, y, down != 0);
    }
}

#[derive(serde::Deserialize)]
#[serde(rename_all = "camelCase")]
struct LaunchPayload {
    main_class: String,
    classpath: Vec<String>,
    args: Vec<String>,
    natives_dir: String,
    game_dir: String,
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_nativeLaunchJvm(
    mut env: JNIEnv,
    _cls: JClass,
    runtime_dir: JString,
    spec_json: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let rt_dir = PathBuf::from(get_str(env, &runtime_dir));
        let raw_spec = get_str(env, &spec_json);
        let spec: LaunchPayload = serde_json::from_str(&raw_spec)
            .map_err(|e| format!("Invalid launch spec JSON: {e}"))?;

        let jli_candidates = [
            rt_dir.join("lib").join("jli").join("libjli.so"),
            rt_dir.join("lib").join("aarch64").join("jli").join("libjli.so"),
            rt_dir.join("lib").join("amd64").join("jli").join("libjli.so"),
        ];
        let jli_path = jli_candidates
            .into_iter()
            .find(|p| p.is_file())
            .ok_or_else(|| format!("libjli.so not found inside {}", rt_dir.display()))?;

        let gl4es_candidates = [
            rt_dir.join("lib").join("libgl4es_114.so"),
            PathBuf::from(&spec.natives_dir).join("libgl4es_114.so"),
        ];
        let gl4es = gl4es_candidates.into_iter().find(|p| p.is_file());

        #[cfg(not(target_os = "android"))]
        {
            let _ = (&jli_path, &gl4es, &spec.main_class, &spec.classpath, &spec.args, &spec.game_dir);
            return Err::<String, String>("nativeLaunchJvm only executes on Android targets".to_string());
        }

        #[cfg(target_os = "android")]
        {
            use std::ffi::CString;
            let cp = spec.classpath.join(":");
            let mut argv_strings = vec![
                rt_dir.join("bin").join("java").to_string_lossy().to_string(),
                format!("-Djava.library.path={}", spec.natives_dir),
                format!("-Duser.dir={}", spec.game_dir),
            ];
            if let Some(gl) = &gl4es {
                argv_strings.push(format!("-Dorg.lwjgl.opengl.libname={}", gl.display()));
                std::env::set_var("LIBGL_ES", "2");
                std::env::set_var("LIBGL_MIPMAP", "3");
            }
            argv_strings.push("-cp".to_string());
            argv_strings.push(cp);
            argv_strings.push(spec.main_class.clone());
            argv_strings.extend(spec.args.clone());

            let ld_paths = format!(
                "{}:{}:{}:{}",
                rt_dir.join("lib").display(),
                rt_dir.join("lib").join("jli").display(),
                rt_dir.join("lib").join("server").display(),
                spec.natives_dir
            );
            std::env::set_var("JAVA_HOME", &rt_dir);
            std::env::set_var("LD_LIBRARY_PATH", &ld_paths);

            let jli_c = CString::new(jli_path.to_string_lossy().as_bytes())
                .map_err(|e| format!("Invalid JLI path: {e}"))?;
            std::thread::spawn(move || unsafe {
                let handle = libc::dlopen(jli_c.as_ptr(), libc::RTLD_NOW | libc::RTLD_GLOBAL);
                if handle.is_null() {
                    return;
                }
                let sym = CString::new("JLI_Launch").unwrap();
                let fn_ptr = libc::dlsym(handle, sym.as_ptr());
                if fn_ptr.is_null() {
                    return;
                }
                type JliLaunchFn = unsafe extern "C" fn(
                    argc: libc::c_int,
                    argv: *mut *mut libc::c_char,
                    jargc: libc::c_int,
                    jargv: *const *const libc::c_char,
                    appclassc: libc::c_int,
                    appclassv: *const *const libc::c_char,
                    fullversion: *const libc::c_char,
                    dotversion: *const libc::c_char,
                    pname: *const libc::c_char,
                    lname: *const libc::c_char,
                    javaargs: u8,
                    cpwildcard: u8,
                    javaw: u8,
                    ergo: libc::c_int,
                ) -> libc::c_int;
                let jli_launch: JliLaunchFn = std::mem::transmute(fn_ptr);
                let c_args: Vec<CString> = argv_strings
                    .into_iter()
                    .filter_map(|s| CString::new(s).ok())
                    .collect();
                let mut ptrs: Vec<*mut libc::c_char> = c_args.iter().map(|s| s.as_ptr() as *mut libc::c_char).collect();
                let empty = CString::new("").unwrap();
                let pname = CString::new("java").unwrap();
                let _ = jli_launch(
                    ptrs.len() as libc::c_int,
                    ptrs.as_mut_ptr(),
                    0,
                    std::ptr::null(),
                    0,
                    std::ptr::null(),
                    empty.as_ptr(),
                    empty.as_ptr(),
                    pname.as_ptr(),
                    pname.as_ptr(),
                    0,
                    0,
                    0,
                    0,
                );
            });
            Ok("JVM launch thread started".to_string())
        }
    })
}

#[no_mangle]
pub extern "system" fn Java_dev_solocraft_mobile_NativeBridge_nativeDownloadRuntime(
    mut env: JNIEnv,
    _cls: JClass,
    abi: JString,
    dest_dir: JString,
) -> jstring {
    jni_call(&mut env, |env| {
        let abi_str = get_str(env, &abi);
        let dest = PathBuf::from(get_str(env, &dest_dir));
        let url = match abi_str.as_str() {
            "arm64-v8a" => "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre17-ec28559/jre17-arm64-20210825-release.tar.xz",
            "armeabi-v7a" => "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre17-ec28559/jre17-arm-20210914-release.tar.xz",
            "x86_64" => "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre17-ec28559/jre17-x86_64-20210825-release.tar.xz",
            _ => "https://github.com/PojavLauncherTeam/android-openjdk-build-multiarch/releases/download/jre17-ec28559/jre17-arm64-20210825-release.tar.xz",
        };
        let runtime = rt()?;
        let bytes = runtime.block_on(async {
            let client = reqwest::Client::builder()
                .user_agent("SMCraft-Android/1.8.5")
                .build()
                .map_err(|e| format!("HTTP client error: {e}"))?;
            let resp = client
                .get(url)
                .send()
                .await
                .map_err(|e| format!("Runtime download failed: {e}"))?;
            if !resp.status().is_success() {
                return Err(format!("Runtime download HTTP {}", resp.status()));
            }
            resp.bytes()
                .await
                .map_err(|e| format!("Reading runtime bytes failed: {e}"))
        })?;

        std::fs::create_dir_all(&dest).map_err(|e| format!("Create runtime dir failed: {e}"))?;
        let mut cursor = std::io::Cursor::new(bytes.as_ref());
        let mut decompressed = Vec::new();
        lzma_rs::xz_decompress(&mut cursor, &mut decompressed)
            .map_err(|e| format!("XZ decompress failed: {e}"))?;
        let mut archive = tar::Archive::new(std::io::Cursor::new(decompressed));
        archive
            .unpack(&dest)
            .map_err(|e| format!("TAR unpack failed: {e}"))?;
        Ok(format!("Installed Android runtime for {abi_str}"))
    })
}
