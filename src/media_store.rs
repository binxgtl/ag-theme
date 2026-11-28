//! Security-hardened local media store for images, animated GIF/WebP, and MP4/WebM videos.
//! - Zero HTTP listening sockets: media is served strictly via same-origin CDP `Fetch.fulfillRequest`
//!   (`*/__ag_theme_media__/*`) so Antigravity's native CSP remains 100% intact.
//! - Strict binary magic-byte verification (WebP, PNG, JPEG, GIF, MP4, WebM); rejects SVG/HTML/JS/EXE.
//! - Streaming 64 KiB FNV-1a content deduplication and RFC 9110 Range slicing (2 MiB chunk cap).

use crate::config::{read_config, save_config_merge};
use crate::paths::AppPaths;
use crate::Result;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::{Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const MAX_IMAGE_MEDIA_BYTES: u64 = 15 * 1024 * 1024;
pub const MAX_VIDEO_MEDIA_BYTES: u64 = 100 * 1024 * 1024;
const STREAM_BUF_BYTES: usize = 64 * 1024;
/// Caps each HTTP 206 Range response served over CDP WebSocket to 2 MiB for low-latency seeking.
pub const CDP_RANGE_CHUNK_CAP: u64 = 2 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MediaFormat {
    pub kind: &'static str, // "image" | "video"
    pub mime: &'static str,
    pub ext: &'static str,
    pub animated: bool,
}

#[derive(Debug, Clone)]
pub struct MediaSliceResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body_b64: String,
}

/// Strictly inspects binary file magic bytes (never trusts extensions).
/// Supports WebP (static & animated), PNG, JPEG, GIF87a/89a, MP4 (`ftyp`), and WebM (EBML).
pub fn detect_media_format(header: &[u8]) -> Option<MediaFormat> {
    // WebP: RIFF <size> WEBP
    if header.len() >= 12 && &header[0..4] == b"RIFF" && &header[8..12] == b"WEBP" {
        let is_anim = header.windows(4).any(|w| w == b"ANIM")
            || (header.len() >= 21 && &header[12..16] == b"VP8X" && (header[20] & 0x02) != 0);
        return Some(MediaFormat {
            kind: "image",
            mime: "image/webp",
            ext: "webp",
            animated: is_anim,
        });
    }
    // PNG
    if header.len() >= 8 && &header[0..8] == b"\x89PNG\r\n\x1a\n" {
        return Some(MediaFormat {
            kind: "image",
            mime: "image/png",
            ext: "png",
            animated: false,
        });
    }
    // JPEG
    if header.len() >= 3 && header[0] == 0xFF && header[1] == 0xD8 && header[2] == 0xFF {
        return Some(MediaFormat {
            kind: "image",
            mime: "image/jpeg",
            ext: "jpg",
            animated: false,
        });
    }
    // GIF87a / GIF89a
    if header.len() >= 6 && (&header[0..6] == b"GIF87a" || &header[0..6] == b"GIF89a") {
        return Some(MediaFormat {
            kind: "image",
            mime: "image/gif",
            ext: "gif",
            animated: true,
        });
    }
    // ISO BMFF / MP4 / M4V / MOV (`....ftyp<brand>`)
    if header.len() >= 12
        && &header[4..8] == b"ftyp"
        && header[8..12].iter().all(|&b| (0x20..=0x7E).contains(&b))
    {
        return Some(MediaFormat {
            kind: "video",
            mime: "video/mp4",
            ext: "mp4",
            animated: true,
        });
    }
    // WebM / Matroska EBML header
    if header.len() >= 4 && header[0..4] == [0x1A, 0x45, 0xDF, 0xA3] {
        return Some(MediaFormat {
            kind: "video",
            mime: "video/webm",
            ext: "webm",
            animated: true,
        });
    }
    None
}

pub fn is_safe_media_filename(name: &str) -> bool {
    if name.is_empty() || name.len() > 140 {
        return false;
    }
    let p = Path::new(name);
    let mut count = 0usize;
    for comp in p.components() {
        match comp {
            Component::Normal(_) => count += 1,
            _ => return false,
        }
    }
    if count != 1 {
        return false;
    }
    !name.starts_with('.')
        && !name.contains('/')
        && !name.contains('\\')
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

fn sanitize_stem(raw_name: &str) -> String {
    let stem = Path::new(raw_name)
        .file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("media");
    let cleaned: String = stem
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '_' | '-') {
                c
            } else {
                '_'
            }
        })
        .collect();
    let trimmed = cleaned.trim_matches(|c| c == '_' || c == '-');
    if trimmed.is_empty() {
        "media".to_string()
    } else {
        trimmed.chars().take(44).collect()
    }
}

