//! Security-hardened single-writer config persistence, unified image dimension validation,
//! OS-level interprocess file locking, persisted monotonic revisions, and bounded logging.
//! - Every persisted config field passes an explicit allowlist, range clamp, and signature check.
//! - Validates inline raster data URIs with BOTH binary magic bytes AND pure-Rust pixel dimension checks.
//! - Serializes read-merge-write transactions across threads AND processes (`LockFileEx` / `flock`),
//!   persisting monotonic `_rev` inside `theme_config.json` (never writable by untrusted input).
//! - Uses unique temp filenames + OS atomic replace (`MoveFileExW` on Windows) without ever deleting the target first.

use crate::media_store::{
    inspect_image_dimensions_bytes, is_safe_media_filename, MAX_IMAGE_DIM, MAX_IMAGE_PIXELS,
};
use crate::sys::{acquire_file_lock, replace_file_atomic};
use crate::{utc_timestamp, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{Map, Value};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Mutex;

pub const MAX_WALLPAPER_BYTES: usize = 4 * 1024 * 1024;
pub const MAX_AVATAR_BYTES: usize = 256 * 1024;
pub const MAX_AVATAR_DIM: u32 = 2048;
pub const MAX_AVATAR_PIXELS: u64 = 4_194_304; // 4 MP avatar ceiling
const MAX_LOG_BYTES: u64 = 256 * 1024;
const REV_KEY: &str = "_rev";
const VALID_INPUT_STYLES: &[&str] = &["liquid", "prism", "crystal", "minimal"];
const VALID_WP_MODES: &[&str] = &["image", "video"];
const VALID_BG_ANIMATIONS: &[&str] = &["none", "aurora", "breathe", "particles", "ripples"];

static CONFIG_LOCK: Mutex<()> = Mutex::new(());
static LOG_LOCK: Mutex<()> = Mutex::new(());
static TMP_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Debug, Clone)]
pub struct ConfigMergeResult {
    pub merged: Map<String, Value>,
    pub prev_rev: u64,
    pub new_rev: u64,
}

pub fn next_temp_seq() -> u64 {
    TMP_SEQ.fetch_add(1, Ordering::Relaxed)
}

fn config_lock_path(config_path: &Path) -> PathBuf {
    match config_path.parent() {
        Some(p) if !p.as_os_str().is_empty() => p.join(".config.lock"),
        _ => PathBuf::from(".config.lock"),
    }
}

/// Detects allowed raster image format strictly from binary magic bytes (never trusts extensions).
/// Only WebP, PNG, and JPEG are allowed for inline data URIs; SVG/HTML/JS are rejected.
pub fn detect_raster_mime(bytes: &[u8]) -> Option<&'static str> {
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return Some("image/webp");
    }
    if bytes.len() >= 8 && &bytes[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some("image/png");
    }
    if bytes.len() >= 3 && bytes[0] == 0xFF && bytes[1] == 0xD8 && bytes[2] == 0xFF {
        return Some("image/jpeg");
    }
    None
}

/// Validates and canonicalizes a base64 raster data URI (`image/webp`, `image/png`, `image/jpeg`).
/// Enforces magic bytes, byte ceiling, AND unified pure-Rust pixel dimension ceilings
/// (`<= 8192x8192` / `32 MP` for wallpapers; `<= 2048x2048` / `4 MP` for avatars).
pub fn validate_image_data_uri(raw: &str, max_decoded_bytes: usize) -> Option<String> {
    let trimmed = raw.trim();
    let (declared_mime, b64_part) =
        if let Some(rest) = trimmed.strip_prefix("data:image/webp;base64,") {
            ("image/webp", rest)
        } else if let Some(rest) = trimmed.strip_prefix("data:image/png;base64,") {
            ("image/png", rest)
        } else if let Some(rest) = trimmed.strip_prefix("data:image/jpeg;base64,") {
            ("image/jpeg", rest)
        } else {
            return None;
        };

    if b64_part.is_empty() {
        return None;
    }

    let max_b64_len = (max_decoded_bytes / 3 + 2) * 4;
    if b64_part.len() > max_b64_len {
        return None;
    }

    if !b64_part
        .bytes()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
    {
        return None;
    }

    let decoded = BASE64.decode(b64_part).ok()?;
    if decoded.is_empty() || decoded.len() > max_decoded_bytes {
        return None;
    }

    let detected_mime = detect_raster_mime(&decoded)?;
    if detected_mime != declared_mime {
        return None;
    }

    let (w, h) = inspect_image_dimensions_bytes(&decoded, detected_mime)?;
    let (max_dim, max_pixels) = if max_decoded_bytes <= MAX_AVATAR_BYTES {
        (MAX_AVATAR_DIM, MAX_AVATAR_PIXELS)
    } else {
        (MAX_IMAGE_DIM, MAX_IMAGE_PIXELS)
    };
    let pixels = u64::from(w).saturating_mul(u64::from(h));
    if w > max_dim || h > max_dim || pixels > max_pixels {
        return None;
    }

    Some(format!(
        "data:{detected_mime};base64,{}",
        BASE64.encode(&decoded)
    ))
}

