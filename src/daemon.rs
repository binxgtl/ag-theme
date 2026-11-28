//! Silent, Security-Hardened CDP Theme Daemon.
//! - Zero listening HTTP server ports.
//! - Zero `Page.setBypassCSP` (keeps Antigravity's native CSP 100% intact).
//! - Isolated World (`ag_theme_isolated`): keeps `core.js`, `studio.js`, `agThemeSaveConfig`, and
//!   `agThemeAction` completely out of Antigravity's Main World JS context; verifies `executionContextId`,
//!   payload size limits, and per-session rate limits on every binding call.
//! - Strict origin pinning: verifies top-level frame URL on attach and every `Page.frameNavigated`,
//!   detaching immediately if a target navigates outside its verified Antigravity origin.
//! - Bounded 2-thread worker pool (`sync_channel(16)`) for native actions (prevents thread exhaustion).
//! - Same-origin CDP `Fetch.enable` (`*/__ag_theme_media__/*`) with RFC 9110 Range compliance.
//! - Omits `Runtime.enable` to avoid Electron V8 RemoteObject heap retention.
//! - Serialized single-writer config persistence with monotonic revisions (`{ skipSave: true, rev }`).

use crate::builder::{build_payload, BuildOptions};
use crate::cdp::{
    connect_ws, fetch_targets, filter_antigravity_pages, is_allowed_antigravity_url, origin_of_url,
    CdpTarget,
};
use crate::config::{
    append_log, current_config_revision, read_config, save_config_merge_rev,
    validate_image_data_uri,
};
use crate::ico::{png_dimensions, MAX_PNG_ICON_BYTES};
use crate::installer::{
    create_custom_shortcut, delete_custom_shortcut, list_custom_shortcuts, ShortcutSpec,
};
use crate::media_store::{
    delete_media, import_media_file, list_media, open_native_media_picker, read_media_cdp_response,
};
use crate::paths::{read_port_info, resolve_port_file, AppPaths};
use crate::sys::{acquire_single_instance, register_shutdown_flag, trim_working_set};
use crate::ws::{WsClient, WsEvent};
use crate::{safe_js_json, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, Sender, SyncSender, TryRecvError, TrySendError};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant, SystemTime};

static SHUTDOWN: AtomicBool = AtomicBool::new(false);
static PICKER_OPEN: AtomicBool = AtomicBool::new(false);
static LAST_TRIM: Mutex<Option<Instant>> = Mutex::new(None);

const MEDIA_URL_MARKER: &str = "/__ag_theme_media__/";
pub const ISOLATED_WORLD_NAME: &str = "ag_theme_isolated";
const MAX_CONFIG_BINDING_BYTES: usize = 8 * 1024 * 1024;
const MAX_ACTION_BINDING_BYTES: usize = 4 * 1024 * 1024;
const MAX_SAVE_CALLS_PER_10S: u32 = 60;
const MAX_ACTION_CALLS_PER_10S: u32 = 20;
const ACTION_POOL_THREADS: usize = 2;
const ACTION_QUEUE_BOUND: usize = 16;
const TRIM_MIN_INTERVAL: Duration = Duration::from_secs(30);

#[derive(Debug, Clone)]
pub struct DaemonOptions {
    pub paths: AppPaths,
    pub echo_stdout: bool,
    pub watch_themes: bool,
}

enum SessionCmd {
    Reinject,
    SyncConfig { cfg_json: String, rev: u64 },
    EvalIsolated(String),
    SyncTitleBar { color: &'static str, symbol_color: &'static str },
    Close,
}

type SessionMap = Arc<Mutex<HashMap<String, Sender<SessionCmd>>>>;

struct PickerGuard;

impl Drop for PickerGuard {
    fn drop(&mut self) {
        PICKER_OPEN.store(false, Ordering::SeqCst);
    }
}

struct RateWindow {
    window_start: Instant,
    count: u32,
}

impl RateWindow {
    fn new() -> Self {
        Self {
            window_start: Instant::now(),
            count: 0,
        }
    }

    fn allow(&mut self, max_per_10s: u32) -> bool {
        if self.window_start.elapsed() >= Duration::from_secs(10) {
            self.window_start = Instant::now();
            self.count = 0;
        }
        if self.count >= max_per_10s {
            return false;
        }
        self.count += 1;
        true
    }
}

fn maybe_trim_working_set(force: bool) {
    let mut guard = LAST_TRIM.lock().unwrap_or_else(|e| e.into_inner());
    let should_trim = force
        || match *guard {
            None => true,
            Some(prev) => prev.elapsed() >= TRIM_MIN_INTERVAL,
        };
    if should_trim {
        *guard = Some(Instant::now());
        drop(guard);
        trim_working_set();
    }
}

fn file_stamp(path: &Path) -> Option<(SystemTime, u64)> {
    let meta = fs::metadata(path).ok()?;
    let modified = meta.modified().ok()?;
    Some((modified, meta.len()))
}

fn http_reason_phrase(status: u16) -> &'static str {
    match status {
        200 => "OK",
        206 => "Partial Content",
        403 => "Forbidden",
        404 => "Not Found",
        405 => "Method Not Allowed",
        413 => "Content Too Large",
        416 => "Range Not Satisfiable",
        _ => "Internal Server Error",
    }
}

