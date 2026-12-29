//! End-to-end test of CurseForge search, mod install, API key handling, and .zip modpack import.

use sha1::{Digest as _, Sha1};
use solocraft_core::events::EventSink;
use solocraft_core::models::{GameState, LogLine, Progress};
use solocraft_core::modrinth::SearchQuery;
use solocraft_core::{curseforge, import, Engine};
use std::io::{Read, Write};
use std::net::TcpListener;

struct Quiet;
impl EventSink for Quiet {
    fn progress(&self, _: Progress) {}
    fn log(&self, _: LogLine) {}
    fn state(&self, _: GameState) {}
}

fn hex1(b: &[u8]) -> String {
    hex::encode(Sha1::digest(b))
}

fn make_cf_zip(pack_name: &str) -> Vec<u8> {
    let manifest = serde_json::json!({
        "minecraft": {
            "version": "1.21.4",
            "modLoaders": [{"id": "fabric-0.16.10", "primary": true}]
        },
        "manifestType": "minecraftModpack",
        "manifestVersion": 1,
        "name": pack_name,
        "version": "1.0.0",
        "files": [{"projectID": 238222, "fileID": 555, "required": true}],
        "overrides": "overrides"
    });
    let mut buf = std::io::Cursor::new(Vec::new());
    {
        let mut z = zip::ZipWriter::new(&mut buf);
        let o = zip::write::SimpleFileOptions::default();
        z.start_file("manifest.json", o).unwrap();
        z.write_all(manifest.to_string().as_bytes()).unwrap();
        z.start_file("overrides/config/cf-pack.toml", o).unwrap();
        z.write_all(b"enabled=true\n").unwrap();
    }
    buf.into_inner()
}