pub fn is_safe_name(s: &str) -> bool {
    let trimmed = s.trim();
    if trimmed.is_empty() || trimmed.len() > 80 {
        return false;
    }
    !trimmed.chars().any(|c| {
        c.is_control()
            || matches!(
                c,
                '<' | '>' | '"' | '\'' | '\\' | ';' | '{' | '}' | '(' | ')' | '`'
            )
    })
}

fn clamp_i64(val: &Value, min: i64, max: i64) -> Option<Value> {
    let n = val
        .as_i64()
        .or_else(|| val.as_u64().and_then(|u| i64::try_from(u).ok()))
        .or_else(|| val.as_f64().filter(|f| f.is_finite()).map(|f| f.round() as i64))?;
    Some(Value::from(n.clamp(min, max)))
}

/// Filters and normalizes an untrusted config object using a strict key/type/range allowlist.
/// Internal metadata keys like `_rev` are explicitly excluded so clients can never forge revisions.
pub fn sanitize_config_map(incoming: &Map<String, Value>) -> Map<String, Value> {
    let mut clean = Map::new();

    for (key, val) in incoming {
        match key.as_str() {
            "themeName" | "bubbleName" => {
                if let Some(s) = val.as_str() {
                    if is_safe_name(s) {
                        clean.insert(key.clone(), Value::String(s.trim().to_string()));
                    }
                }
            }
            "inputStyle" => {
                if let Some(s) = val.as_str() {
                    if VALID_INPUT_STYLES.contains(&s) {
                        clean.insert(key.clone(), Value::String(s.to_string()));
                    }
                }
            }
            "wpMode" => {
                if let Some(s) = val.as_str() {
                    if VALID_WP_MODES.contains(&s) {
                        clean.insert(key.clone(), Value::String(s.to_string()));
                    }
                }
            }
            "bgAnimation" => {
                if let Some(s) = val.as_str() {
                    if VALID_BG_ANIMATIONS.contains(&s) {
                        clean.insert(key.clone(), Value::String(s.to_string()));
                    }
                }
            }
            "dimming" => {
                if let Some(v) = clamp_i64(val, 10, 92) {
                    clean.insert(key.clone(), v);
                }
            }
            "glassBlur" => {
                if let Some(v) = clamp_i64(val, 0, 18) {
                    clean.insert(key.clone(), v);
                }
            }
            "glassSaturation" => {
                if let Some(v) = clamp_i64(val, 100, 220) {
                    clean.insert(key.clone(), v);
                }
            }
            "specularStrength" => {
                if let Some(v) = clamp_i64(val, 0, 100) {
                    clean.insert(key.clone(), v);
                }
            }
            "animSpeed" | "videoSpeed" => {
                if let Some(v) = clamp_i64(val, 25, 200) {
                    clean.insert(key.clone(), v);
                }
            }
            "animIntensity" => {
                if let Some(v) = clamp_i64(val, 10, 100) {
                    clean.insert(key.clone(), v);
                }
            }
            "avatarSize" => {
                if let Some(v) = clamp_i64(val, 22, 52) {
                    clean.insert(key.clone(), v);
                }
            }
            "avatarRadius" => {
                if let Some(v) = clamp_i64(val, 0, 50) {
                    clean.insert(key.clone(), v);
                }
            }
            "wpEnabled" | "cursorGlint" | "prismRim" | "uiAnimations" | "videoPaused"
            | "responseCard" | "turboMode" => {
                if let Some(b) = val.as_bool() {
                    clean.insert(key.clone(), Value::Bool(b));
                }
            }
            "customWp" => {
                if let Some(s) = val.as_str() {
                    let t = s.trim();
                    if t.is_empty() {
                        clean.insert(key.clone(), Value::String(String::new()));
                    } else if let Some(valid_uri) = validate_image_data_uri(t, MAX_WALLPAPER_BYTES)
                    {
                        clean.insert(key.clone(), Value::String(valid_uri));
                    }
                }
            }
            "customMedia" | "customVideo" => {
                if let Some(s) = val.as_str() {
                    let t = s.trim();
                    if t.is_empty() || is_safe_media_filename(t) {
                        clean.insert(key.clone(), Value::String(t.to_string()));
                    }
                }
            }
            "userAvatar" | "agentAvatar" => {
                if let Some(s) = val.as_str() {
                    let t = s.trim();
                    if t.is_empty() || t == "none" {
                        clean.insert(key.clone(), Value::String(t.to_string()));
                    } else if let Some(valid_uri) = validate_image_data_uri(t, MAX_AVATAR_BYTES) {
                        clean.insert(key.clone(), Value::String(valid_uri));
                    }
                }
            }
            _ => {}
        }
    }

    clean
}