fn percent_decode_utf8(input: &str) -> Option<String> {
    let bytes = input.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 2 < bytes.len() {
            let h1 = (bytes[i + 1] as char).to_digit(16)?;
            let h2 = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((h1 << 4) | h2) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

fn extract_media_filename(url: &str) -> Option<String> {
    let pos = url.find(MEDIA_URL_MARKER)?;
    let rest = &url[pos + MEDIA_URL_MARKER.len()..];
    let clean_part = rest.split(&['?', '#'][..]).next().unwrap_or("");
    if clean_part.is_empty() {
        return None;
    }
    percent_decode_utf8(clean_part)
}

fn extract_header_ci(headers_val: Option<&Value>, target_name: &str) -> Option<String> {
    let obj = headers_val?.as_object()?;
    for (k, v) in obj {
        if k.eq_ignore_ascii_case(target_name) {
            if let Some(s) = v.as_str() {
                return Some(s.to_string());
            }
        }
    }
    None
}

/// Determines the exact Electron titlebar overlay colors from validated config + `themes.json`.
/// Only returns hardcoded static hex strings so zero untrusted data ever reaches Main World JS.
fn resolve_titlebar_colors(paths: &AppPaths, cfg: &Map<String, Value>) -> (&'static str, &'static str) {
    let wp_enabled = cfg.get("wpEnabled").and_then(Value::as_bool).unwrap_or(true);
    if !wp_enabled {
        return ("#111114", "#f8fafc");
    }
    let theme_name = cfg
        .get("themeName")
        .and_then(Value::as_str)
        .unwrap_or("Tahoe Midnight");
    let is_light = fs::read_to_string(&paths.themes_json)
        .ok()
        .and_then(|raw| serde_json::from_str::<Value>(&raw).ok())
        .and_then(|v| {
            v.get(theme_name)
                .and_then(|t| t.get("isLight"))
                .and_then(Value::as_bool)
        })
        .unwrap_or(false);
    let symbol = if is_light { "#0f172a" } else { "#f8fafc" };
    ("#00000000", symbol)
}

const LEGACY_MAIN_WORLD_CLEANUP_EXPR: &str = "(() => { if (window.__AG_THEME_REMOVE__) { try { window.__AG_THEME_REMOVE__(); } catch (e) {} try { delete window.__AG_THEME_REMOVE__; delete window.__AG_THEME_APPLY__; delete window.__AG_THEME_OPEN_STUDIO__; delete window.__ANTIGRAVITY_REMOVE_CUSTOM_THEME__; } catch (e) {} } try { delete window.agThemeAction; delete window.agThemeSaveConfig; } catch (e) {} })()";

fn build_titlebar_overlay_expr(color: &'static str, symbol_color: &'static str) -> String {
    format!(
        "if (window.electronNative && typeof window.electronNative.setTitleBarOverlay === 'function') {{ try {{ window.electronNative.setTitleBarOverlay({{ color: '{color}', symbolColor: '{symbol_color}' }}); }} catch (e) {{}} }}"
    )
}

fn broadcast_isolated_eval(sessions: &SessionMap, expr: &str) {
    let map = sessions.lock().unwrap();
    for tx in map.values() {
        let _ = tx.send(SessionCmd::EvalIsolated(expr.to_string()));
    }
}

fn broadcast_titlebar_sync(paths: &AppPaths, sessions: &SessionMap, cfg: &Map<String, Value>) {
    let (color, symbol_color) = resolve_titlebar_colors(paths, cfg);
    let map = sessions.lock().unwrap();
    for tx in map.values() {
        let _ = tx.send(SessionCmd::SyncTitleBar {
            color,
            symbol_color,
        });
    }
}

fn broadcast_catalogs(paths: &AppPaths, sessions: &SessionMap) {
    let media_json =
        safe_js_json(&list_media(paths)).unwrap_or_else(|_| r#"{"images":[],"videos":[]}"#.into());
    let shortcuts_json =
        safe_js_json(&list_custom_shortcuts(paths)).unwrap_or_else(|_| "[]".into());
    let expr = format!(
        "window.__AG_THEME_MEDIA__ = {media_json}; window.__AG_THEME_SHORTCUTS__ = {shortcuts_json}; if (window.__AG_THEME_ON_CATALOG_UPDATE__) {{ window.__AG_THEME_ON_CATALOG_UPDATE__(); }}"
    );
    broadcast_isolated_eval(sessions, &expr);
}

/// Reads sanitized config, revision, media catalog, shortcut manifest, and `dist/theme_payload.js` on-demand.
fn build_injected_source(
    paths: &AppPaths,
    missing_logged: &AtomicBool,
    echo_stdout: bool,
) -> Option<(String, Map<String, Value>)> {
    if !paths.payload_js.is_file() {
        if !missing_logged.swap(true, Ordering::Relaxed) {
            append_log(
                &paths.log_file,
                &format!(
                    "Payload not built yet ({}). Run: ag-theme build",
                    paths.payload_js.display()
                ),
                echo_stdout,
            );
        }
        return None;
    }
    missing_logged.store(false, Ordering::Relaxed);

    let cfg = read_config(&paths.config_json);
    let rev = current_config_revision();
    let cfg_json = safe_js_json(&Value::Object(cfg.clone())).unwrap_or_else(|_| "{}".into());
    let media_json =
        safe_js_json(&list_media(paths)).unwrap_or_else(|_| r#"{"images":[],"videos":[]}"#.into());
    let shortcuts_json =
        safe_js_json(&list_custom_shortcuts(paths)).unwrap_or_else(|_| "[]".into());

    let payload_code = match fs::read_to_string(&paths.payload_js) {
        Ok(s) => s,
        Err(e) => {
            append_log(
                &paths.log_file,
                &format!("Failed reading payload: {e}"),
                echo_stdout,
            );
            return None;
        }
    };

    let mut out = String::with_capacity(
        cfg_json.len() + media_json.len() + shortcuts_json.len() + payload_code.len() + 256,
    );
    out.push_str("window.__AG_THEME_INITIAL_CONFIG__ = ");
    out.push_str(&cfg_json);
    out.push_str(&format!(";\nwindow.__AG_THEME_LAST_REV__ = {rev};\n"));
    out.push_str("window.__AG_THEME_MEDIA__ = ");
    out.push_str(&media_json);
    out.push_str(";\nwindow.__AG_THEME_SHORTCUTS__ = ");
    out.push_str(&shortcuts_json);
    out.push_str(";\n");
    out.push_str(&payload_code);
    Some((out, cfg))
}

struct ActionJob {
    raw_payload: String,
    paths: Arc<AppPaths>,
    self_tx: Sender<SessionCmd>,
    sessions: SessionMap,
    echo_stdout: bool,
}

/// Fixed 2-thread bounded worker pool preventing unbounded thread creation from UI actions.
struct ActionPool {
    tx: SyncSender<ActionJob>,
}

impl ActionPool {
    fn new() -> Arc<Self> {
        let (tx, rx) = mpsc::sync_channel::<ActionJob>(ACTION_QUEUE_BOUND);
        let shared_rx = Arc::new(Mutex::new(rx));
        for idx in 0..ACTION_POOL_THREADS {
            let rx_clone = Arc::clone(&shared_rx);
            let _ = thread::Builder::new()
                .name(format!("ag-worker-{idx}"))
                .stack_size(512 * 1024)
                .spawn(move || loop {
                    let job = {
                        let guard = rx_clone.lock().unwrap_or_else(|e| e.into_inner());
                        guard.recv()
                    };
                    match job {
                        Ok(j) => execute_action_job(j),
                        Err(_) => break,
                    }
                });
        }
        Arc::new(Self { tx })
    }

    fn submit(&self, job: ActionJob) {
        if let Err(TrySendError::Full(rejected)) = self.tx.try_send(job) {
            let req_id = serde_json::from_str::<Value>(&rejected.raw_payload)
                .ok()
                .and_then(|v| v.get("reqId").cloned())
                .unwrap_or(Value::Null);
            send_action_error(
                &rejected.self_tx,
                req_id,
                "Daemon action queue is busy; try again shortly.",
            );
        }
    }
}

fn send_action_error(self_tx: &Sender<SessionCmd>, req_id: Value, message: &str) {
    let resp = json!({
        "reqId": req_id,
        "ok": false,
        "error": message,
    });
    if let Ok(resp_json) = safe_js_json(&resp) {
        let expr = format!(
            "if (window.__AG_THEME_ACTION_RESULT__) {{ window.__AG_THEME_ACTION_RESULT__({resp_json}); }}"
        );
        let _ = self_tx.send(SessionCmd::EvalIsolated(expr));
    }
}

fn execute_action_job(job: ActionJob) {
    let ActionJob {
        raw_payload,
        paths,
        self_tx,
        sessions,
        echo_stdout,
    } = job;

    let parsed = match serde_json::from_str::<Value>(&raw_payload) {
        Ok(v) if v.is_object() => v,
        Ok(_) => {
            append_log(
                &paths.log_file,
                "Ignored non-object agThemeAction payload.",
                echo_stdout,
            );
            return;
        }
        Err(e) => {
            append_log(
                &paths.log_file,
                &format!("agThemeAction JSON parse error: {e}"),
                echo_stdout,
            );
            return;
        }
    };

    let req_id = parsed.get("reqId").cloned().unwrap_or(Value::Null);
    let action = parsed
        .get("action")
        .and_then(Value::as_str)
        .unwrap_or("");

    let response: Value = match action {
        "listMedia" => {
            let media = list_media(&paths);
            let shortcuts = list_custom_shortcuts(&paths);
            json!({
                "reqId": req_id,
                "ok": true,
                "media": media,
                "shortcuts": shortcuts,
            })
        }
        "pickMedia" => {
            let kind = match parsed.get("kind").and_then(Value::as_str) {
                Some("video") => "video",
                _ => "image",
            };
            if PICKER_OPEN.swap(true, Ordering::SeqCst) {
                json!({
                    "reqId": req_id,
                    "ok": false,
                    "error": "Native file picker is already open.",
                })
            } else {
                let _guard = PickerGuard;
                match open_native_media_picker(kind) {
                    Ok(None) => json!({
                        "reqId": req_id,
                        "ok": true,
                        "canceled": true,
                        "media": list_media(&paths),
                    }),
                    Ok(Some(picked)) => match import_media_file(&paths, &picked, Some(kind)) {
                        Ok(item) => {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Imported {} media: {}",
                                    kind,
                                    item.get("fileName")
                                        .and_then(Value::as_str)
                                        .unwrap_or("unknown")
                                ),
                                echo_stdout,
                            );
                            let media = list_media(&paths);
                            broadcast_catalogs(&paths, &sessions);
                            json!({
                                "reqId": req_id,
                                "ok": true,
                                "canceled": false,
                                "item": item,
                                "media": media,
                            })
                        }
                        Err(e) => json!({
                            "reqId": req_id,
                            "ok": false,
                            "error": e.to_string(),
                            "media": list_media(&paths),
                        }),
                    },
                    Err(e) => json!({
                        "reqId": req_id,
                        "ok": false,
                        "error": e.to_string(),
                    }),
                }
            }
        }
        "deleteMedia" => {
            let file_name = parsed
                .get("fileName")
                .and_then(Value::as_str)
                .unwrap_or("");
            match delete_media(&paths, file_name) {
                Ok(deleted) => {
                    let media = list_media(&paths);
                    broadcast_catalogs(&paths, &sessions);
                    let cfg = read_config(&paths.config_json);
                    let rev = current_config_revision();
                    if let Ok(cfg_json) = safe_js_json(&Value::Object(cfg.clone())) {
                        let map = sessions.lock().unwrap();
                        for tx in map.values() {
                            let _ = tx.send(SessionCmd::SyncConfig {
                                cfg_json: cfg_json.clone(),
                                rev,
                            });
                        }
                    }
                    broadcast_titlebar_sync(&paths, &sessions, &cfg);
                    json!({
                        "reqId": req_id,
                        "ok": true,
                        "deleted": deleted,
                        "media": media,
                    })
                }
                Err(e) => json!({
                    "reqId": req_id,
                    "ok": false,
                    "error": e.to_string(),
                }),
            }
        }
        "createShortcut" => {
            let name = parsed
                .get("name")
                .and_then(Value::as_str)
                .map(|s| s.to_string());
            let also_start_menu = parsed
                .get("alsoStartMenu")
                .and_then(Value::as_bool)
                .unwrap_or(false);

            let icon_png_result: std::result::Result<Option<Vec<u8>>, String> =
                match parsed.get("iconPngDataUri").and_then(Value::as_str) {
                    Some(raw_uri) if !raw_uri.trim().is_empty() => {
                        match validate_image_data_uri(raw_uri, MAX_PNG_ICON_BYTES) {
                            Some(valid_uri) => {
                                if let Some(b64) =
                                    valid_uri.strip_prefix("data:image/png;base64,")
                                {
                                    match BASE64.decode(b64) {
                                        Ok(bytes) => match png_dimensions(&bytes) {
                                            Some((w, h)) if w <= 256 && h <= 256 => {
                                                Ok(Some(bytes))
                                            }
                                            _ => Err("Icon PNG must be <= 256x256 pixels.".into()),
                                        },
                                        Err(_) => Err("Failed decoding icon PNG base64.".into()),
                                    }
                                } else {
                                    Err("Icon payload must be a PNG data URI.".into())
                                }
                            }
                            None => Err(
                                "Icon image failed PNG magic-byte or size validation.".into(),
                            ),
                        }
                    }
                    _ => Ok(None),
                };

            match icon_png_result {
                Err(err_msg) => json!({
                    "reqId": req_id,
                    "ok": false,
                    "error": err_msg,
                }),
                Ok(icon_png_bytes) => {
                    let spec = ShortcutSpec {
                        name,
                        icon_file: None,
                        icon_png_bytes,
                        antigravity_exe: None,
                        also_start_menu,
                    };
                    match create_custom_shortcut(&paths, &spec) {
                        Ok((_manifest, entries)) => {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Created {} custom shortcut(s) via Studio.",
                                    entries.len()
                                ),
                                echo_stdout,
                            );
                            let shortcuts = list_custom_shortcuts(&paths);
                            broadcast_catalogs(&paths, &sessions);
                            json!({
                                "reqId": req_id,
                                "ok": true,
                                "created": entries,
                                "shortcuts": shortcuts,
                            })
                        }
                        Err(e) => json!({
                            "reqId": req_id,
                            "ok": false,
                            "error": e.to_string(),
                        }),
                    }
                }
            }
        }
        "deleteShortcut" => {
            let path = parsed
                .get("path")
                .and_then(Value::as_str)
                .unwrap_or("");
            match delete_custom_shortcut(&paths, path) {
                Ok(removed) => {
                    let shortcuts = list_custom_shortcuts(&paths);
                    broadcast_catalogs(&paths, &sessions);
                    json!({
                        "reqId": req_id,
                        "ok": true,
                        "removed": removed,
                        "shortcuts": shortcuts,
                    })
                }
                Err(e) => json!({
                    "reqId": req_id,
                    "ok": false,
                    "error": e.to_string(),
                }),
            }
        }
        _ => json!({
            "reqId": req_id,
            "ok": false,
            "error": "Unsupported daemon action.",
        }),
    };

    if let Ok(resp_json) = safe_js_json(&response) {
        let expr = format!(
            "if (window.__AG_THEME_ACTION_RESULT__) {{ window.__AG_THEME_ACTION_RESULT__({resp_json}); }}"
        );
        let _ = self_tx.send(SessionCmd::EvalIsolated(expr));
    }
    maybe_trim_working_set(false);
}

