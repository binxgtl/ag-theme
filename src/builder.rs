//! Self-contained, security-validated Payload Compiler.
//! Compiles themes/themes.json + engine/core.js + engine/studio.js -> dist/theme_payload.js
//! with zero local HTTP server, zero CSP bypass, and strict raster/CSS validation.

use crate::config::{
    atomic_write, detect_raster_mime, is_safe_name, validate_image_data_uri, MAX_AVATAR_BYTES,
    MAX_WALLPAPER_BYTES,
};
use crate::{safe_js_json, Result};
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{Map, Value};
use std::fs;
use std::path::{Component, Path, PathBuf};
use std::time::Instant;

const THEMES_PLACEHOLDER: &str = "/*__THEMES_PLACEHOLDER__*/{}";
const STUDIO_PLACEHOLDER: &str = "/*__STUDIO_MODULE_PLACEHOLDER__*/";
const RASTER_ASSET_KEYS: &[&str] = &["wallpaper", "userAvatar", "agentAvatar"];
const CSS_STRING_KEYS: &[&str] = &[
    "primary",
    "secondary",
    "glow",
    "secondaryGlow",
    "rimTop",
    "rimBottom",
    "bg",
    "frameBg",
    "textColor",
    "borderColor",
    "innerBorder",
    "overlayRgb",
    "bgPosition",
    "pureBg",
    "sidebarBg",
    "sidebarHoverBg",
    "headerBg",
    "headerBorder",
    "aiCardBg",
    "aiCardBorder",
    "btnBg",
    "inputGlassBg",
    "inputCardBg",
    "modalBg",
    "modalHeaderBg",
    "cardBg",
    "cardSelectedBg",
    "uiTextColor",
    "uiMutedColor",
    "pillBg",
    "pillHoverBg",
    "pillTextColor",
    "pillBorder",
];

#[derive(Debug, Clone)]
pub struct BuildOptions {
    pub themes_path: PathBuf,
    pub core_js_path: PathBuf,
    pub studio_js_path: PathBuf,
    pub out_path: PathBuf,
}

#[derive(Debug, Clone)]
pub struct BuildReport {
    pub out_path: PathBuf,
    pub size_bytes: usize,
    pub theme_names: Vec<String>,
    pub elapsed_ms: u128,
}

#[derive(Debug, Clone)]
pub struct ThemeSummary {
    pub name: String,
    pub concept: String,
    pub is_light: bool,
    pub has_wallpaper: bool,
    pub has_mesh: bool,
}

/// Safely trims blank lines and full-line `//` comments without corrupting JS strings or regexes.
pub fn compact_js_lines(src: &str) -> String {
    let mut out = String::with_capacity(src.len());
    for line in src.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        if trimmed == "//" || trimmed.starts_with("// ") || trimmed.starts_with("//=") || trimmed.starts_with("//-") {
            continue;
        }
        out.push_str(trimmed);
        out.push('\n');
    }
    out
}

/// Rejects CSS injection vectors (`;`, `{`, `}`, `url(`, `expression(`, `@import`, comments, HTML tags).
pub fn is_safe_css_token(val: &str) -> bool {
    if val.len() > 1024 {
        return false;
    }
    if val.chars().any(|c| {
        c.is_control() || matches!(c, ';' | '{' | '}' | '<' | '>' | '"' | '\'' | '\\' | '`')
    }) {
        return false;
    }
    let lower = val.to_ascii_lowercase();
    !lower.contains("url(")
        && !lower.contains("expression(")
        && !lower.contains("@import")
        && !lower.contains("javascript:")
        && !lower.contains("/*")
        && !lower.contains("*/")
}

fn resolve_safe_local_asset(themes_dir: &Path, rel: &str) -> Result<PathBuf> {
    let normalized = rel.replace('\\', "/");
    let rel_path = Path::new(&normalized);
    for comp in rel_path.components() {
        if !matches!(comp, Component::Normal(_)) {
            return Err(format!("Disallowed path traversal in asset path: {rel}").into());
        }
    }
    let base_canon = fs::canonicalize(themes_dir)?;
    let target_canon = fs::canonicalize(themes_dir.join(rel_path))
        .map_err(|_| format!("Theme asset not found: {rel}"))?;
    if !target_canon.starts_with(&base_canon) || !target_canon.is_file() {
        return Err(format!("Theme asset escapes themes/ directory: {rel}").into());
    }
    Ok(target_canon)
}