fn display_name_from_stored(file_name: &str) -> String {
    if let Some((prefix, rest)) = file_name.split_once('_') {
        if prefix.len() == 16 && prefix.bytes().all(|b| b.is_ascii_hexdigit()) && !rest.is_empty() {
            return rest.to_string();
        }
    }
    file_name.to_string()
}

fn fnv1a_update(mut hash: u64, chunk: &[u8]) -> u64 {
    const PRIME: u64 = 0x0000_0100_0000_01B3;
    for &b in chunk {
        hash ^= u64::from(b);
        hash = hash.wrapping_mul(PRIME);
    }
    hash
}

fn resolve_safe_media_path(media_dir: &Path, file_name: &str) -> Option<PathBuf> {
    if !is_safe_media_filename(file_name) || !media_dir.is_dir() {
        return None;
    }
    let base_canon = fs::canonicalize(media_dir).ok()?;
    let target_canon = fs::canonicalize(media_dir.join(file_name)).ok()?;
    if target_canon.starts_with(&base_canon) && target_canon.is_file() {
        Some(target_canon)
    } else {
        None
    }
}

fn inspect_file_format(path: &Path) -> Option<MediaFormat> {
    let mut f = File::open(path).ok()?;
    let mut hdr = [0u8; 64];
    let n = f.read(&mut hdr).ok()?;
    detect_media_format(&hdr[..n])
}

/// Streams a local file from disk into `themes/media/` with magic-byte validation & hash deduplication.
pub fn import_media_file(
    paths: &AppPaths,
    src_path: &Path,
    expected_kind: Option<&str>,
) -> Result<Value> {
    if !src_path.is_file() {
        return Err(format!("Media file not found: {}", src_path.display()).into());
    }
    let meta = fs::metadata(src_path)?;
    let size = meta.len();
    if size == 0 {
        return Err("Media file is empty".into());
    }

    let mut src = File::open(src_path)?;
    let mut hdr = [0u8; 64];
    let hdr_n = src.read(&mut hdr)?;
    let fmt = detect_media_format(&hdr[..hdr_n]).ok_or(
        "Unsupported or unsafe media file (failed magic-byte check; allowed: WebP, PNG, JPEG, GIF, MP4, WebM).",
    )?;

    if let Some(exp) = expected_kind {
        if !exp.is_empty() && fmt.kind != exp {
            return Err(format!(
                "Selected file is {} ({}), expected {}.",
                fmt.kind, fmt.mime, exp
            )
            .into());
        }
    }

    let max_bytes = if fmt.kind == "video" {
        MAX_VIDEO_MEDIA_BYTES
    } else {
        MAX_IMAGE_MEDIA_BYTES
    };
    if size > max_bytes {
        return Err(format!(
            "Media file exceeds {} MiB limit.",
            max_bytes / (1024 * 1024)
        )
        .into());
    }

    fs::create_dir_all(&paths.media_dir)?;
    let tmp_path = paths
        .media_dir
        .join(format!(".import_{}.tmp", std::process::id()));

    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut total_written: u64 = 0;
    {
        let mut dst = File::create(&tmp_path)?;
        dst.write_all(&hdr[..hdr_n])?;
        hash = fnv1a_update(hash, &hdr[..hdr_n]);
        total_written += hdr_n as u64;

        let mut buf = vec![0u8; STREAM_BUF_BYTES];
        loop {
            let n = src.read(&mut buf)?;
            if n == 0 {
                break;
            }
            total_written += n as u64;
            if total_written > max_bytes {
                drop(dst);
                let _ = fs::remove_file(&tmp_path);
                return Err("Media file exceeded size limit while reading".into());
            }
            dst.write_all(&buf[..n])?;
            hash = fnv1a_update(hash, &buf[..n]);
        }
        let _ = dst.sync_all();
    }

    let hash_hex = format!("{hash:016x}");
    let prefix = format!("{hash_hex}_");

    // Deduplicate: reuse existing file if same 64-bit content hash & identical byte length.
    if let Ok(entries) = fs::read_dir(&paths.media_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_file() {
                continue;
            }
            let existing_name = entry.file_name().to_string_lossy().into_owned();
            if existing_name.starts_with(&prefix) {
                if let Ok(em) = entry.metadata() {
                    if em.len() == total_written {
                        let _ = fs::remove_file(&tmp_path);
                        return Ok(json!({
                            "ok": true,
                            "duplicate": true,
                            "fileName": existing_name,
                            "name": display_name_from_stored(&existing_name),
                            "kind": fmt.kind,
                            "mime": fmt.mime,
                            "animated": fmt.animated,
                            "size": total_written,
                        }));
                    }
                }
            }
        }
    }

    let raw_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media");
    let final_name = format!("{hash_hex}_{}.{}", sanitize_stem(raw_name), fmt.ext);
    let dest_path = paths.media_dir.join(&final_name);

    if fs::rename(&tmp_path, &dest_path).is_err() {
        let _ = fs::remove_file(&dest_path);
        if let Err(err) = fs::rename(&tmp_path, &dest_path) {
            let _ = fs::remove_file(&tmp_path);
            return Err(err.into());
        }
    }

    Ok(json!({
        "ok": true,
        "duplicate": false,
        "fileName": final_name,
        "name": display_name_from_stored(&final_name),
        "kind": fmt.kind,
        "mime": fmt.mime,
        "animated": fmt.animated,
        "size": total_written,
    }))
}