fn spawn_session(
    target: CdpTarget,
    paths: Arc<AppPaths>,
    sessions: SessionMap,
    action_pool: Arc<ActionPool>,
    missing_logged: Arc<AtomicBool>,
    echo_stdout: bool,
) {
    let (tx, rx) = mpsc::channel::<SessionCmd>();
    let self_tx = tx.clone();
    let target_id = target.id.clone();

    {
        let mut map = sessions.lock().unwrap();
        if map.contains_key(&target_id) {
            return;
        }
        map.insert(target_id.clone(), tx);
    }

    let thread_name = format!("cdp-{}", &target_id[..target_id.len().min(8)]);
    let builder = thread::Builder::new()
        .name(thread_name)
        .stack_size(256 * 1024);

    let sessions_cleanup = Arc::clone(&sessions);
    let id_cleanup = target_id.clone();
    let res = builder.spawn(move || {
        run_session_loop(
            target,
            rx,
            self_tx,
            &paths,
            &sessions,
            &action_pool,
            &missing_logged,
            echo_stdout,
        );
        sessions.lock().unwrap().remove(&target_id);
        maybe_trim_working_set(true);
    });

    if res.is_err() {
        sessions_cleanup.lock().unwrap().remove(&id_cleanup);
    }
}

fn run_session_loop(
    target: CdpTarget,
    rx: Receiver<SessionCmd>,
    self_tx: Sender<SessionCmd>,
    paths: &Arc<AppPaths>,
    sessions: &SessionMap,
    action_pool: &Arc<ActionPool>,
    missing_logged: &AtomicBool,
    echo_stdout: bool,
) {
    if !is_allowed_antigravity_url(&target.url) {
        return;
    }
    let Some(pinned_origin) = origin_of_url(&target.url) else {
        return;
    };

    let mut ws = match connect_ws(&target.web_socket_debugger_url, Duration::from_millis(80)) {
        Ok(ws) => ws,
        Err(e) => {
            append_log(
                &paths.log_file,
                &format!("Attach error for {}: {e}", target.id),
                echo_stdout,
            );
            return;
        }
    };

    let mut next_id: u64 = 1;
    let mut main_frame_id: Option<String> = None;
    let mut isolated_ctx_id: Option<u64> = None;
    let mut doc_script_id: Option<String> = None;
    let mut pending_create_world_id: Option<u64> = None;
    let mut pending_doc_script_call_id: Option<u64> = None;
    let mut pending_eval_queue: Vec<String> = Vec::new();
    let mut save_rate = RateWindow::new();
    let mut action_rate = RateWindow::new();

    let send_cdp = |ws: &mut WsClient,
                    next_id: &mut u64,
                    method: &str,
                    params: Value|
     -> Result<u64> {
        let id = *next_id;
        *next_id += 1;
        let msg = json!({ "id": id, "method": method, "params": params }).to_string();
        ws.send_text(&msg)?;
        Ok(id)
    };

    let inject_into_world = |ws: &mut WsClient,
                             next_id: &mut u64,
                             ctx_id: u64,
                             doc_script_id: &mut Option<String>,
                             pending_doc_script_call_id: &mut Option<u64>|
     -> Result<()> {
        let Some((src, cfg)) = build_injected_source(paths, missing_logged, echo_stdout) else {
            return Ok(());
        };
        if let Some(old_id) = doc_script_id.take() {
            let _ = send_cdp(
                ws,
                next_id,
                "Page.removeScriptToEvaluateOnNewDocument",
                json!({ "identifier": old_id }),
            );
        }
        let reg_id = send_cdp(
            ws,
            next_id,
            "Page.addScriptToEvaluateOnNewDocument",
            json!({
                "source": &src,
                "worldName": ISOLATED_WORLD_NAME,
            }),
        )?;
        *pending_doc_script_call_id = Some(reg_id);

        send_cdp(
            ws,
            next_id,
            "Runtime.evaluate",
            json!({
                "expression": &src,
                "contextId": ctx_id,
                "awaitPromise": false,
            }),
        )?;
        drop(src);

        // Sync native Electron titlebar overlay via strictly hardcoded Main-World colors.
        let (color, symbol_color) = resolve_titlebar_colors(paths, &cfg);
        let tbo_expr = build_titlebar_overlay_expr(color, symbol_color);
        let _ = send_cdp(
            ws,
            next_id,
            "Runtime.evaluate",
            json!({ "expression": tbo_expr, "awaitPromise": false }),
        );

        maybe_trim_working_set(false);
        Ok(())
    };

    // Enable Page navigation events + targeted same-origin media Fetch interception,
    // then query the top-level frame tree before creating our Isolated World and attaching bindings.
    // Deliberately NEVER call `Page.setBypassCSP` or `Runtime.enable`.
    if send_cdp(&mut ws, &mut next_id, "Page.enable", json!({})).is_err() {
        return;
    }
    let _ = send_cdp(
        &mut ws,
        &mut next_id,
        "Fetch.enable",
        json!({
            "patterns": [{
                "urlPattern": "*/__ag_theme_media__/*",
                "requestStage": "Request"
            }]
        }),
    );

    let mut pending_frame_tree_id =
        match send_cdp(&mut ws, &mut next_id, "Page.getFrameTree", json!({})) {
            Ok(id) => Some(id),
            Err(_) => return,
        };

    while !SHUTDOWN.load(Ordering::Relaxed) {
        loop {
            match rx.try_recv() {
                Ok(SessionCmd::Reinject) => {
                    if let Some(ctx_id) = isolated_ctx_id {
                        if inject_into_world(
                            &mut ws,
                            &mut next_id,
                            ctx_id,
                            &mut doc_script_id,
                            &mut pending_doc_script_call_id,
                        )
                        .is_err()
                        {
                            return;
                        }
                    } else if let Some(ref fid) = main_frame_id {
                        match send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Page.createIsolatedWorld",
                            json!({
                                "frameId": fid,
                                "worldName": ISOLATED_WORLD_NAME,
                            }),
                        ) {
                            Ok(id) => pending_create_world_id = Some(id),
                            Err(_) => return,
                        }
                    }
                }
                Ok(SessionCmd::SyncConfig { cfg_json, rev }) => {
                    let expr = format!(
                        "window.__AG_THEME_INITIAL_CONFIG__ = {cfg_json}; if (window.__AG_THEME_APPLY__) {{ window.__AG_THEME_APPLY__({cfg_json}, {{ skipSave: true, rev: {rev} }}); }}"
                    );
                    if let Some(ctx_id) = isolated_ctx_id {
                        if send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Runtime.evaluate",
                            json!({
                                "expression": expr,
                                "contextId": ctx_id,
                                "awaitPromise": false,
                            }),
                        )
                        .is_err()
                        {
                            return;
                        }
                    } else if pending_eval_queue.len() < 16 {
                        pending_eval_queue.push(expr);
                    }
                }
                Ok(SessionCmd::EvalIsolated(expr)) => {
                    if let Some(ctx_id) = isolated_ctx_id {
                        if send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Runtime.evaluate",
                            json!({
                                "expression": expr,
                                "contextId": ctx_id,
                                "awaitPromise": false,
                            }),
                        )
                        .is_err()
                        {
                            return;
                        }
                    } else if pending_eval_queue.len() < 16 {
                        pending_eval_queue.push(expr);
                    }
                }
                Ok(SessionCmd::SyncTitleBar {
                    color,
                    symbol_color,
                }) => {
                    let expr = build_titlebar_overlay_expr(color, symbol_color);
                    if send_cdp(
                        &mut ws,
                        &mut next_id,
                        "Runtime.evaluate",
                        json!({ "expression": expr, "awaitPromise": false }),
                    )
                    .is_err()
                    {
                        return;
                    }
                }
                Ok(SessionCmd::Close) | Err(TryRecvError::Disconnected) => {
                    ws.close();
                    return;
                }
                Err(TryRecvError::Empty) => break,
            }
        }

        match ws.read_event() {
            Ok(WsEvent::Text(txt)) => {
                let Ok(msg) = serde_json::from_str::<Value>(&txt) else {
                    continue;
                };

                if let Some(id) = msg.get("id").and_then(Value::as_u64) {
                    if pending_frame_tree_id == Some(id) {
                        pending_frame_tree_id = None;
                        let frame_id = msg
                            .pointer("/result/frameTree/frame/id")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        let frame_url = msg
                            .pointer("/result/frameTree/frame/url")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if frame_id.is_empty()
                            || !is_allowed_antigravity_url(frame_url)
                            || origin_of_url(frame_url).as_deref() != Some(pinned_origin.as_str())
                        {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Detaching target {}: top frame URL '{}' failed origin verification (expected {}).",
                                    target.id, frame_url, pinned_origin
                                ),
                                echo_stdout,
                            );
                            ws.close();
                            return;
                        }
                        main_frame_id = Some(frame_id.to_string());
                        match send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Page.createIsolatedWorld",
                            json!({
                                "frameId": frame_id,
                                "worldName": ISOLATED_WORLD_NAME,
                            }),
                        ) {
                            Ok(cid) => pending_create_world_id = Some(cid),
                            Err(_) => return,
                        }
                    } else if pending_create_world_id == Some(id) {
                        pending_create_world_id = None;
                        let Some(ctx_id) = msg
                            .pointer("/result/executionContextId")
                            .and_then(Value::as_u64)
                        else {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Failed creating isolated world for target {}: missing executionContextId.",
                                    target.id
                                ),
                                echo_stdout,
                            );
                            ws.close();
                            return;
                        };
                        let first_attach = isolated_ctx_id.is_none();
                        isolated_ctx_id = Some(ctx_id);

                        // Bind privileged functions strictly to this exact Isolated World executionContextId
                        // AFTER Page.createIsolatedWorld (required when Runtime.enable is intentionally omitted).
                        if send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Runtime.addBinding",
                            json!({
                                "name": "agThemeSaveConfig",
                                "executionContextId": ctx_id,
                            }),
                        )
                        .is_err()
                            || send_cdp(
                                &mut ws,
                                &mut next_id,
                                "Runtime.addBinding",
                                json!({
                                    "name": "agThemeAction",
                                    "executionContextId": ctx_id,
                                }),
                            )
                            .is_err()
                        {
                            return;
                        }

                        if first_attach {
                            let _ = send_cdp(
                                &mut ws,
                                &mut next_id,
                                "Runtime.evaluate",
                                json!({
                                    "expression": LEGACY_MAIN_WORLD_CLEANUP_EXPR,
                                    "awaitPromise": false,
                                }),
                            );
                        }

                        if let Err(e) = inject_into_world(
                            &mut ws,
                            &mut next_id,
                            ctx_id,
                            &mut doc_script_id,
                            &mut pending_doc_script_call_id,
                        ) {
                            append_log(
                                &paths.log_file,
                                &format!("Isolated inject error for {}: {e}", target.id),
                                echo_stdout,
                            );
                            return;
                        }

                        if first_attach {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Attached target {} ({}, isolatedWorld={}, ctx={})",
                                    target.id, target.url, ISOLATED_WORLD_NAME, ctx_id
                                ),
                                echo_stdout,
                            );
                        }

                        for queued in pending_eval_queue.drain(..) {
                            let _ = send_cdp(
                                &mut ws,
                                &mut next_id,
                                "Runtime.evaluate",
                                json!({
                                    "expression": queued,
                                    "contextId": ctx_id,
                                    "awaitPromise": false,
                                }),
                            );
                        }
                    } else if pending_doc_script_call_id == Some(id) {
                        pending_doc_script_call_id = None;
                        if let Some(ident) =
                            msg.pointer("/result/identifier").and_then(Value::as_str)
                        {
                            doc_script_id = Some(ident.to_string());
                        }
                    }
                    continue;
                }

                let method = msg.get("method").and_then(Value::as_str).unwrap_or("");
                if method == "Fetch.requestPaused" {
                    let Some(request_id) =
                        msg.pointer("/params/requestId").and_then(Value::as_str)
                    else {
                        continue;
                    };
                    let url = msg
                        .pointer("/params/request/url")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let http_method = msg
                        .pointer("/params/request/method")
                        .and_then(Value::as_str)
                        .unwrap_or("GET");

                    // Enforce strict same-origin media delivery matching the pinned Antigravity origin.
                    let same_origin =
                        origin_of_url(url).as_deref() == Some(pinned_origin.as_str());
                    let Some(file_name) = same_origin
                        .then(|| extract_media_filename(url))
                        .flatten()
                    else {
                        let _ = send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Fetch.continueRequest",
                            json!({ "requestId": request_id }),
                        );
                        continue;
                    };

                    if !http_method.eq_ignore_ascii_case("GET")
                        && !http_method.eq_ignore_ascii_case("HEAD")
                    {
                        let _ = send_cdp(
                            &mut ws,
                            &mut next_id,
                            "Fetch.fulfillRequest",
                            json!({
                                "requestId": request_id,
                                "responseCode": 405,
                                "responsePhrase": "Method Not Allowed",
                                "responseHeaders": [{ "name": "Allow", "value": "GET, HEAD" }],
                            }),
                        );
                        continue;
                    }

                    let range_hdr =
                        extract_header_ci(msg.pointer("/params/request/headers"), "range");
                    let head_only = http_method.eq_ignore_ascii_case("HEAD");
                    let slice = read_media_cdp_response(
                        paths,
                        &file_name,
                        range_hdr.as_deref(),
                        head_only,
                    );
                    let resp_headers: Vec<Value> = slice
                        .headers
                        .iter()
                        .map(|(k, v)| json!({ "name": k, "value": v }))
                        .collect();

                    let mut fulfill_params = json!({
                        "requestId": request_id,
                        "responseCode": slice.status,
                        "responsePhrase": http_reason_phrase(slice.status),
                        "responseHeaders": resp_headers,
                    });
                    if !slice.body_b64.is_empty() {
                        if let Some(obj) = fulfill_params.as_object_mut() {
                            obj.insert("body".into(), Value::String(slice.body_b64));
                        }
                    }

                    if send_cdp(
                        &mut ws,
                        &mut next_id,
                        "Fetch.fulfillRequest",
                        fulfill_params,
                    )
                    .is_err()
                    {
                        return;
                    }
                } else if method == "Runtime.bindingCalled" {
                    let caller_ctx = msg
                        .pointer("/params/executionContextId")
                        .and_then(Value::as_u64);
                    if isolated_ctx_id.is_none() || caller_ctx != isolated_ctx_id {
                        append_log(
                            &paths.log_file,
                            &format!(
                                "Blocked Runtime.bindingCalled from unverified executionContextId {:?} (expected {:?}).",
                                caller_ctx, isolated_ctx_id
                            ),
                            echo_stdout,
                        );
                        continue;
                    }

                    let binding_name = msg
                        .pointer("/params/name")
                        .and_then(Value::as_str)
                        .unwrap_or("");
                    let raw_payload = msg
                        .pointer("/params/payload")
                        .and_then(Value::as_str)
                        .unwrap_or("{}");

                    if binding_name == "agThemeSaveConfig" {
                        if raw_payload.len() > MAX_CONFIG_BINDING_BYTES {
                            append_log(
                                &paths.log_file,
                                "Blocked oversized agThemeSaveConfig payload.",
                                echo_stdout,
                            );
                            continue;
                        }
                        if !save_rate.allow(MAX_SAVE_CALLS_PER_10S) {
                            append_log(
                                &paths.log_file,
                                "Rate-limited excessive agThemeSaveConfig calls.",
                                echo_stdout,
                            );
                            continue;
                        }
                        match serde_json::from_str::<Value>(raw_payload) {
                            Ok(Value::Object(incoming)) => {
                                match save_config_merge_rev(&paths.config_json, &incoming) {
                                    Ok((merged, rev)) => {
                                        broadcast_titlebar_sync(paths, sessions, &merged);
                                        if let Ok(cfg_json) = safe_js_json(&Value::Object(merged)) {
                                            let map = sessions.lock().unwrap();
                                            for (other_id, other_tx) in map.iter() {
                                                if other_id != &target.id {
                                                    let _ = other_tx.send(SessionCmd::SyncConfig {
                                                        cfg_json: cfg_json.clone(),
                                                        rev,
                                                    });
                                                }
                                            }
                                        }
                                        maybe_trim_working_set(false);
                                    }
                                    Err(e) => append_log(
                                        &paths.log_file,
                                        &format!("Failed saving theme_config.json: {e}"),
                                        echo_stdout,
                                    ),
                                }
                            }
                            Ok(_) => {}
                            Err(e) => append_log(
                                &paths.log_file,
                                &format!("Config binding JSON error: {e}"),
                                echo_stdout,
                            ),
                        }
                    } else if binding_name == "agThemeAction" {
                        if raw_payload.len() > MAX_ACTION_BINDING_BYTES {
                            append_log(
                                &paths.log_file,
                                "Blocked oversized agThemeAction payload.",
                                echo_stdout,
                            );
                            send_action_error(&self_tx, Value::Null, "Action payload exceeds 4 MiB limit.");
                            continue;
                        }
                        if !action_rate.allow(MAX_ACTION_CALLS_PER_10S) {
                            let req_id = serde_json::from_str::<Value>(raw_payload)
                                .ok()
                                .and_then(|v| v.get("reqId").cloned())
                                .unwrap_or(Value::Null);
                            send_action_error(
                                &self_tx,
                                req_id,
                                "Rate limit exceeded; please slow down.",
                            );
                            continue;
                        }
                        action_pool.submit(ActionJob {
                            raw_payload: raw_payload.to_string(),
                            paths: Arc::clone(paths),
                            self_tx: self_tx.clone(),
                            sessions: Arc::clone(sessions),
                            echo_stdout,
                        });
                    }
                } else if method == "Page.frameNavigated" {
                    let is_top_frame = msg.pointer("/params/frame").is_some()
                        && msg
                            .pointer("/params/frame/parentId")
                            .map(Value::is_null)
                            .unwrap_or(true);
                    if is_top_frame {
                        let nav_url = msg
                            .pointer("/params/frame/url")
                            .and_then(Value::as_str)
                            .unwrap_or("");
                        if !is_allowed_antigravity_url(nav_url)
                            || origin_of_url(nav_url).as_deref() != Some(pinned_origin.as_str())
                        {
                            append_log(
                                &paths.log_file,
                                &format!(
                                    "Detaching target {}: navigated outside pinned origin '{}' to '{}'.",
                                    target.id, pinned_origin, nav_url
                                ),
                                echo_stdout,
                            );
                            ws.close();
                            return;
                        }
                        if let Some(fid) = msg
                            .pointer("/params/frame/id")
                            .and_then(Value::as_str)
                            .filter(|s| !s.is_empty())
                        {
                            main_frame_id = Some(fid.to_string());
                        }
                        isolated_ctx_id = None;
                        if let Some(ref fid) = main_frame_id {
                            match send_cdp(
                                &mut ws,
                                &mut next_id,
                                "Page.createIsolatedWorld",
                                json!({
                                    "frameId": fid,
                                    "worldName": ISOLATED_WORLD_NAME,
                                }),
                            ) {
                                Ok(cid) => pending_create_world_id = Some(cid),
                                Err(_) => return,
                            }
                        }
                    }
                }
            }
            Ok(WsEvent::Ping(data)) => {
                if ws.send_pong(&data).is_err() {
                    return;
                }
            }
            Ok(WsEvent::Close) => return,
            Ok(WsEvent::Timeout | WsEvent::Binary(_) | WsEvent::Pong(_)) => continue,
            Err(_) => return,
        }
    }

    ws.close();
}