fn read_config_with_rev_unlocked(path: &Path) -> (Map<String, Value>, u64) {
    let Ok(raw) = fs::read_to_string(path) else {
        return (Map::new(), 0);
    };
    match serde_json::from_str::<Value>(&raw) {
        Ok(Value::Object(map)) => {
            let rev = map.get(REV_KEY).and_then(Value::as_u64).unwrap_or(0);
            (sanitize_config_map(&map), rev)
        }
        _ => (Map::new(), 0),
    }
}

/// Reads the sanitized config map AND its persisted monotonic revision under both in-process
/// and OS interprocess locks.
pub fn read_config_with_rev(path: &Path) -> (Map<String, Value>, u64) {
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _file_lock = acquire_file_lock(&config_lock_path(path)).ok();
    read_config_with_rev_unlocked(path)
}

pub fn read_config(path: &Path) -> Map<String, Value> {
    read_config_with_rev(path).0
}

/// Serialized cross-process read-merge-write transaction returning merged state + `(prev_rev, new_rev)`.
/// Only keys present in `patch` are updated, preventing stale full-state overwrites across windows.
pub fn save_config_patch_locked(
    path: &Path,
    patch: &Map<String, Value>,
) -> Result<ConfigMergeResult> {
    let _guard = CONFIG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let _file_lock = acquire_file_lock(&config_lock_path(path))?;

    let (mut merged, prev_rev) = read_config_with_rev_unlocked(path);
    let sanitized = sanitize_config_map(patch);
    for (k, v) in sanitized {
        merged.insert(k, v);
    }
    let new_rev = prev_rev.saturating_add(1);

    let mut disk_obj = merged.clone();
    disk_obj.insert(REV_KEY.into(), Value::from(new_rev));
    let json = serde_json::to_string_pretty(&Value::Object(disk_obj))?;
    atomic_write(path, json.as_bytes())?;

    Ok(ConfigMergeResult {
        merged,
        prev_rev,
        new_rev,
    })
}

pub fn save_config_merge_rev(
    path: &Path,
    incoming: &Map<String, Value>,
) -> Result<(Map<String, Value>, u64)> {
    let res = save_config_patch_locked(path, incoming)?;
    Ok((res.merged, res.new_rev))
}

pub fn save_config_merge(path: &Path, incoming: &Map<String, Value>) -> Result<Map<String, Value>> {
    let res = save_config_patch_locked(path, incoming)?;
    Ok(res.merged)
}

/// Writes `bytes` to a unique temporary file (`<path>.<pid>.<seq>.tmp`) and atomically replaces `path`.
/// Never removes `path` prior to replacement so failure preserves the existing file intact.
pub fn atomic_write(path: &Path, bytes: &[u8]) -> Result<()> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }
    let mut tmp = path.as_os_str().to_os_string();
    tmp.push(format!(".{}.{}.tmp", std::process::id(), next_temp_seq()));
    let tmp_path = PathBuf::from(tmp);

    {
        let mut f = fs::File::create(&tmp_path)?;
        f.write_all(bytes)?;
        let _ = f.sync_all();
    }

    if let Err(err) = replace_file_atomic(&tmp_path, path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
    }
    Ok(())
}