pub fn list_media(paths: &AppPaths) -> Value {
    let mut images: Vec<(u64, Value)> = Vec::new();
    let mut videos: Vec<(u64, Value)> = Vec::new();

    if let Ok(entries) = fs::read_dir(&paths.media_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_file() {
                continue;
            }
            let file_name = entry.file_name().to_string_lossy().into_owned();
            if !is_safe_media_filename(&file_name) {
                continue;
            }
            let full_path = entry.path();
            let Some(fmt) = inspect_file_format(&full_path) else {
                continue;
            };
            let Ok(meta) = fs::metadata(&full_path) else {
                continue;
            };
            let mtime = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let item = json!({
                "fileName": file_name,
                "name": display_name_from_stored(&file_name),
                "kind": fmt.kind,
                "mime": fmt.mime,
                "animated": fmt.animated,
                "size": meta.len(),
                "addedAt": mtime,
            });
            if fmt.kind == "video" {
                videos.push((mtime, item));
            } else {
                images.push((mtime, item));
            }
        }
    }

    images.sort_by(|a, b| b.0.cmp(&a.0));
    videos.sort_by(|a, b| b.0.cmp(&a.0));

    json!({
        "images": images.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
        "videos": videos.into_iter().map(|(_, v)| v).collect::<Vec<_>>(),
    })
}

pub fn delete_media(paths: &AppPaths, file_name: &str) -> Result<bool> {
    let Some(resolved) = resolve_safe_media_path(&paths.media_dir, file_name) else {
        return Ok(false);
    };
    fs::remove_file(&resolved)?;

    // Clean stale references in theme_config.json if deleted media was active.
    let cfg = read_config(&paths.config_json);
    let mut patch = Map::new();
    if cfg.get("customMedia").and_then(Value::as_str) == Some(file_name) {
        patch.insert("customMedia".into(), Value::String(String::new()));
    }
    if cfg.get("customVideo").and_then(Value::as_str) == Some(file_name) {
        patch.insert("customVideo".into(), Value::String(String::new()));
    }
    if !patch.is_empty() {
        let _ = save_config_merge(&paths.config_json, &patch);
    }
    Ok(true)
}

