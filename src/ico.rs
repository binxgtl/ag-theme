//! Pure-Rust Windows `.ico` encoder (PNG-in-ICO container, native on Windows Vista/10/11)
//! and safe shortcut icon preparation with zero external image crates.

use crate::config::{atomic_write, detect_raster_mime, next_temp_seq};
use crate::Result;
use std::fs;
use std::path::{Path, PathBuf};

pub const MAX_ICON_SOURCE_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_PNG_ICON_BYTES: usize = 2 * 1024 * 1024;

/// Returns `true` if bytes start with a valid Windows ICO header (`00 00 01 00` + count >= 1).
pub fn is_valid_ico(bytes: &[u8]) -> bool {
    if bytes.len() < 22 {
        return false;
    }
    bytes[0] == 0x00
        && bytes[1] == 0x00
        && bytes[2] == 0x01
        && bytes[3] == 0x00
        && u16::from_le_bytes([bytes[4], bytes[5]]) >= 1
}

/// Extracts `(width, height)` from a valid PNG IHDR chunk.
pub fn png_dimensions(bytes: &[u8]) -> Option<(u32, u32)> {
    if bytes.len() < 24 {
        return None;
    }
    if &bytes[0..8] != b"\x89PNG\r\n\x1a\n" || &bytes[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
    let h = u32::from_be_bytes([bytes[20], bytes[21], bytes[22], bytes[23]]);
    if w == 0 || h == 0 {
        return None;
    }
    Some((w, h))
}

/// Wraps a `<= 256x256` PNG buffer into a standard 22-byte header Windows `.ico` container.
pub fn encode_png_to_ico(png_bytes: &[u8]) -> Result<Vec<u8>> {
    if png_bytes.len() > MAX_PNG_ICON_BYTES {
        return Err("PNG icon payload exceeds 2 MiB limit".into());
    }
    let (w, h) = png_dimensions(png_bytes)
        .ok_or("Invalid PNG bytes: missing PNG signature or IHDR header")?;
    if w > 256 || h > 256 {
        return Err(format!("PNG icon dimensions ({w}x{h}) exceed 256x256 maximum").into());
    }

    let b_width = if w == 256 { 0u8 } else { w as u8 };
    let b_height = if h == 256 { 0u8 } else { h as u8 };
    let data_len = u32::try_from(png_bytes.len())
        .map_err(|_| "PNG icon size overflow")?;

    let mut ico = Vec::with_capacity(22 + png_bytes.len());
    // ICONDIR (6 bytes)
    ico.extend_from_slice(&0u16.to_le_bytes()); // idReserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // idType = 1 (ICO)
    ico.extend_from_slice(&1u16.to_le_bytes()); // idCount = 1
    // ICONDIRENTRY (16 bytes)
    ico.push(b_width);
    ico.push(b_height);
    ico.push(0); // bColorCount
    ico.push(0); // bReserved
    ico.extend_from_slice(&1u16.to_le_bytes()); // wPlanes
    ico.extend_from_slice(&32u16.to_le_bytes()); // wBitCount (32-bit RGBA)
    ico.extend_from_slice(&data_len.to_le_bytes()); // dwBytesInRes
    ico.extend_from_slice(&22u32.to_le_bytes()); // dwImageOffset
    // Raw PNG payload
    ico.extend_from_slice(png_bytes);
    Ok(ico)
}

/// Sanitizes a shortcut label into a filesystem-safe icon stem.
pub fn icon_slug(label: &str) -> String {
    let mut slug = String::with_capacity(label.len());
    for ch in label.chars() {
        if ch.is_ascii_alphanumeric() {
            slug.push(ch.to_ascii_lowercase());
        } else if matches!(ch, ' ' | '-' | '_') && !slug.ends_with('_') {
            slug.push('_');
        }
    }
    let trimmed = slug.trim_matches('_');
    if trimmed.is_empty() {
        "custom_shortcut".to_string()
    } else {
        trimmed.chars().take(48).collect()
    }
}

/// Writes validated `<= 256x256` PNG bytes as `<icons_dir>/<slug>.ico`.
pub fn write_png_icon_file(icons_dir: &Path, label: &str, png_bytes: &[u8]) -> Result<PathBuf> {
    let ico_bytes = encode_png_to_ico(png_bytes)?;
    fs::create_dir_all(icons_dir)?;
    let out_path = icons_dir.join(format!("{}.ico", icon_slug(label)));
    atomic_write(&out_path, &ico_bytes)?;
    Ok(out_path)
}

/// Converts a local `.ico`, `.png`, `.jpg`, or `.bmp` file into `<icons_dir>/<slug>.ico`.
pub fn prepare_icon_from_file(icons_dir: &Path, label: &str, src_path: &Path) -> Result<PathBuf> {
    if !src_path.is_file() {
        return Err(format!("Icon file not found: {}", src_path.display()).into());
    }
    let meta = fs::metadata(src_path)?;
    if meta.len() > MAX_ICON_SOURCE_BYTES as u64 {
        return Err("Icon source image exceeds 8 MiB limit".into());
    }
    let raw = fs::read(src_path)?;

    fs::create_dir_all(icons_dir)?;
    let out_path = icons_dir.join(format!("{}.ico", icon_slug(label)));

    if is_valid_ico(&raw) {
        if raw.len() > MAX_PNG_ICON_BYTES {
            return Err("ICO file exceeds 2 MiB limit".into());
        }
        atomic_write(&out_path, &raw)?;
        return Ok(out_path);
    }

    if let Some((w, h)) = png_dimensions(&raw) {
        if w <= 256 && h <= 256 {
            let ico_bytes = encode_png_to_ico(&raw)?;
            atomic_write(&out_path, &ico_bytes)?;
            return Ok(out_path);
        }
    }

    // For larger PNGs or JPEG/BMP on Windows, use built-in .NET System.Drawing to center-crop to 256x256 PNG.
    #[cfg(windows)]
    {
        let mime = detect_raster_mime(&raw);
        let is_bmp = raw.len() >= 2 && &raw[0..2] == b"BM";
        if matches!(mime, Some("image/png" | "image/jpeg")) || is_bmp {
            let tmp_png = icons_dir.join(format!(
                ".icon_conv_{}_{}.png",
                std::process::id(),
                next_temp_seq()
            ));
            let res = convert_image_to_256_png_win(src_path, &tmp_png);
            let png_res = res.and_then(|_| fs::read(&tmp_png).map_err(Into::into));
            let _ = fs::remove_file(&tmp_png);
            let png_bytes = png_res?;
            let ico_bytes = encode_png_to_ico(&png_bytes)?;
            atomic_write(&out_path, &ico_bytes)?;
            return Ok(out_path);
        }
    }

    #[cfg(not(windows))]
    {
        let _ = detect_raster_mime(&raw);
    }

    Err("Unsupported CLI icon format (use .ico, .png, .jpg, or upload WebP directly inside Liquid Glass Studio).".into())
}

#[cfg(windows)]
fn ps_q(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
fn convert_image_to_256_png_win(src: &Path, dst_png: &Path) -> Result<()> {
    use std::process::Command;

    let ps = format!(
        r#"
$ErrorActionPreference = 'Stop'
Add-Type -AssemblyName System.Drawing
$srcImg = [System.Drawing.Image]::FromFile({src_q})
try {{
    $side = [Math]::Min($srcImg.Width, $srcImg.Height)
    $sx = [Math]::Floor(($srcImg.Width - $side) / 2)
    $sy = [Math]::Floor(($srcImg.Height - $side) / 2)
    $bmp = New-Object System.Drawing.Bitmap(256, 256, [System.Drawing.Imaging.PixelFormat]::Format32bppArgb)
    try {{
        $g = [System.Drawing.Graphics]::FromImage($bmp)
        try {{
            $g.InterpolationMode = [System.Drawing.Drawing2D.InterpolationMode]::HighQualityBicubic
            $g.SmoothingMode = [System.Drawing.Drawing2D.SmoothingMode]::HighQuality
            $g.PixelOffsetMode = [System.Drawing.Drawing2D.PixelOffsetMode]::HighQuality
            $dstRect = New-Object System.Drawing.Rectangle(0, 0, 256, 256)
            $srcRect = New-Object System.Drawing.Rectangle([int]$sx, [int]$sy, [int]$side, [int]$side)
            $g.DrawImage($srcImg, $dstRect, $srcRect, [System.Drawing.GraphicsUnit]::Pixel)
        }} finally {{
            $g.Dispose()
        }}
        $bmp.Save({dst_q}, [System.Drawing.Imaging.ImageFormat]::Png)
    }} finally {{
        $bmp.Dispose()
    }}
}} finally {{
    $srcImg.Dispose()
}}
"#,
        src_q = ps_q(&src.to_string_lossy()),
        dst_q = ps_q(&dst_png.to_string_lossy()),
    );

    let out = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps,
        ])
        .output()?;
    if !out.status.success() {
        let stderr = String::from_utf8_lossy(&out.stderr);
        return Err(format!("Failed converting image to 256x256 icon: {}", stderr.trim()).into());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn minimal_png_header(w: u32, h: u32) -> Vec<u8> {
        let mut out = Vec::from(&b"\x89PNG\r\n\x1a\n"[..]);
        out.extend_from_slice(&13u32.to_be_bytes());
        out.extend_from_slice(b"IHDR");
        out.extend_from_slice(&w.to_be_bytes());
        out.extend_from_slice(&h.to_be_bytes());
        out.extend_from_slice(&[8, 6, 0, 0, 0, 0, 0, 0, 0]);
        out
    }

    #[test]
    fn encodes_256px_png_into_valid_ico_and_rejects_oversized_dims() {
        let png256 = minimal_png_header(256, 256);
        let ico = encode_png_to_ico(&png256).expect("encode 256px PNG");
        assert!(is_valid_ico(&ico));
        assert_eq!(ico[6], 0); // 0 represents 256px in ICO header
        assert_eq!(ico[7], 0);
        assert_eq!(u32::from_le_bytes([ico[18], ico[19], ico[20], ico[21]]), 22);
        assert_eq!(&ico[22..], png256.as_slice());

        let png512 = minimal_png_header(512, 512);
        assert!(encode_png_to_ico(&png512).is_err());
        assert!(encode_png_to_ico(b"<svg onload=alert(1)>").is_err());
    }
}
