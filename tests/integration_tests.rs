use ag_theme::builder::{build_payload, BuildOptions};
use ag_theme::cdp::{evaluate_once, fetch_targets, filter_antigravity_pages, CdpTarget};
use ag_theme::config::{
    read_config, read_config_with_rev, sanitize_config_map, save_config_merge,
    save_config_patch_locked, validate_image_data_uri, MAX_AVATAR_BYTES, MAX_WALLPAPER_BYTES,
};
use ag_theme::ico::{encode_png_to_ico, is_valid_ico, write_png_icon_file};
use ag_theme::installer::{delete_custom_shortcut, sanitize_shortcut_name};
use ag_theme::media_store::{
    delete_media, import_media_file, list_media, read_media_cdp_response, MAX_IMAGE_MEDIA_BYTES,
};
use ag_theme::paths::AppPaths;
use ag_theme::ws::compute_accept_key;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map};
use std::fs;
use std::io::{Read, Write};
use std::net::TcpListener;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicU64, Ordering};
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

static TEMP_SEQ: AtomicU64 = AtomicU64::new(1);

struct TempDirGuard {
    path: PathBuf,
}

impl TempDirGuard {
    fn new(prefix: &str) -> Self {
        let stamp = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos();
        let seq = TEMP_SEQ.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("{prefix}_{stamp}_{seq}"));
        fs::create_dir_all(&path).expect("create temp dir");
        Self { path }
    }

    fn path(&self) -> &Path {
        &self.path
    }
}

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.path);
    }
}

fn ag_theme_bin() -> &'static str {
    env!("CARGO_BIN_EXE_ag-theme")
}

fn repo_root() -> &'static Path {
    Path::new(env!("CARGO_MANIFEST_DIR"))
}

fn synthetic_png(w: u32, h: u32) -> Vec<u8> {
    let mut out = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
    out.extend_from_slice(&13u32.to_be_bytes());
    out.extend_from_slice(b"IHDR");
    out.extend_from_slice(&w.to_be_bytes());
    out.extend_from_slice(&h.to_be_bytes());
    out.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
    out
}

#[test]
fn cli_help_version_and_themes_list() {
    let help = Command::new(ag_theme_bin())
        .arg("--help")
        .output()
        .expect("run --help");
    assert!(help.status.success());
    let help_txt = String::from_utf8_lossy(&help.stdout);
    assert!(help_txt.contains("shortcut"));
    assert!(help_txt.contains("media"));
    assert!(help_txt.contains("verify"));

    let themes = Command::new(ag_theme_bin())
        .args(["--root", &repo_root().to_string_lossy(), "themes"])
        .output()
        .expect("run themes");
    assert!(themes.status.success());
    let themes_txt = String::from_utf8_lossy(&themes.stdout);
    for preset in [
        "Tahoe Midnight",
        "Glacial Daylight",
        "Aurora Prism",
        "Amber Obsidian",
        "Sakura Frosted",
        "Mint Apple",
        "Cotton Candy",
        "Chroma Glow",
        "Crimson",
        "Neon Nights",
        "Blurple Twilight",
    ] {
        assert!(
            themes_txt.contains(preset),
            "Missing preset '{preset}' in output:\n{themes_txt}"
        );
    }
}