/// Prepares a same-origin CDP `Fetch.fulfillRequest` response for `/__ag_theme_media__/<fileName>`.
/// Supports RFC 9110 `Range` requests with automatic end-clamping and 2 MiB chunk capping for `<video>`.
pub fn read_media_cdp_response(
    paths: &AppPaths,
    file_name: &str,
    range_hdr: Option<&str>,
    head_only: bool,
) -> MediaSliceResponse {
    let Some(file_path) = resolve_safe_media_path(&paths.media_dir, file_name) else {
        return MediaSliceResponse {
            status: 404,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body_b64: BASE64.encode(b"Not found"),
        };
    };

    let Some(fmt) = inspect_file_format(&file_path) else {
        return MediaSliceResponse {
            status: 403,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body_b64: BASE64.encode(b"Blocked media type"),
        };
    };

    let Ok(mut file) = File::open(&file_path) else {
        return MediaSliceResponse {
            status: 404,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body_b64: BASE64.encode(b"Not found"),
        };
    };
    let Ok(meta) = file.metadata() else {
        return MediaSliceResponse {
            status: 500,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body_b64: BASE64.encode(b"Metadata error"),
        };
    };
    let total_size = meta.len();
    if total_size == 0 {
        return MediaSliceResponse {
            status: 404,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body_b64: BASE64.encode(b"Empty file"),
        };
    }

    if let Some(range_val) = range_hdr {
        if let Some(spec) = range_val.trim().strip_prefix("bytes=") {
            // Take first range spec if multiple comma-separated ranges are provided.
            let first = spec.split(',').next().unwrap_or("").trim();
            let mut parts = first.splitn(2, '-');
            let start_str = parts.next().unwrap_or("").trim();
            let end_str = parts.next().unwrap_or("").trim();

            let parsed = if start_str.is_empty() {
                // Suffix range: bytes=-N
                end_str.parse::<u64>().ok().and_then(|suffix| {
                    if suffix == 0 {
                        None
                    } else {
                        let s = total_size.saturating_sub(suffix);
                        Some((s, total_size - 1))
                    }
                })
            } else {
                start_str.parse::<u64>().ok().and_then(|s| {
                    if s >= total_size {
                        None
                    } else if end_str.is_empty() {
                        Some((s, total_size - 1))
                    } else {
                        end_str.parse::<u64>().ok().and_then(|e| {
                            if e < s {
                                None
                            } else {
                                // RFC 9110: clamp end to last byte position.
                                Some((s, e.min(total_size - 1)))
                            }
                        })
                    }
                })
            };

            let Some((start, raw_end)) = parsed else {
                return MediaSliceResponse {
                    status: 416,
                    headers: vec![
                        ("Content-Range".into(), format!("bytes */{total_size}")),
                        ("Content-Length".into(), "0".into()),
                    ],
                    body_b64: String::new(),
                };
            };

            let capped_end = raw_end.min(start.saturating_add(CDP_RANGE_CHUNK_CAP - 1));
            let chunk_len = (capped_end - start + 1) as usize;
            let body_b64 = if head_only {
                String::new()
            } else {
                let mut buf = vec![0u8; chunk_len];
                if file.seek(SeekFrom::Start(start)).is_err() || file.read_exact(&mut buf).is_err() {
                    return MediaSliceResponse {
                        status: 500,
                        headers: vec![("Content-Type".into(), "text/plain".into())],
                        body_b64: BASE64.encode(b"Read error"),
                    };
                }
                BASE64.encode(&buf)
            };

            return MediaSliceResponse {
                status: 206,
                headers: vec![
                    ("Content-Type".into(), fmt.mime.into()),
                    ("Accept-Ranges".into(), "bytes".into()),
                    (
                        "Content-Range".into(),
                        format!("bytes {start}-{capped_end}/{total_size}"),
                    ),
                    ("Content-Length".into(), chunk_len.to_string()),
                    ("Cache-Control".into(), "private, max-age=3600".into()),
                ],
                body_b64,
            };
        }
    }

    // Non-range request: serve full image (or first 2 MiB slice as 206 if huge video without Range).
    if total_size > MAX_IMAGE_MEDIA_BYTES {
        let end = (CDP_RANGE_CHUNK_CAP - 1).min(total_size - 1);
        let chunk_len = (end + 1) as usize;
        let body_b64 = if head_only {
            String::new()
        } else {
            let mut buf = vec![0u8; chunk_len];
            if file.read_exact(&mut buf).is_err() {
                return MediaSliceResponse {
                    status: 500,
                    headers: vec![("Content-Type".into(), "text/plain".into())],
                    body_b64: BASE64.encode(b"Read error"),
                };
            }
            BASE64.encode(&buf)
        };
        return MediaSliceResponse {
            status: 206,
            headers: vec![
                ("Content-Type".into(), fmt.mime.into()),
                ("Accept-Ranges".into(), "bytes".into()),
                ("Content-Range".into(), format!("bytes 0-{end}/{total_size}")),
                ("Content-Length".into(), chunk_len.to_string()),
                ("Cache-Control".into(), "private, max-age=3600".into()),
            ],
            body_b64,
        };
    }

    let body_b64 = if head_only {
        String::new()
    } else {
        let mut buf = Vec::with_capacity(total_size as usize);
        if file.read_to_end(&mut buf).is_err() {
            return MediaSliceResponse {
                status: 500,
                headers: vec![("Content-Type".into(), "text/plain".into())],
                body_b64: BASE64.encode(b"Read error"),
            };
        }
        BASE64.encode(&buf)
    };

    MediaSliceResponse {
        status: 200,
        headers: vec![
            ("Content-Type".into(), fmt.mime.into()),
            ("Accept-Ranges".into(), "bytes".into()),
            ("Content-Length".into(), total_size.to_string()),
            ("Cache-Control".into(), "private, max-age=3600".into()),
        ],
        body_b64,
    }
}