fn resolve_raster_asset(value: &Value, themes_dir: &Path, max_bytes: usize) -> Result<Value> {
    let Some(s) = value.as_str() else {
        return Ok(Value::String(String::new()));
    };
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Ok(Value::String(String::new()));
    }
    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        return Err(format!(
            "External URLs are forbidden in clean offline mode: {trimmed}"
        )
        .into());
    }
    if trimmed.starts_with("data:") {
        let valid = validate_image_data_uri(trimmed, max_bytes).ok_or_else(|| {
            "Inline asset must be a valid WebP/PNG/JPEG base64 data URI within size limits"
        })?;
        return Ok(Value::String(valid));
    }

    let asset_path = resolve_safe_local_asset(themes_dir, trimmed)?;
    let raw = fs::read(&asset_path)?;
    if raw.len() > max_bytes {
        return Err(format!(
            "Asset '{}' ({} bytes) exceeds {} byte limit; compress to 2K WebP first.",
            trimmed,
            raw.len(),
            max_bytes
        )
        .into());
    }
    let mime = detect_raster_mime(&raw).ok_or_else(|| {
        format!(
            "Asset '{trimmed}' failed magic-byte check (only WebP, PNG, and JPEG are allowed)."
        )
    })?;
    Ok(Value::String(format!(
        "data:{mime};base64,{}",
        BASE64.encode(&raw)
    )))
}

fn validate_mesh(mesh_val: &Value) -> Result<Value> {
    let obj = mesh_val
        .as_object()
        .ok_or("Theme 'mesh' field must be an object")?;
    let base = obj
        .get("base")
        .and_then(Value::as_str)
        .filter(|s| is_safe_css_token(s))
        .ok_or("Theme 'mesh.base' must be a safe CSS color")?;
    let stops = obj
        .get("stops")
        .and_then(Value::as_array)
        .ok_or("Theme 'mesh.stops' must be an array")?;

    let mut clean_stops = Vec::with_capacity(stops.len().min(8));
    for stop in stops.iter().take(8) {
        let so = stop
            .as_object()
            .ok_or("Each mesh stop must be an object")?;
        let x = so
            .get("x")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let y = so
            .get("y")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.5)
            .clamp(0.0, 1.0);
        let r = so
            .get("r")
            .and_then(Value::as_f64)
            .filter(|v| v.is_finite())
            .unwrap_or(0.5)
            .clamp(0.1, 1.2);
        let color = so
            .get("color")
            .and_then(Value::as_str)
            .filter(|s| is_safe_css_token(s))
            .ok_or("Each mesh stop must have a safe CSS color")?;
        let mut s_map = Map::new();
        s_map.insert("x".into(), Value::from(x));
        s_map.insert("y".into(), Value::from(y));
        s_map.insert("r".into(), Value::from(r));
        s_map.insert("color".into(), Value::String(color.to_string()));
        clean_stops.push(Value::Object(s_map));
    }

    let mut out = Map::new();
    out.insert("base".into(), Value::String(base.to_string()));
    out.insert("stops".into(), Value::Array(clean_stops));
    Ok(Value::Object(out))
}

pub fn build_payload(opts: &BuildOptions) -> Result<BuildReport> {
    let started = Instant::now();

    if !opts.themes_path.is_file() {
        return Err(format!("themes.json not found: {}", opts.themes_path.display()).into());
    }
    if !opts.core_js_path.is_file() {
        return Err(format!("engine/core.js not found: {}", opts.core_js_path.display()).into());
    }
    if !opts.studio_js_path.is_file() {
        return Err(format!("engine/studio.js not found: {}", opts.studio_js_path.display()).into());
    }

    let themes_text = fs::read_to_string(&opts.themes_path)?;
    let parsed: Value = serde_json::from_str(&themes_text)?;
    let themes_map = parsed
        .as_object()
        .filter(|m| !m.is_empty())
        .ok_or("themes.json must be a non-empty JSON object keyed by theme name.")?;

    let themes_dir = opts.themes_path.parent().unwrap_or_else(|| Path::new("."));
    let mut resolved_themes = Map::with_capacity(themes_map.len());
    let mut theme_names = Vec::with_capacity(themes_map.len());

    for (name, cfg_val) in themes_map {
        if !is_safe_name(name) {
            return Err(format!("Unsafe theme name rejected: '{name}'").into());
        }
        let cfg_obj = cfg_val
            .as_object()
            .ok_or_else(|| format!("Theme '{name}' must be a JSON object."))?;

        let mut clean = Map::new();
        if let Some(concept) = cfg_obj.get("concept").and_then(Value::as_str) {
            clean.insert(
                "concept".into(),
                Value::String(concept.chars().take(120).collect()),
            );
        }
        for bool_key in ["isLight", "clearBackdrop", "unifiedGlass", "sidebarEnhanceText"] {
            if let Some(b) = cfg_obj.get(bool_key).and_then(Value::as_bool) {
                clean.insert(bool_key.into(), Value::Bool(b));
            }
        }
        for css_key in CSS_STRING_KEYS {
            if let Some(v) = cfg_obj.get(*css_key).and_then(Value::as_str) {
                if !is_safe_css_token(v) {
                    return Err(
                        format!("Unsafe CSS value rejected in theme '{name}.{css_key}': {v}")
                            .into(),
                    );
                }
                clean.insert((*css_key).into(), Value::String(v.to_string()));
            }
        }
        if let Some(mesh_val) = cfg_obj.get("mesh") {
            clean.insert("mesh".into(), validate_mesh(mesh_val)?);
        }
        for asset_key in RASTER_ASSET_KEYS {
            if let Some(val) = cfg_obj.get(*asset_key) {
                let limit = if *asset_key == "wallpaper" {
                    MAX_WALLPAPER_BYTES
                } else {
                    MAX_AVATAR_BYTES
                };
                let resolved = resolve_raster_asset(val, themes_dir, limit)?;
                clean.insert((*asset_key).into(), resolved);
            }
        }

        theme_names.push(name.clone());
        resolved_themes.insert(name.clone(), Value::Object(clean));
    }

    let core_src = fs::read_to_string(&opts.core_js_path)?;
    if core_src.matches(THEMES_PLACEHOLDER).count() != 1 {
        return Err(format!(
            "Expected exactly 1 '{THEMES_PLACEHOLDER}' placeholder in {}",
            opts.core_js_path.display()
        )
        .into());
    }
    if core_src.matches(STUDIO_PLACEHOLDER).count() != 1 {
        return Err(format!(
            "Expected exactly 1 '{STUDIO_PLACEHOLDER}' placeholder in {}",
            opts.core_js_path.display()
        )
        .into());
    }

    let studio_src = fs::read_to_string(&opts.studio_js_path)?;
    let studio_compact = compact_js_lines(&studio_src);
    let themes_json = safe_js_json(&Value::Object(resolved_themes))?;

    let core_compact = compact_js_lines(&core_src);
    let compiled = core_compact
        .replacen(THEMES_PLACEHOLDER, &themes_json, 1)
        .replacen(STUDIO_PLACEHOLDER, &studio_compact, 1);

    let size_bytes = compiled.len();
    atomic_write(&opts.out_path, compiled.as_bytes())?;

    Ok(BuildReport {
        out_path: opts.out_path.clone(),
        size_bytes,
        theme_names,
        elapsed_ms: started.elapsed().as_millis(),
    })
}