fn close_all_sessions(sessions: &SessionMap) {
    let mut map = sessions.lock().unwrap();
    for (_id, tx) in map.drain() {
        let _ = tx.send(SessionCmd::Close);
    }
}

pub fn run(opts: DaemonOptions) -> Result<()> {
    SHUTDOWN.store(false, Ordering::SeqCst);
    register_shutdown_flag(&SHUTDOWN);

    let Some(_instance_guard) =
        acquire_single_instance(&opts.paths.root, &opts.paths.pid_file)?
    else {
        append_log(
            &opts.paths.log_file,
            "Another daemon instance already holds the single-instance lock. Exiting.",
            opts.echo_stdout,
        );
        return Ok(());
    };

    let paths = Arc::new(opts.paths);
    let sessions: SessionMap = Arc::new(Mutex::new(HashMap::new()));
    let action_pool = ActionPool::new();
    let missing_logged = Arc::new(AtomicBool::new(false));

    append_log(
        &paths.log_file,
        &format!(
            "Clean Liquid Glass daemon v{} started (PID {}, os={}, portFile={}, watchThemes={}, isolatedWorld={}, cspBypass=false, httpServer=none).",
            env!("CARGO_PKG_VERSION"),
            std::process::id(),
            std::env::consts::OS,
            resolve_port_file().display(),
            opts.watch_themes,
            ISOLATED_WORLD_NAME,
        ),
        opts.echo_stdout,
    );

    let mut last_port: Option<u16> = None;
    let mut last_payload_stamp = file_stamp(&paths.payload_js);
    let mut last_themes_stamp = file_stamp(&paths.themes_json);
    let mut last_core_stamp = file_stamp(&paths.core_js);
    let mut last_studio_stamp = file_stamp(&paths.studio_js);
    let mut last_scan = Instant::now() - Duration::from_secs(10);

    maybe_trim_working_set(true);

    while !SHUTDOWN.load(Ordering::Relaxed) {
        if opts.watch_themes {
            let cur_themes = file_stamp(&paths.themes_json);
            let cur_core = file_stamp(&paths.core_js);
            let cur_studio = file_stamp(&paths.studio_js);
            if cur_themes != last_themes_stamp
                || cur_core != last_core_stamp
                || cur_studio != last_studio_stamp
            {
                last_themes_stamp = cur_themes;
                last_core_stamp = cur_core;
                last_studio_stamp = cur_studio;
                thread::sleep(Duration::from_millis(120));
                let build_opts = BuildOptions {
                    themes_path: paths.themes_json.clone(),
                    core_js_path: paths.core_js.clone(),
                    studio_js_path: paths.studio_js.clone(),
                    out_path: paths.payload_js.clone(),
                };
                match build_payload(&build_opts) {
                    Ok(rep) => append_log(
                        &paths.log_file,
                        &format!(
                            "Auto-rebuilt {} ({:.1} KB in {} ms).",
                            rep.out_path.display(),
                            rep.size_bytes as f64 / 1024.0,
                            rep.elapsed_ms
                        ),
                        opts.echo_stdout,
                    ),
                    Err(e) => append_log(
                        &paths.log_file,
                        &format!("Auto-rebuild failed: {e}"),
                        opts.echo_stdout,
                    ),
                }
            }
        }

        let cur_payload_stamp = file_stamp(&paths.payload_js);
        if cur_payload_stamp != last_payload_stamp {
            last_payload_stamp = cur_payload_stamp;
            if cur_payload_stamp.is_some() {
                append_log(
                    &paths.log_file,
                    "Detected dist/theme_payload.js update; hot-reloading attached pages.",
                    opts.echo_stdout,
                );
                let map = sessions.lock().unwrap();
                for tx in map.values() {
                    let _ = tx.send(SessionCmd::Reinject);
                }
            }
        }

        if last_scan.elapsed() >= Duration::from_millis(1500) {
            last_scan = Instant::now();
            if let Some(info) = read_port_info() {
                if last_port.is_some() && last_port != Some(info.port) {
                    close_all_sessions(&sessions);
                }
                last_port = Some(info.port);

                if let Ok(targets) = fetch_targets(info.port, Duration::from_millis(1800)) {
                    let pages = filter_antigravity_pages(targets);
                    let live_ids: HashSet<String> = pages.iter().map(|p| p.id.clone()).collect();

                    {
                        let mut map = sessions.lock().unwrap();
                        let stale_ids: Vec<String> = map
                            .keys()
                            .filter(|id| !live_ids.contains(*id))
                            .cloned()
                            .collect();
                        for id in stale_ids {
                            if let Some(tx) = map.remove(&id) {
                                let _ = tx.send(SessionCmd::Close);
                            }
                        }
                    }

                    for page in pages {
                        spawn_session(
                            page,
                            Arc::clone(&paths),
                            Arc::clone(&sessions),
                            Arc::clone(&action_pool),
                            Arc::clone(&missing_logged),
                            opts.echo_stdout,
                        );
                    }
                }
            } else if last_port.is_some() {
                close_all_sessions(&sessions);
                last_port = None;
                maybe_trim_working_set(true);
            }
        }

        let sleep_ms = if opts.watch_themes { 250 } else { 1000 };
        thread::sleep(Duration::from_millis(sleep_ms));
    }

    append_log(&paths.log_file, "Shutting down daemon.", opts.echo_stdout);
    close_all_sessions(&sessions);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_media_filenames_from_virtual_fetch_urls() {
        assert_eq!(
            extract_media_filename(
                "https://127.0.0.1:53265/__ag_theme_media__/0123456789abcdef_live.mp4?t=1"
            )
            .as_deref(),
            Some("0123456789abcdef_live.mp4")
        );
        assert_eq!(
            extract_media_filename(
                "https://127.0.0.1:53265/__ag_theme_media__/..%2Fsecret.txt"
            )
            .as_deref(),
            Some("../secret.txt")
        );
        assert!(extract_media_filename("https://127.0.0.1:53265/api/other").is_none());
    }

    #[test]
    fn rate_window_enforces_burst_limit() {
        let mut rw = RateWindow::new();
        for _ in 0..5 {
            assert!(rw.allow(5));
        }
        assert!(!rw.allow(5));
    }
}
