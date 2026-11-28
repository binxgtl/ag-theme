//! Security-hardened local media store for images, animated GIF/WebP, and MP4/WebM videos.
//! - Zero HTTP listening sockets: media is served strictly via same-origin CDP `Fetch.fulfillRequest`
//!   (`*/__ag_theme_media__/*`) so Antigravity's native CSP remains 100% intact.
//! - Strict binary magic-byte + pure-Rust image dimension verification (guards against decompression bombs;
//!   rejects SVG/HTML/JS/EXE).
//! - Streaming 64 KiB FNV-1a deduplication with byte-for-byte verification, 512 MiB library quota,
//!   unique temp files + atomic replace, and RFC 9110 compliant Range slicing (2 MiB chunk cap).

use crate::config::{next_temp_seq, read_config, save_config_merge};
use crate::paths::AppPaths;
use crate::sys::{acquire_file_lock, replace_file_atomic};
use crate::Result;
use base64::engine::general_purpose::STANDARD as BASE64;
use base64::Engine;
use serde_json::{json, Map, Value};
use std::fs::{self, File};
use std::io::{Cursor, Read, Seek, SeekFrom, Write};
use std::path::{Component, Path, PathBuf};
use std::time::UNIX_EPOCH;

pub const MAX_IMAGE_MEDIA_BYTES: u64 = 15 * 1024 * 1024;
pub const MAX_VIDEO_MEDIA_BYTES: u64 = 100 * 1024 * 1024;
pub const MAX_MEDIA_LIBRARY_BYTES: u64 = 512 * 1024 * 1024;
pub const MAX_IMAGE_DIM: u32 = 8192;
pub const MAX_IMAGE_PIXELS: u64 = 33_554_432; // 32 MP decompression-bomb ceiling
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

/// Unified pure-Rust header parser extracting `(width, height)` for PNG, GIF, WebP, and JPEG
/// from any `Read + Seek` stream (shared by both file-based media import and inline data URIs).
fn inspect_image_dimensions_reader<R: Read + Seek>(r: &mut R, mime: &str) -> Option<(u32, u32)> {
    match mime {
        "image/png" => {
            let mut b = [0u8; 24];
            r.read_exact(&mut b).ok()?;
            if &b[0..8] != b"\x89PNG\r\n\x1a\n" || &b[12..16] != b"IHDR" {
                return None;
            }
            let w = u32::from_be_bytes([b[16], b[17], b[18], b[19]]);
            let h = u32::from_be_bytes([b[20], b[21], b[22], b[23]]);
            (w > 0 && h > 0).then_some((w, h))
        }
        "image/gif" => {
            let mut b = [0u8; 10];
            r.read_exact(&mut b).ok()?;
            if &b[0..6] != b"GIF87a" && &b[0..6] != b"GIF89a" {
                return None;
            }
            let w = u16::from_le_bytes([b[6], b[7]]) as u32;
            let h = u16::from_le_bytes([b[8], b[9]]) as u32;
            (w > 0 && h > 0).then_some((w, h))
        }
        "image/webp" => {
            let mut b = [0u8; 32];
            let n = r.read(&mut b).ok()?;
            if n < 25 || &b[0..4] != b"RIFF" || &b[8..12] != b"WEBP" {
                return None;
            }
            match &b[12..16] {
                b"VP8X" if n >= 30 => {
                    let w = 1 + u32::from_le_bytes([b[24], b[25], b[26], 0]);
                    let h = 1 + u32::from_le_bytes([b[27], b[28], b[29], 0]);
                    (w > 0 && h > 0).then_some((w, h))
                }
                b"VP8 " if n >= 30 && b[23..26] == [0x9D, 0x01, 0x2A] => {
                    let w = (u16::from_le_bytes([b[26], b[27]]) & 0x3FFF) as u32;
                    let h = (u16::from_le_bytes([b[28], b[29]]) & 0x3FFF) as u32;
                    (w > 0 && h > 0).then_some((w, h))
                }
                b"VP8L" if n >= 25 && b[20] == 0x2F => {
                    let bits = u32::from_le_bytes([b[21], b[22], b[23], b[24]]);
                    let w = (bits & 0x3FFF) + 1;
                    let h = ((bits >> 14) & 0x3FFF) + 1;
                    Some((w, h))
                }
                _ => None,
            }
        }
        "image/jpeg" => inspect_jpeg_dimensions(r),
        _ => None,
    }
}