/// Opens a native OS file picker so huge MP4/WebM/GIF files import directly on disk (zero browser RAM spike).
#[cfg(windows)]
pub fn open_native_media_picker(kind: &str) -> Result<Option<PathBuf>> {
    use std::process::Command;

    let (title, filter) = if kind == "video" {
        (
            "Select Live Video Wallpaper (MP4 / WebM)",
            "Video Files (*.mp4;*.webm)|*.mp4;*.webm",
        )
    } else {
        (
            "Select Wallpaper or Animated Image (WebP / GIF / PNG / JPEG)",
            "Image & Animation (*.webp;*.gif;*.png;*.jpg;*.jpeg)|*.webp;*.gif;*.png;*.jpg;*.jpeg",
        )
    };

    let ps = format!(
        r#"
Add-Type -AssemblyName System.Windows.Forms
$dlg = New-Object System.Windows.Forms.OpenFileDialog
$dlg.Title = '{title}'
$dlg.Filter = '{filter}'
$dlg.Multiselect = $false
$owner = New-Object System.Windows.Forms.Form
$owner.TopMost = $true
$owner.StartPosition = 'CenterScreen'
$owner.Width = 1
$owner.Height = 1
$owner.Opacity = 0
$owner.ShowInTaskbar = $false
$res = $dlg.ShowDialog($owner)
$owner.Dispose()
if ($res -eq [System.Windows.Forms.DialogResult]::OK) {{
    [Console]::OutputEncoding = [System.Text.Encoding]::UTF8
    Write-Output $dlg.FileName
}}
"#
    );

    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-STA",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps,
        ])
        .output()?;
    if !out.status.success() {
        return Err("Failed opening native file picker".into());
    }
    let picked = String::from_utf8_lossy(&out.stdout).trim().to_string();
    if picked.is_empty() {
        Ok(None)
    } else {
        Ok(Some(PathBuf::from(picked)))
    }
}

#[cfg(not(windows))]
pub fn open_native_media_picker(_kind: &str) -> Result<Option<PathBuf>> {
    Err("Native media picker is implemented for Windows; use 'ag-theme media add <file>' on macOS/Linux.".into())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detects_valid_media_magic_bytes_and_rejects_svg_or_html() {
        assert_eq!(detect_media_format(b"GIF89a\x01\x00").map(|f| (f.mime, f.animated)), Some(("image/gif", true)));
        assert_eq!(detect_media_format(b"\x00\x00\x00\x18ftypisom").map(|f| (f.kind, f.mime)), Some(("video", "video/mp4")));
        assert_eq!(detect_media_format(b"\x1A\x45\xDF\xA3\x9F\x42").map(|f| (f.kind, f.mime)), Some(("video", "video/webm")));
        assert!(detect_media_format(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        assert!(detect_media_format(b"<html><script>alert(1)</script></html>").is_none());
        assert!(is_safe_media_filename("0123456789abcdef_bg.mp4"));
        assert!(!is_safe_media_filename("../secret.mp4"));
        assert!(!is_safe_media_filename(".hidden.mp4"));
    }
}