pub fn list_themes(themes_path: &Path) -> Result<Vec<ThemeSummary>> {
    let text = fs::read_to_string(themes_path)?;
    let parsed: Value = serde_json::from_str(&text)?;
    let map = parsed
        .as_object()
        .ok_or("themes.json must be a JSON object.")?;
    let mut out = Vec::with_capacity(map.len());
    for (name, val) in map {
        let obj = val.as_object();
        let concept = obj
            .and_then(|o| o.get("concept"))
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let is_light = obj
            .and_then(|o| o.get("isLight"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let has_wallpaper = obj
            .and_then(|o| o.get("wallpaper"))
            .and_then(Value::as_str)
            .map(|s| !s.trim().is_empty())
            .unwrap_or(false);
        let has_mesh = obj.and_then(|o| o.get("mesh")).is_some();
        out.push(ThemeSummary {
            name: name.clone(),
            concept,
            is_light,
            has_wallpaper,
            has_mesh,
        });
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_css_injection_tokens() {
        assert!(is_safe_css_token("rgba(56, 189, 248, 0.24)"));
        assert!(is_safe_css_token(
            "linear-gradient(148deg, rgba(16, 28, 52, 0.72) 0%, #070c1a 100%)"
        ));
        assert!(!is_safe_css_token("red; body { display: none }"));
        assert!(!is_safe_css_token("url(https://evil.example/x.png)"));
        assert!(!is_safe_css_token("expression(alert(1))"));
        assert!(!is_safe_css_token("@import 'evil.css'"));
    }

    #[test]
    fn compiled_payload_contains_turbo_v2_rewriter_and_clean_js_syntax() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR"));
        let out_path = std::env::temp_dir().join(format!(
            "ag_payload_turbo_v2_{}.js",
            std::process::id()
        ));
        let report = build_payload(&BuildOptions {
            themes_path: root.join("themes").join("themes.json"),
            core_js_path: root.join("engine").join("core.js"),
            studio_js_path: root.join("engine").join("studio.js"),
            out_path: out_path.clone(),
        })
        .expect("payload build should succeed");
        let js = fs::read_to_string(&out_path).unwrap();
        let _ = fs::remove_file(&out_path);

        assert!(report.size_bytes > 50_000);
        assert!(js.contains("syncTurboCssRewrites"));
        assert!(js.contains("teardownTurboCssRewrites"));
        assert!(js.contains("syncTurboMdTableCells"));
        assert!(js.contains("data-ag-md-col"));
        assert!(js.contains("syncTurboNativeScrollbars"));
        assert!(js.contains("syncTurboAnimations"));
        assert!(js.contains("data-ag-offscreen"));
        assert!(js.contains("replaceRuleSafe"));
        assert!(!js.contains("/*__THEMES_PLACEHOLDER__*/"));
        assert!(!js.contains("/*__STUDIO_MODULE_PLACEHOLDER__*/"));
    }
}