/// Pure-Rust in-memory image dimension parser (shared with `config::validate_image_data_uri`).
pub fn inspect_image_dimensions_bytes(bytes: &[u8], mime: &str) -> Option<(u32, u32)> {
    let mut cursor = Cursor::new(bytes);
    inspect_image_dimensions_reader(&mut cursor, mime)
}

/// Pure-Rust header parser extracting `(width, height)` for PNG, GIF, WebP, and JPEG on disk.
/// Used to reject truncated headers and decompression-bomb dimensions before accepting images.
pub fn inspect_image_dimensions(path: &Path, fmt: MediaFormat) -> Option<(u32, u32)> {
    let mut f = File::open(path).ok()?;
    inspect_image_dimensions_reader(&mut f, fmt.mime)
}

fn inspect_jpeg_dimensions<R: Read + Seek>(f: &mut R) -> Option<(u32, u32)> {
    let mut soi = [0u8; 2];
    f.read_exact(&mut soi).ok()?;
    if soi != [0xFF, 0xD8] {
        return None;
    }

    let mut byte = [0u8; 1];
    for _ in 0..512 {
        // Seek next 0xFF marker prefix
        loop {
            if f.read(&mut byte).ok()? == 0 {
                return None;
            }
            if byte[0] == 0xFF {
                break;
            }
        }
        // Skip any fill 0xFF bytes
        let marker = loop {
            if f.read(&mut byte).ok()? == 0 {
                return None;
            }
            if byte[0] != 0xFF {
                break byte[0];
            }
        };

        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        if matches!(marker, 0x00 | 0x01 | 0xD0..=0xD8) {
            continue;
        }

        let mut len_buf = [0u8; 2];
        f.read_exact(&mut len_buf).ok()?;
        let seg_len = u16::from_be_bytes(len_buf) as u64;
        if seg_len < 2 {
            return None;
        }

        // Start Of Frame markers (baseline, extended, progressive, lossless)
        if matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        ) {
            if seg_len < 7 {
                return None;
            }
            let mut sof = [0u8; 5];
            f.read_exact(&mut sof).ok()?;
            let h = u16::from_be_bytes([sof[1], sof[2]]) as u32;
            let w = u16::from_be_bytes([sof[3], sof[4]]) as u32;
            return (w > 0 && h > 0).then_some((w, h));
        }

        f.seek(SeekFrom::Current((seg_len - 2) as i64)).ok()?;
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

fn files_identical(a: &Path, b: &Path) -> bool {
    let (Ok(mut fa), Ok(mut fb)) = (File::open(a), File::open(b)) else {
        return false;
    };
    let mut ba = vec![0u8; STREAM_BUF_BYTES];
    let mut bb = vec![0u8; STREAM_BUF_BYTES];
    loop {
        let Ok(na) = fa.read(&mut ba) else {
            return false;
        };
        let Ok(nb) = fb.read(&mut bb) else {
            return false;
        };
        if na != nb || ba[..na] != bb[..nb] {
            return false;
        }
        if na == 0 {
            return true;
        }
    }
}

pub fn library_total_bytes(media_dir: &Path) -> u64 {
    let mut sum = 0u64;
    if let Ok(entries) = fs::read_dir(media_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_file() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if !is_safe_media_filename(&name) {
                continue;
            }
            if let Ok(m) = entry.metadata() {
                sum = sum.saturating_add(m.len());
            }
        }
    }
    sum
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

/// Streams a local file from disk into `themes/media/` with magic-byte + dimension validation,
/// total library quota enforcement, byte-verified deduplication, and atomic commit.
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

    if fmt.kind == "image" {
        let Some((w, h)) = inspect_image_dimensions(src_path, fmt) else {
            return Err("Image header is malformed or truncated (failed dimension check).".into());
        };
        let pixels = u64::from(w).saturating_mul(u64::from(h));
        if w > MAX_IMAGE_DIM || h > MAX_IMAGE_DIM || pixels > MAX_IMAGE_PIXELS {
            return Err(format!(
                "Image dimensions ({w}x{h}) exceed safety ceiling ({MAX_IMAGE_DIM}px max edge, 32 MP max)."
            )
            .into());
        }
    }

    fs::create_dir_all(&paths.media_dir)?;
    let tmp_path = paths.media_dir.join(format!(
        ".import_{}_{}.tmp",
        std::process::id(),
        next_temp_seq()
    ));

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

    // Serialize deduplication, library quota check, and atomic commit across CLI & daemon processes.
    let _media_lock = match acquire_file_lock(&paths.media_dir.join(".media.lock")) {
        Ok(g) => g,
        Err(e) => {
            let _ = fs::remove_file(&tmp_path);
            return Err(e);
        }
    };

    // Deduplicate: reuse existing file only after confirming hash prefix, length, AND exact bytes.
    if let Ok(entries) = fs::read_dir(&paths.media_dir) {
        for entry in entries.flatten() {
            let Ok(ft) = entry.file_type() else { continue };
            if !ft.is_file() {
                continue;
            }
            let existing_name = entry.file_name().to_string_lossy().into_owned();
            if existing_name.starts_with(&prefix) {
                if let Ok(em) = entry.metadata() {
                    if em.len() == total_written && files_identical(&tmp_path, &entry.path()) {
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

    let current_bytes = library_total_bytes(&paths.media_dir);
    if current_bytes.saturating_add(total_written) > MAX_MEDIA_LIBRARY_BYTES {
        let _ = fs::remove_file(&tmp_path);
        return Err(format!(
            "Media library quota exceeded ({} MiB max). Delete unused media before importing.",
            MAX_MEDIA_LIBRARY_BYTES / (1024 * 1024)
        )
        .into());
    }

    let raw_name = src_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("media");
    let stem = sanitize_stem(raw_name);
    let mut final_name = format!("{hash_hex}_{stem}.{}", fmt.ext);
    let mut dest_path = paths.media_dir.join(&final_name);
    if dest_path.exists() {
        final_name = format!("{hash_hex}_{}_{stem}.{}", next_temp_seq(), fmt.ext);
        dest_path = paths.media_dir.join(&final_name);
    }

    if let Err(err) = replace_file_atomic(&tmp_path, &dest_path) {
        let _ = fs::remove_file(&tmp_path);
        return Err(err);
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
    {
        let _media_lock = if paths.media_dir.is_dir() {
            Some(acquire_file_lock(&paths.media_dir.join(".media.lock"))?)
        } else {
            None
        };
        let Some(resolved) = resolve_safe_media_path(&paths.media_dir, file_name) else {
            return Ok(false);
        };
        fs::remove_file(&resolved)?;
    }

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
/// Strictly RFC 9110 compliant:
/// - `Range: bytes=...` -> `206 Partial Content` (2 MiB chunk cap, end-clamped) or `416`.
/// - Non-range `HEAD` -> `200 OK` with `Accept-Ranges: bytes` & `Content-Length` (for any file size).
/// - Non-range `GET` `<= 15 MiB` -> `200 OK` with full body.
/// - Non-range `GET` `> 15 MiB` -> `413 Content Too Large` with `Accept-Ranges: bytes` (never bogus `206`).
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
            let first = spec.split(',').next().unwrap_or("").trim();
            let mut parts = first.splitn(2, '-');
            let start_str = parts.next().unwrap_or("").trim();
            let end_str = parts.next().unwrap_or("").trim();

            let parsed = if start_str.is_empty() {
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
                let encoded = BASE64.encode(&buf);
                drop(buf);
                encoded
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

    if head_only {
        return MediaSliceResponse {
            status: 200,
            headers: vec![
                ("Content-Type".into(), fmt.mime.into()),
                ("Accept-Ranges".into(), "bytes".into()),
                ("Content-Length".into(), total_size.to_string()),
                ("Cache-Control".into(), "private, max-age=3600".into()),
            ],
            body_b64: String::new(),
        };
    }

    // RFC 9110: never emit 206 Partial Content for a non-Range GET.
    // Files larger than MAX_IMAGE_MEDIA_BYTES must be requested with `Range: bytes=...` (standard for <video>).
    if total_size > MAX_IMAGE_MEDIA_BYTES {
        let msg = b"Media exceeds single-response limit; use HTTP Range requests.";
        return MediaSliceResponse {
            status: 413,
            headers: vec![
                ("Content-Type".into(), "text/plain".into()),
                ("Accept-Ranges".into(), "bytes".into()),
                ("Content-Length".into(), msg.len().to_string()),
            ],
            body_b64: BASE64.encode(msg),
        };
    }

    let body_b64 = {
        let mut buf = Vec::with_capacity(total_size as usize);
        if file.read_to_end(&mut buf).is_err() {
            return MediaSliceResponse {
                status: 500,
                headers: vec![("Content-Type".into(), "text/plain".into())],
                body_b64: BASE64.encode(b"Read error"),
            };
        }
        let encoded = BASE64.encode(&buf);
        drop(buf);
        encoded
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
        assert_eq!(
            detect_media_format(b"GIF89a\x01\x00").map(|f| (f.mime, f.animated)),
            Some(("image/gif", true))
        );
        assert_eq!(
            detect_media_format(b"\x00\x00\x00\x18ftypisom").map(|f| (f.kind, f.mime)),
            Some(("video", "video/mp4"))
        );
        assert_eq!(
            detect_media_format(b"\x1A\x45\xDF\xA3\x9F\x42").map(|f| (f.kind, f.mime)),
            Some(("video", "video/webm"))
        );
        assert!(detect_media_format(b"<svg xmlns='http://www.w3.org/2000/svg'/>").is_none());
        assert!(detect_media_format(b"<html><script>alert(1)</script></html>").is_none());
        assert!(is_safe_media_filename("0123456789abcdef_bg.mp4"));
        assert!(!is_safe_media_filename("../secret.mp4"));
        assert!(!is_safe_media_filename(".hidden.mp4"));
    }

    #[test]
    fn parses_png_gif_jpeg_and_webp_dimensions_and_blocks_decompression_bombs() {
        let dir = std::env::temp_dir().join(format!(
            "ag_img_dim_{}_{}",
            std::process::id(),
            next_temp_seq()
        ));
        fs::create_dir_all(&dir).unwrap();
        let paths = AppPaths::discover(Some(&dir));

        // 1. Valid 1920x1080 PNG
        let mut png_ok = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
        png_ok.extend_from_slice(&13u32.to_be_bytes());
        png_ok.extend_from_slice(b"IHDR");
        png_ok.extend_from_slice(&1920u32.to_be_bytes());
        png_ok.extend_from_slice(&1080u32.to_be_bytes());
        png_ok.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let ok_path = dir.join("ok.png");
        fs::write(&ok_path, &png_ok).unwrap();
        assert!(import_media_file(&paths, &ok_path, Some("image")).is_ok());

        // 2. Decompression bomb 16000x16000 PNG (only 29 bytes on disk!)
        let mut png_bomb = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
        png_bomb.extend_from_slice(&13u32.to_be_bytes());
        png_bomb.extend_from_slice(b"IHDR");
        png_bomb.extend_from_slice(&16000u32.to_be_bytes());
        png_bomb.extend_from_slice(&16000u32.to_be_bytes());
        png_bomb.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        let bomb_path = dir.join("bomb.png");
        fs::write(&bomb_path, &png_bomb).unwrap();
        assert!(import_media_file(&paths, &bomb_path, Some("image")).is_err());

        // 3. Valid JPEG with APP0 + SOF0 (640x480)
        let mut jpg = vec![0xFF, 0xD8, 0xFF, 0xE0, 0x00, 0x04, 0x00, 0x00];
        jpg.extend_from_slice(&[0xFF, 0xC0, 0x00, 0x0B, 0x08]);
        jpg.extend_from_slice(&480u16.to_be_bytes());
        jpg.extend_from_slice(&640u16.to_be_bytes());
        jpg.extend_from_slice(&[1, 1, 0x11, 0, 0xFF, 0xD9]);
        let jpg_path = dir.join("ok.jpg");
        fs::write(&jpg_path, &jpg).unwrap();
        let fmt = detect_media_format(&jpg).unwrap();
        assert_eq!(inspect_image_dimensions(&jpg_path, fmt), Some((640, 480)));

        // 4. Valid WebP VP8X (1280x720)
        let mut webp = Vec::from(&b"RIFF\x20\x00\x00\x00WEBPVP8X\x0a\x00\x00\x00\x02\x00\x00\x00"[..]);
        let w_m1: u32 = 1280 - 1;
        let h_m1: u32 = 720 - 1;
        webp.extend_from_slice(&w_m1.to_le_bytes()[0..3]);
        webp.extend_from_slice(&h_m1.to_le_bytes()[0..3]);
        let webp_path = dir.join("ok.webp");
        fs::write(&webp_path, &webp).unwrap();
        let wfmt = detect_media_format(&webp).unwrap();
        assert_eq!(inspect_image_dimensions(&webp_path, wfmt), Some((1280, 720)));

        let _ = fs::remove_dir_all(&dir);
    }
}