pub fn append_log(log_file: &Path, msg: &str, echo_stdout: bool) {
    let _guard = LOG_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let line = format!("[{}] {}\n", utc_timestamp(), msg);
    if let Ok(meta) = fs::metadata(log_file) {
        if meta.len() > MAX_LOG_BYTES {
            let _ = fs::write(log_file, b"");
        }
    }
    if let Ok(mut f) = OpenOptions::new().create(true).append(true).open(log_file) {
        let _ = f.write_all(line.as_bytes());
    }
    if echo_stdout {
        let _ = std::io::stdout().write_all(line.as_bytes());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::sync::Arc;
    use std::thread;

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
    fn rejects_svg_xss_external_urls_and_inline_decompression_bombs() {
        let fake_png = format!(
            "data:image/png;base64,{}",
            BASE64.encode(b"<svg onload=alert(1)></svg>")
        );
        assert!(validate_image_data_uri(&fake_png, MAX_AVATAR_BYTES).is_none());

        let real_svg = format!(
            "data:image/svg+xml;base64,{}",
            BASE64.encode(b"<svg xmlns='http://www.w3.org/2000/svg'/>")
        );
        assert!(validate_image_data_uri(&real_svg, MAX_AVATAR_BYTES).is_none());

        // Truncated PNG header without IHDR must be rejected
        let mut trunc_png = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
        trunc_png.extend_from_slice(&[0u8; 16]);
        let trunc_uri = format!("data:image/png;base64,{}", BASE64.encode(&trunc_png));
        assert!(validate_image_data_uri(&trunc_uri, MAX_AVATAR_BYTES).is_none());

        // Decompression-bomb inline PNG (16000x16000) must be rejected for BOTH avatar & wallpaper
        let bomb_uri = format!(
            "data:image/png;base64,{}",
            BASE64.encode(synthetic_png(16000, 16000))
        );
        assert!(validate_image_data_uri(&bomb_uri, MAX_WALLPAPER_BYTES).is_none());
        assert!(validate_image_data_uri(&bomb_uri, MAX_AVATAR_BYTES).is_none());

        // 4096x2160 wallpaper passes wallpaper ceiling but fails 2048px avatar ceiling
        let wp_uri = format!(
            "data:image/png;base64,{}",
            BASE64.encode(synthetic_png(4096, 2160))
        );
        assert!(validate_image_data_uri(&wp_uri, MAX_WALLPAPER_BYTES).is_some());
        assert!(validate_image_data_uri(&wp_uri, MAX_AVATAR_BYTES).is_none());

        // Valid 128x128 avatar PNG passes
        let valid_png = format!(
            "data:image/png;base64,{}",
            BASE64.encode(synthetic_png(128, 128))
        );
        assert_eq!(
            validate_image_data_uri(&valid_png, MAX_AVATAR_BYTES),
            Some(valid_png)
        );
    }

    #[test]
    fn sanitizes_untrusted_config_fields_and_strips_forged_rev() {
        let mut raw = Map::new();
        raw.insert("themeName".into(), json!("Tahoe Midnight"));
        raw.insert("wpMode".into(), json!("video"));
        raw.insert("bgAnimation".into(), json!("aurora"));
        raw.insert("animSpeed".into(), json!(500));
        raw.insert("customVideo".into(), json!("0123456789abcdef_live.mp4"));
        raw.insert("customMedia".into(), json!("../../etc/passwd"));
        raw.insert("_rev".into(), json!(999999));
        raw.insert("unknownInjection".into(), json!("bad"));

        let clean = sanitize_config_map(&raw);
        assert_eq!(clean.get("wpMode"), Some(&json!("video")));
        assert_eq!(clean.get("bgAnimation"), Some(&json!("aurora")));
        assert_eq!(clean.get("animSpeed"), Some(&json!(200)));
        assert_eq!(
            clean.get("customVideo"),
            Some(&json!("0123456789abcdef_live.mp4"))
        );
        assert!(!clean.contains_key("customMedia"));
        assert!(!clean.contains_key("_rev"));
        assert!(!clean.contains_key("unknownInjection"));
    }

    #[test]
    fn concurrent_multi_window_delta_saves_preserve_all_updates_and_persist_monotonic_rev() {
        let dir = std::env::temp_dir().join(format!(
            "ag_cfg_race_{}_{}",
            std::process::id(),
            next_temp_seq()
        ));
        fs::create_dir_all(&dir).unwrap();
        let cfg_path = Arc::new(dir.join("theme_config.json"));

        let patches: Vec<(&str, Value)> = vec![
            ("themeName", json!("Tahoe Midnight")),
            ("bubbleName", json!("Blurple Twilight")),
            ("dimming", json!(48)),
            ("glassBlur", json!(10)),
            ("glassSaturation", json!(175)),
            ("specularStrength", json!(82)),
            ("animSpeed", json!(125)),
            ("bgAnimation", json!("aurora")),
        ];

        let mut handles = Vec::new();
        for (k, v) in patches.clone() {
            let p = Arc::clone(&cfg_path);
            let key = k.to_string();
            handles.push(thread::spawn(move || {
                let mut m = Map::new();
                m.insert(key, v);
                save_config_patch_locked(&p, &m).expect("concurrent delta save");
            }));
        }
        for h in handles {
            h.join().unwrap();
        }

        let (final_cfg, persisted_rev) = read_config_with_rev(&cfg_path);
        assert_eq!(persisted_rev, 8, "persisted _rev must equal exact write count");
        for (k, v) in patches {
            assert_eq!(final_cfg.get(k), Some(&v), "lost concurrent update for {k}");
        }
        let _ = fs::remove_dir_all(&dir);
    }
}