#[test]
fn build_emits_zero_innerhtml_zero_has_zero_live_blur_payload() {
    let tmp = TempDirGuard::new("ag_theme_build");
    let out_payload = tmp.path().join("theme_payload.js");
    let paths = AppPaths::discover(Some(repo_root()));

    let report = build_payload(&BuildOptions {
        themes_path: paths.themes_json.clone(),
        core_js_path: paths.core_js.clone(),
        studio_js_path: paths.studio_js.clone(),
        out_path: out_payload.clone(),
    })
    .expect("build_payload should succeed");

    assert_eq!(report.theme_names.len(), 27);
    let compiled = fs::read_to_string(&out_payload).expect("read compiled payload");

    // Architecture & security invariants
    assert!(!compiled.contains("/*__THEMES_PLACEHOLDER__*/{}"));
    assert!(!compiled.contains("/*__STUDIO_MODULE_PLACEHOLDER__*/"));
    assert!(compiled.contains("ag-theme-media-layer"));
    assert!(compiled.contains("ag-theme-fx-canvas"));
    assert!(compiled.contains("createShortcut"));
    assert!(compiled.contains("prefers-reduced-motion"));
    assert!(compiled.contains("aria-modal"));
    assert!(compiled.contains("ag-theme-cleanup"));
    assert!(compiled.contains("hashString64"));
    assert!(compiled.contains("isTrusted"));
    assert!(compiled.contains("baseRev"));
    assert!(compiled.contains("Confirm Remove?"));
    assert!(compiled.contains("syncStyleDedup"));
    assert!(compiled.contains("syncTurboTurns"));
    assert!(compiled.contains("syncTurboCssRewrites"));
    assert!(compiled.contains("teardownTurboCssRewrites"));
    assert!(compiled.contains("syncTurboMdTableCells"));
    assert!(compiled.contains("syncTurboNativeScrollbars"));
    assert!(compiled.contains("syncTurboAnimations"));
    assert!(compiled.contains("data-ag-offscreen"));
    assert!(compiled.contains("data-markdown-root"));
    assert!(compiled.contains("isRapidSwipe"));
    assert!(compiled.contains("contain: strict"));
    assert!(compiled.contains("ANCHOR_LABELS"));
    assert!(compiled.contains("'Plugins'"));
    assert!(
        !compiled.contains(".innerHTML"),
        "Payload must contain zero .innerHTML assignments"
    );
    // Allow :has( pattern literals ONLY inside the dedicated Turbo v2 :has() eliminator functions
    // (which match & replace Antigravity's own slow :has() rules in-place); forbid :has( everywhere else.
    let elim_start = compiled
        .find("const TURBO_ALERT_TABLE_ORIG")
        .expect("Turbo v2 eliminator block must exist");
    let elim_end = compiled
        .find("function clearTurboFocusVisible()")
        .expect("Turbo v2 eliminator block end must exist");
    assert!(elim_start < elim_end);
    let outside_eliminator = format!("{}{}", &compiled[..elim_start], &compiled[elim_end..]);
    assert!(
        !outside_eliminator.contains(":has("),
        "Payload outside Turbo v2 :has() eliminator must contain zero :has() selectors"
    );
    assert!(
        !compiled.contains("backdrop-filter: blur(") && !compiled.contains("backdrop-filter:blur("),
        "Payload must contain zero live backdrop-filter blur rules"
    );
    let without_svg_ns = compiled.replace("http://www.w3.org/2000/svg", "");
    assert!(
        !without_svg_ns.contains("http://") && !without_svg_ns.contains("https://"),
        "Payload must remain 100% offline with zero external HTTP/HTTPS URLs"
    );
}