#[tokio::test]
async fn curseforge_end_to_end() {
    let mod_bytes = b"fake-jei-cf-jar".to_vec();
    let mod_sha1 = hex1(&mod_bytes);
    let mod_bytes_srv = mod_bytes.clone();

    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let port = listener.local_addr().unwrap().port();
    std::thread::spawn(move || {
        while let Ok((mut s, _)) = listener.accept() {
            let mut buf = vec![0u8; 8192];
            let n = s.read(&mut buf).unwrap_or(0);
            let req = String::from_utf8_lossy(&buf[..n]).to_string();
            let first = req.lines().next().unwrap_or("");
            let path = first.split_whitespace().nth(1).unwrap_or("");
            let has_key = req.to_ascii_lowercase().contains("x-api-key: test-cf-key");

            if path.starts_with("/v1/") && !has_key {
                let _ = s.write_all(b"HTTP/1.1 403 Forbidden\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
                continue;
            }

            let (ct, body): (&str, Vec<u8>) = if path.starts_with("/v1/mods/search") {
                (
                    "application/json",
                    serde_json::json!({
                        "data": [{
                            "id": 238222,
                            "name": "Just Enough Items",
                            "slug": "jei",
                            "summary": "View recipes cleanly",
                            "downloadCount": 120000000,
                            "thumbsUpCount": 5000,
                            "dateModified": "2026-01-01T00:00:00Z",
                            "authors": [{"name": "mezz"}],
                            "categories": [{"name": "Utility", "slug": "utility"}]
                        }],
                        "pagination": {"index": 0, "pageSize": 20, "resultCount": 1, "totalCount": 1}
                    })
                    .to_string()
                    .into_bytes(),
                )
            } else if path == "/v1/mods/238222/files" || path.starts_with("/v1/mods/238222/files?") {
                (
                    "application/json",
                    serde_json::json!({
                        "data": [{
                            "id": 555,
                            "modId": 238222,
                            "displayName": "jei-1.21.4-19.0.jar",
                            "fileName": "jei-1.21.4-19.0.jar",
                            "releaseType": 1,
                            "fileDate": "2026-01-01T00:00:00Z",
                            "fileLength": mod_bytes_srv.len(),
                            "downloadUrl": format!("http://127.0.0.1:{port}/files/jei.jar"),
                            "hashes": [{"value": hex1(&mod_bytes_srv), "algo": 1}],
                            "gameVersions": ["1.21.4", "Fabric"],
                            "dependencies": []
                        }]
                    })
                    .to_string()
                    .into_bytes(),
                )
            } else if path == "/v1/mods/files" {
                (
                    "application/json",
                    serde_json::json!({
                        "data": [{
                            "id": 555,
                            "modId": 238222,
                            "displayName": "jei-1.21.4-19.0.jar",
                            "fileName": "jei-1.21.4-19.0.jar",
                            "releaseType": 1,
                            "fileDate": "2026-01-01T00:00:00Z",
                            "fileLength": mod_bytes_srv.len(),
                            "downloadUrl": format!("http://127.0.0.1:{port}/files/jei.jar"),
                            "hashes": [{"value": hex1(&mod_bytes_srv), "algo": 1}],
                            "gameVersions": ["1.21.4", "Fabric"],
                            "dependencies": []
                        }]
                    })
                    .to_string()
                    .into_bytes(),
                )
            } else if path == "/v1/mods" {
                (
                    "application/json",
                    serde_json::json!({
                        "data": [{
                            "id": 238222,
                            "name": "Just Enough Items",
                            "slug": "jei",
                            "summary": "View recipes cleanly",
                            "downloadCount": 120000000,
                            "thumbsUpCount": 5000,
                            "dateModified": "2026-01-01T00:00:00Z",
                            "authors": [{"name": "mezz"}],
                            "categories": []
                        }]
                    })
                    .to_string()
                    .into_bytes(),
                )
            } else if path == "/files/jei.jar" {
                ("application/java-archive", mod_bytes_srv.clone())
            } else {
                let _ = s.write_all(b"HTTP/1.1 404 Not Found\r\nConnection: close\r\nContent-Length: 0\r\n\r\n");
                continue;
            };

            let head = format!(
                "HTTP/1.1 200 OK\r\nConnection: close\r\nContent-Type: {ct}\r\nContent-Length: {}\r\n\r\n",
                body.len()
            );
            let _ = s.write_all(head.as_bytes());
            let _ = s.write_all(&body);
        }
    });

    let root = std::env::temp_dir().join(format!("sc-cf-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    let engine = Engine::new(root.clone()).unwrap();

    unsafe {
        std::env::set_var("CURSEFORGE_API", format!("http://127.0.0.1:{port}/v1"));
        std::env::remove_var("CURSEFORGE_API_KEY");
        std::env::remove_var("SOLOCRAFT_CURSEFORGE_KEY");
    }

    // Without API key (unless baked via SOLOCRAFT_CURSEFORGE_KEY at compile time), search gives actionable error.
    let err = curseforge::search(
        &engine.store,
        &SearchQuery {
            query: "jei".into(),
            project_type: "mod".into(),
            mc_version: Some("1.21.4".into()),
            loader: Some("fabric".into()),
            categories: vec![],
            sort: "downloads".into(),
            offset: 0,
            limit: 20,
        },
    )
    .await
    .unwrap_err();
    assert!(!err.to_string().is_empty());

    // Custom key override still takes precedence when configured.
    let mut settings = engine.store.load_settings();
    settings.curseforge_api_key = "test-cf-key".into();
    engine.store.save_settings(&settings).unwrap();

    let sr = curseforge::search(
        &engine.store,
        &SearchQuery {
            query: "jei".into(),
            project_type: "mod".into(),
            mc_version: Some("1.21.4".into()),
            loader: Some("fabric".into()),
            categories: vec![],
            sort: "downloads".into(),
            offset: 0,
            limit: 20,
        },
    )
    .await
    .unwrap();
    assert_eq!(sr.hits.len(), 1);
    assert_eq!(sr.hits[0].title, "Just Enough Items");

    // Plan + install CurseForge mod onto a Fabric instance.
    let mut inst = engine.store.create_instance("FabricPack", "1.21.4", "").unwrap();
    inst.loader = "fabric".into();
    inst.loader_version = "0.16.10".into();
    engine.store.save_instance(&inst).unwrap();

    let planned = curseforge::plan_mod_install(&engine.store, &inst, "238222").await.unwrap();
    assert_eq!(planned.len(), 1);
    assert_eq!(planned[0].project_id, "cf:238222");

    let installed = curseforge::install_mod(&engine.store, &inst, "238222", &Quiet).await.unwrap();
    assert_eq!(installed.len(), 1);
    let jar_path = engine.paths().game_dir(&inst.id).join("mods/jei-1.21.4-19.0.jar");
    assert_eq!(std::fs::read(&jar_path).unwrap(), mod_bytes);
    assert!(!mod_sha1.is_empty());

    // Import a CurseForge .zip modpack via import::import_file.
    let pack_path = root.join("cf-test-pack.zip");
    std::fs::write(&pack_path, make_cf_zip("Test CF Pack")).unwrap();
    let imported = import::import_file(&engine.store, &pack_path, None, "Modpacks", &Quiet, "import")
        .await
        .unwrap();
    assert_eq!(imported.name, "Test CF Pack");
    assert_eq!(imported.loader, "fabric");
    assert_eq!(imported.loader_version, "0.16.10");
    assert!(engine.paths().game_dir(&imported.id).join("mods/jei-1.21.4-19.0.jar").is_file());
    assert!(engine.paths().game_dir(&imported.id).join("config/cf-pack.toml").is_file());

    let _ = std::fs::remove_dir_all(&root);
}