#[test]
fn builder_rejects_css_injection_and_asset_path_traversal() {
    let tmp = TempDirGuard::new("ag_theme_sec_build");
    let themes_dir = tmp.path().join("themes");
    let engine_dir = tmp.path().join("engine");
    fs::create_dir_all(&themes_dir).unwrap();
    fs::create_dir_all(&engine_dir).unwrap();
    fs::write(tmp.path().join("secret.png"), b"\x89PNG\r\n\x1a\nSECRET").unwrap();
    fs::write(
        engine_dir.join("core.js"),
        "const T = /*__THEMES_PLACEHOLDER__*/{};\n/*__STUDIO_MODULE_PLACEHOLDER__*/\n",
    )
    .unwrap();
    fs::write(engine_dir.join("studio.js"), "function mountLiquidGlassStudio(){}\n").unwrap();

    // 1. Path traversal attempt in themes.json wallpaper
    let trav_themes = themes_dir.join("trav.json");
    fs::write(
        &trav_themes,
        r##"{"Bad":{"primary":"#38bdf8","wallpaper":"../secret.png"}}"##,
    )
    .unwrap();
    let err = build_payload(&BuildOptions {
        themes_path: trav_themes,
        core_js_path: engine_dir.join("core.js"),
        studio_js_path: engine_dir.join("studio.js"),
        out_path: tmp.path().join("out1.js"),
    })
    .unwrap_err();
    assert!(err.to_string().contains("traversal"));

    // 2. CSS injection attempt in themes.json token
    let css_themes = themes_dir.join("css_inj.json");
    fs::write(
        &css_themes,
        r##"{"Bad":{"primary":"#38bdf8; } body { background: url(https://evil.example/x) } /*"}}"##,
    )
    .unwrap();
    let err2 = build_payload(&BuildOptions {
        themes_path: css_themes,
        core_js_path: engine_dir.join("core.js"),
        studio_js_path: engine_dir.join("studio.js"),
        out_path: tmp.path().join("out2.js"),
    })
    .unwrap_err();
    assert!(err2.to_string().contains("Unsafe CSS"));
}

#[test]
fn config_rejects_xss_svg_and_persists_valid_media_fields_atomically() {
    let tmp = TempDirGuard::new("ag_theme_cfg");
    let cfg_path = tmp.path().join("theme_config.json");

    let mut webp = Vec::from(&b"RIFF\x20\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x00\x00\x00\x00"[..]);
    let w_m1: u32 = 128 - 1;
    let h_m1: u32 = 128 - 1;
    webp.extend_from_slice(&w_m1.to_le_bytes()[0..3]);
    webp.extend_from_slice(&h_m1.to_le_bytes()[0..3]);
    let valid_webp_uri = format!("data:image/webp;base64,{}", BASE64.encode(&webp));

    assert!(validate_image_data_uri(&valid_webp_uri, MAX_AVATAR_BYTES).is_some());

    // Inline decompression bomb PNG (16000x16000) must be rejected by validate_image_data_uri
    let inline_bomb = format!(
        "data:image/png;base64,{}",
        BASE64.encode(synthetic_png(16000, 16000))
    );
    assert!(validate_image_data_uri(&inline_bomb, MAX_WALLPAPER_BYTES).is_none());
    assert!(validate_image_data_uri(&inline_bomb, MAX_AVATAR_BYTES).is_none());

    let mut incoming = Map::new();
    incoming.insert("themeName".into(), json!("Glacial Daylight"));
    incoming.insert("wpMode".into(), json!("video"));
    incoming.insert("bgAnimation".into(), json!("particles"));
    incoming.insert("animSpeed".into(), json!(400)); // clamps to 200
    incoming.insert("videoSpeed".into(), json!(10)); // clamps to 25
    incoming.insert("customVideo".into(), json!("0123456789abcdef_loop.mp4"));
    incoming.insert("customMedia".into(), json!("..\\..\\evil.gif")); // traversal dropped
    incoming.insert("dimming".into(), json!(44));
    incoming.insert("glassSaturation".into(), json!(999)); // clamps to 220
    incoming.insert("userAvatar".into(), json!(valid_webp_uri));
    incoming.insert(
        "agentAvatar".into(),
        json!("')\"><img src=x onerror=alert(1)>"),
    );
    incoming.insert(
        "customWp".into(),
        json!(format!(
            "data:image/webp;base64,{}",
            BASE64.encode(b"<script>alert(1)</script>")
        )),
    );
    incoming.insert("evilKey".into(), json!("drop-me"));

    let saved = save_config_merge(&cfg_path, &incoming).expect("save_config_merge");
    assert_eq!(saved.get("themeName"), Some(&json!("Glacial Daylight")));
    assert_eq!(saved.get("wpMode"), Some(&json!("video")));
    assert_eq!(saved.get("bgAnimation"), Some(&json!("particles")));
    assert_eq!(saved.get("animSpeed"), Some(&json!(200)));
    assert_eq!(saved.get("videoSpeed"), Some(&json!(25)));
    assert_eq!(
        saved.get("customVideo"),
        Some(&json!("0123456789abcdef_loop.mp4"))
    );
    assert!(!saved.contains_key("customMedia"));
    assert_eq!(saved.get("dimming"), Some(&json!(44)));
    assert_eq!(saved.get("glassSaturation"), Some(&json!(220)));
    assert!(saved.contains_key("userAvatar"));
    assert!(!saved.contains_key("agentAvatar"));
    assert!(!saved.contains_key("customWp"));
    assert!(!saved.contains_key("evilKey"));

    let reloaded = read_config(&cfg_path);
    assert_eq!(reloaded, sanitize_config_map(&saved));

    // Verify multi-window delta merge + persisted _rev across independent patches (R01/R04/R05)
    let mut win_a = Map::new();
    win_a.insert("themeName".into(), json!("Sakura Frosted"));
    let res_a = save_config_patch_locked(&cfg_path, &win_a).expect("window A patch");
    assert_eq!(res_a.prev_rev, 1);
    assert_eq!(res_a.new_rev, 2);

    let mut win_b = Map::new();
    win_b.insert("glassBlur".into(), json!(16));
    let res_b = save_config_patch_locked(&cfg_path, &win_b).expect("window B patch");
    assert_eq!(res_b.prev_rev, 2);
    assert_eq!(res_b.new_rev, 3);
    assert_eq!(res_b.merged.get("themeName"), Some(&json!("Sakura Frosted")));
    assert_eq!(res_b.merged.get("glassBlur"), Some(&json!(16)));

    let (disk_cfg, disk_rev) = read_config_with_rev(&cfg_path);
    assert_eq!(disk_rev, 3);
    assert_eq!(disk_cfg.get("themeName"), Some(&json!("Sakura Frosted")));
    assert_eq!(disk_cfg.get("glassBlur"), Some(&json!(16)));
}

#[test]
fn ico_encoder_writes_valid_256px_ico_and_rejects_oversized_or_svg() {
    let tmp = TempDirGuard::new("ag_theme_ico");
    let png256 = synthetic_png(256, 256);
    let ico = encode_png_to_ico(&png256).expect("encode 256px PNG");
    assert!(is_valid_ico(&ico));
    assert_eq!(ico[6], 0); // 256px encoded as 0 per ICO spec
    assert_eq!(ico[7], 0);

    let written = write_png_icon_file(tmp.path(), "My Custom App", &png256)
        .expect("write_png_icon_file");
    assert!(written.is_file());
    assert_eq!(written.extension().and_then(|e| e.to_str()), Some("ico"));
    assert!(is_valid_ico(&fs::read(&written).unwrap()));

    assert!(encode_png_to_ico(&synthetic_png(512, 512)).is_err());
    assert!(encode_png_to_ico(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_err());
}

#[test]
fn media_store_imports_deduplicates_slices_ranges_and_cleans_config() {
    let tmp = TempDirGuard::new("ag_theme_media");
    let paths = AppPaths::discover(Some(tmp.path()));

    // 1. Valid MP4 (`ftypisom`) + payload
    let mut mp4_bytes = Vec::from(&b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2"[..]);
    for i in 0u8..120 {
        mp4_bytes.push(i);
    }
    let src_mp4 = tmp.path().join("ocean_loop.mp4");
    fs::write(&src_mp4, &mp4_bytes).unwrap();

    let imported = import_media_file(&paths, &src_mp4, Some("video")).expect("import mp4");
    assert_eq!(imported["kind"], "video");
    assert_eq!(imported["mime"], "video/mp4");
    assert_eq!(imported["duplicate"], false);
    let vid_name = imported["fileName"].as_str().unwrap().to_string();

    // Re-importing identical bytes deduplicates cleanly
    let dup = import_media_file(&paths, &src_mp4, Some("video")).expect("dedup mp4");
    assert_eq!(dup["duplicate"], true);
    assert_eq!(dup["fileName"], vid_name);

    // 2. Valid animated GIF89a
    let gif_bytes = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;";
    let src_gif = tmp.path().join("sparkle.gif");
    fs::write(&src_gif, gif_bytes).unwrap();
    let imp_gif = import_media_file(&paths, &src_gif, Some("image")).expect("import gif");
    assert_eq!(imp_gif["kind"], "image");
    assert_eq!(imp_gif["animated"], true);

    // 3. Reject disguised SVG / script payloads
    let fake_mp4 = tmp.path().join("evil.mp4");
    fs::write(&fake_mp4, b"<svg onload=alert(1)></svg>").unwrap();
    assert!(import_media_file(&paths, &fake_mp4, Some("video")).is_err());

    // 4. Verify listing
    let listed = list_media(&paths);
    assert_eq!(listed["videos"].as_array().unwrap().len(), 1);
    assert_eq!(listed["images"].as_array().unwrap().len(), 1);

    // 5. Same-origin CDP Fetch full GET, HEAD, 206 Range, end-clamping, 416, and traversal 404
    let full = read_media_cdp_response(&paths, &vid_name, None, false);
    assert_eq!(full.status, 200);
    assert_eq!(BASE64.decode(&full.body_b64).unwrap(), mp4_bytes);

    let head = read_media_cdp_response(&paths, &vid_name, None, true);
    assert_eq!(head.status, 200);
    assert!(head.body_b64.is_empty());

    let slice = read_media_cdp_response(&paths, &vid_name, Some("bytes=0-15"), false);
    assert_eq!(slice.status, 206);
    assert_eq!(BASE64.decode(&slice.body_b64).unwrap(), &mp4_bytes[0..16]);

    let clamped = read_media_cdp_response(&paths, &vid_name, Some("bytes=10-999999"), false);
    assert_eq!(clamped.status, 206);
    assert_eq!(BASE64.decode(&clamped.body_b64).unwrap(), &mp4_bytes[10..]);

    let bad_range = read_media_cdp_response(&paths, &vid_name, Some("bytes=99999-"), false);
    assert_eq!(bad_range.status, 416);

    let traversal = read_media_cdp_response(&paths, "../ocean_loop.mp4", None, false);
    assert_eq!(traversal.status, 404);

    // 6. Deleting active media also cleans theme_config.json reference
    let mut cfg_patch = Map::new();
    cfg_patch.insert("customVideo".into(), json!(vid_name.clone()));
    save_config_merge(&paths.config_json, &cfg_patch).unwrap();

    assert!(delete_media(&paths, &vid_name).unwrap());
    let reloaded = read_config(&paths.config_json);
    assert_eq!(reloaded.get("customVideo"), Some(&json!("")));
}

#[test]
fn shortcut_name_sanitization_rejects_traversal_and_reserved_names() {
    assert_eq!(
        sanitize_shortcut_name("Antigravity (Liquid Glass).lnk").unwrap(),
        "Antigravity (Liquid Glass)"
    );
    assert_eq!(
        sanitize_shortcut_name("Antigravity Kính Lỏng").unwrap(),
        "Antigravity Kính Lỏng"
    );
    assert!(sanitize_shortcut_name("").is_err());
    assert!(sanitize_shortcut_name("Antigravity").is_err());
    assert!(sanitize_shortcut_name("antigravity.lnk").is_err());
    assert!(sanitize_shortcut_name("../evil").is_err());
    assert!(sanitize_shortcut_name("CON").is_err());
    assert!(sanitize_shortcut_name("a:b").is_err());
    assert!(sanitize_shortcut_name(&"x".repeat(65)).is_err());
}

#[test]
fn media_store_rfc9110_large_non_range_returns_413_and_blocks_decompression_bomb() {
    let tmp = TempDirGuard::new("ag_theme_media_v2");
    let paths = AppPaths::discover(Some(tmp.path()));

    // 1. Decompression bomb PNG (12000x12000 declared in 29 bytes) must be rejected
    let bomb_png = synthetic_png(12000, 12000);
    let bomb_path = tmp.path().join("bomb.png");
    fs::write(&bomb_path, &bomb_png).unwrap();
    assert!(import_media_file(&paths, &bomb_path, Some("image")).is_err());

    // 2. Large >15 MiB MP4: HEAD -> 200, non-Range GET -> 413 (never bogus 206), Range GET -> 206
    let large_len = (MAX_IMAGE_MEDIA_BYTES + 1024) as usize;
    let mut big_mp4 = vec![0u8; large_len];
    let hdr = b"\x00\x00\x00\x18ftypisom\x00\x00\x02\x00isomiso2";
    big_mp4[..hdr.len()].copy_from_slice(hdr);
    let big_src = tmp.path().join("big_bg.mp4");
    fs::write(&big_src, &big_mp4).unwrap();

    let imported = import_media_file(&paths, &big_src, Some("video")).expect("import >15 MiB mp4");
    let fname = imported["fileName"].as_str().unwrap();

    let head = read_media_cdp_response(&paths, fname, None, true);
    assert_eq!(head.status, 200);
    assert!(head.body_b64.is_empty());
    assert!(head
        .headers
        .iter()
        .any(|(k, v)| k == "Content-Length" && v == &large_len.to_string()));

    let non_range_get = read_media_cdp_response(&paths, fname, None, false);
    assert_eq!(
        non_range_get.status, 413,
        "Non-range GET > 15 MiB must return 413, never unsolicited 206"
    );
    assert!(non_range_get
        .headers
        .iter()
        .any(|(k, v)| k == "Accept-Ranges" && v == "bytes"));

    let range_get = read_media_cdp_response(&paths, fname, Some("bytes=0-31"), false);
    assert_eq!(range_get.status, 206);
    assert_eq!(BASE64.decode(&range_get.body_b64).unwrap().len(), 32);
}

#[test]
fn installer_refuses_deleting_unmanaged_manifest_paths() {
    let tmp = TempDirGuard::new("ag_theme_manifest_guard");
    let paths = AppPaths::discover(Some(tmp.path()));
    let victim = tmp.path().join("keep_me.txt");
    fs::write(&victim, b"precious").unwrap();

    let tampered = json!({
        "shortcuts": [{
            "name": "Fake",
            "path": victim.to_string_lossy(),
            "icon_path": null
        }],
        "created_shortcuts": [victim.to_string_lossy()]
    });
    fs::write(&paths.manifest_json, tampered.to_string()).unwrap();

    assert!(delete_custom_shortcut(&paths, &victim.to_string_lossy()).is_err());
    assert!(victim.is_file(), "tampered manifest must never delete arbitrary files");
}

#[test]
fn cdp_filter_and_loopback_evaluate_roundtrip() {
    let targets = vec![
        CdpTarget {
            id: "agy-https".into(),
            target_type: "page".into(),
            title: "Antigravity".into(),
            url: "https://127.0.0.1:53265/".into(),
            web_socket_debugger_url: "ws://127.0.0.1:9999/devtools/page/1".into(),
        },
        CdpTarget {
            id: "agy-http-240".into(),
            target_type: "page".into(),
            title: "Workspace - Project - Antigravity".into(),
            url: "http://127.0.0.1:52303/c/demo".into(),
            web_socket_debugger_url: "ws://127.0.0.1:9999/devtools/page/1b".into(),
        },
        CdpTarget {
            id: "dev-http".into(),
            target_type: "page".into(),
            title: "LocalVite".into(),
            url: "http://127.0.0.1:5173/workbench".into(),
            web_socket_debugger_url: "ws://127.0.0.1:9999/devtools/page/2".into(),
        },
        CdpTarget {
            id: "devtools".into(),
            target_type: "page".into(),
            title: "DevTools".into(),
            url: "devtools://devtools/bundled/inspector.html".into(),
            web_socket_debugger_url: "ws://127.0.0.1:9999/devtools/page/3".into(),
        },
        CdpTarget {
            id: "external-workbench".into(),
            target_type: "page".into(),
            title: "Spoof - Antigravity".into(),
            url: "https://evil.example/workbench".into(),
            web_socket_debugger_url: "ws://127.0.0.1:9999/devtools/page/4".into(),
        },
        CdpTarget {
            id: "remote-ws".into(),
            target_type: "page".into(),
            title: "Antigravity".into(),
            url: "http://127.0.0.1:52303/".into(),
            web_socket_debugger_url: "ws://192.168.1.9:9999/devtools/page/5".into(),
        },
    ];
    let filtered = filter_antigravity_pages(targets);
    let ids: Vec<&str> = filtered.iter().map(|t| t.id.as_str()).collect();
    assert_eq!(ids, vec!["agy-https", "agy-http-240"]);

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind loopback mock CDP");
    let port = listener.local_addr().unwrap().port();
    let srv = thread::spawn(move || {
        {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 512];
            let _ = s.read(&mut buf);
            let body = format!(
                r#"[{{"id":"p1","type":"page","title":"AGY","url":"https://127.0.0.1:53265/","webSocketDebuggerUrl":"ws://127.0.0.1:{port}/devtools/page/p1"}}]"#
            );
            let resp = format!(
                "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\n\r\n{}",
                body.len(),
                body
            );
            s.write_all(resp.as_bytes()).unwrap();
        }
        {
            let (mut s, _) = listener.accept().unwrap();
            let mut buf = [0u8; 1024];
            let n = s.read(&mut buf).unwrap();
            let req = String::from_utf8_lossy(&buf[..n]);
            let key = req
                .lines()
                .find_map(|l| {
                    let (k, v) = l.split_once(':')?;
                    k.trim()
                        .eq_ignore_ascii_case("sec-websocket-key")
                        .then(|| v.trim().to_string())
                })
                .unwrap();
            let accept = compute_accept_key(&key);
            s.write_all(
                format!(
                    "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\nSec-WebSocket-Accept: {accept}\r\n\r\n"
                )
                .as_bytes(),
            )
            .unwrap();

            let mut h = [0u8; 2];
            s.read_exact(&mut h).unwrap();
            let len7 = (h[1] & 0x7F) as usize;
            let len = if len7 == 126 {
                let mut ext = [0u8; 2];
                s.read_exact(&mut ext).unwrap();
                u16::from_be_bytes(ext) as usize
            } else {
                len7
            };
            let mut mask = [0u8; 4];
            s.read_exact(&mut mask).unwrap();
            let mut data = vec![0u8; len];
            s.read_exact(&mut data).unwrap();

            let reply = br#"{"id":1,"result":{"result":{"value":{"themeActive":true,"hasSelectorCount":0}}}}"#;
            let mut frame = vec![0x81, reply.len() as u8];
            frame.extend_from_slice(reply);
            s.write_all(&frame).unwrap();
        }
    });

    let fetched = fetch_targets(port, Duration::from_secs(2)).expect("fetch_targets");
    assert_eq!(fetched.len(), 1);
    let eval = evaluate_once(
        &fetched[0].web_socket_debugger_url,
        "({themeActive:true})",
        true,
        false,
        Duration::from_secs(2),
    )
    .expect("evaluate_once");
    assert_eq!(eval["themeActive"], true);
    assert_eq!(eval["hasSelectorCount"], 0);
    srv.join().expect("mock CDP thread");
}

#[test]
fn cli_status_isolated_root_reports_stopped() {
    let tmp = TempDirGuard::new("ag_theme_status");
    let status = Command::new(ag_theme_bin())
        .args(["--root", &tmp.path().to_string_lossy(), "status"])
        .output()
        .expect("run status");
    assert!(status.status.success());
    let txt = String::from_utf8_lossy(&status.stdout);
    assert!(txt.contains("Daemon:      STOPPED"));
    assert!(txt.contains("CSP intact"));
}
