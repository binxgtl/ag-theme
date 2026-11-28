//! Cross-platform installer, custom-name/custom-icon shortcut creator, and manifest-tracked uninstaller.
//! Security rule: NEVER modifies any existing Antigravity shortcut.
//! Creates ONLY dedicated custom shortcut(s) tracked in `install_manifest.json` so `uninstall`
//! or single-shortcut deletion removes 100% of created artifacts cleanly.

use crate::builder::{build_payload, BuildOptions};
use crate::cdp::{cleanup_open_pages, fetch_targets, filter_antigravity_pages};
use crate::config::atomic_write;
use crate::ico::{prepare_icon_from_file, write_png_icon_file};
use crate::paths::{read_port_info, resolve_daemon_exe, resolve_port_file, AppPaths};
use crate::sys::{is_pid_alive, process_memory_stats, spawn_detached, terminate_pid};
use crate::Result;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

pub const DEFAULT_SHORTCUT_NAME: &str = "Antigravity (Liquid Glass)";

#[cfg(windows)]
const WIN_TASK_NAME: &str = "AgThemeLiquidGlassDaemon";
#[cfg(windows)]
const WIN_STARTUP_LNK: &str = "AgThemeLiquidGlassDaemon.lnk";

#[cfg(target_os = "macos")]
const SERVICE_LABEL: &str = "io.ag-theme.liquid-glass";
#[cfg(all(unix, not(target_os = "macos")))]
const SYSTEMD_UNIT: &str = "ag-theme-liquid-glass.service";

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ShortcutEntry {
    pub name: String,
    pub path: String,
    #[serde(default)]
    pub icon_path: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct InstallManifest {
    pub antigravity_exe: Option<String>,
    #[serde(default)]
    pub shortcuts: Vec<ShortcutEntry>,
    #[serde(default)]
    pub created_shortcuts: Vec<String>,
    pub task_name: Option<String>,
    pub startup_shortcut: Option<String>,
}

#[derive(Debug, Clone, Default)]
pub struct ShortcutSpec {
    pub name: Option<String>,
    pub icon_file: Option<PathBuf>,
    pub icon_png_bytes: Option<Vec<u8>>,
    pub antigravity_exe: Option<PathBuf>,
    pub also_start_menu: bool,
}

#[derive(Debug, Clone, Default)]
pub struct InstallOptions {
    pub no_startup: bool,
    pub watch_themes: bool,
    pub shortcut: ShortcutSpec,
}

/// Validates and normalizes a user-chosen shortcut display name for Windows/macOS/Linux filenames.
pub fn sanitize_shortcut_name(raw: &str) -> Result<String> {
    let mut s = raw.trim().to_string();
    if s.to_ascii_lowercase().ends_with(".lnk") && s.len() > 4 {
        s.truncate(s.len() - 4);
    }
    let cleaned = s.trim().trim_end_matches(|c| c == '.' || c == ' ');
    if cleaned.is_empty() {
        return Err("Shortcut name cannot be empty.".into());
    }
    if cleaned.chars().count() > 64 {
        return Err("Shortcut name must be at most 64 characters.".into());
    }
    if cleaned.chars().any(|c| {
        c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|')
    }) {
        return Err("Shortcut name contains invalid filename characters.".into());
    }
    let upper_stem = cleaned
        .split('.')
        .next()
        .unwrap_or("")
        .to_ascii_uppercase();
    const RESERVED: &[&str] = &[
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8",
        "COM9", "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.contains(&upper_stem.as_str()) {
        return Err(format!("Shortcut name '{cleaned}' is a reserved OS device name.").into());
    }
    Ok(cleaned.to_string())
}

pub fn read_manifest(paths: &AppPaths) -> InstallManifest {
    let Ok(raw) = fs::read_to_string(&paths.manifest_json) else {
        return InstallManifest::default();
    };
    serde_json::from_str(&raw).unwrap_or_default()
}

fn write_manifest(paths: &AppPaths, manifest: &InstallManifest) -> Result<()> {
    let json = serde_json::to_string_pretty(manifest)?;
    atomic_write(&paths.manifest_json, json.as_bytes())
}

pub fn read_running_pid(paths: &AppPaths) -> Option<u32> {
    let raw = fs::read_to_string(&paths.pid_file).ok()?;
    let pid: u32 = raw.trim().parse().ok()?;
    if pid > 0 && is_pid_alive(pid) {
        Some(pid)
    } else {
        None
    }
}

pub fn stop_daemon(paths: &AppPaths) -> Result<Option<u32>> {
    if !paths.pid_file.is_file() {
        return Ok(None);
    }
    let raw = fs::read_to_string(&paths.pid_file).unwrap_or_default();
    let pid: u32 = raw.trim().parse().unwrap_or(0);
    let stopped = if pid > 0 && is_pid_alive(pid) {
        terminate_pid(pid);
        for _ in 0..10 {
            thread::sleep(Duration::from_millis(80));
            if !is_pid_alive(pid) {
                break;
            }
        }
        Some(pid)
    } else {
        None
    };
    let _ = fs::remove_file(&paths.pid_file);
    Ok(stopped)
}

#[cfg(windows)]
fn ps_single_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

#[cfg(windows)]
fn decode_schtasks_xml(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xFF, 0xFE]) {
        let u16s: Vec<u16> = bytes[2..]
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else if bytes.len() >= 4 && bytes[1] == 0 && bytes[3] == 0 {
        let u16s: Vec<u16> = bytes
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        String::from_utf16_lossy(&u16s)
    } else {
        String::from_utf8_lossy(bytes).into_owned()
    }
}

#[cfg(windows)]
fn try_start_via_windows_task(paths: &AppPaths, daemon_exe: &Path) -> Option<u32> {
    use std::os::windows::process::CommandExt;
    use std::process::Command;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    if std::env::var_os("AG_THEME_NO_SCHTASKS").is_some() {
        return None;
    }

    let query = Command::new("schtasks.exe")
        .args(["/query", "/tn", WIN_TASK_NAME, "/xml"])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !query.status.success() {
        return None;
    }

    let xml_lower = decode_schtasks_xml(&query.stdout).to_lowercase();
    let daemon_lower = daemon_exe.to_string_lossy().to_lowercase();
    let root_lower = paths.root.to_string_lossy().to_lowercase();
    if !xml_lower.contains(&daemon_lower) || !xml_lower.contains(&root_lower) {
        return None;
    }

    let run = Command::new("schtasks.exe")
        .args(["/run", "/tn", WIN_TASK_NAME])
        .creation_flags(CREATE_NO_WINDOW)
        .output()
        .ok()?;
    if !run.status.success() {
        return None;
    }

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(150));
        if let Some(pid) = read_running_pid(paths) {
            return Some(pid);
        }
    }
    None
}

pub fn start_daemon(paths: &AppPaths, watch_themes: bool) -> Result<u32> {
    if !paths.payload_js.is_file() {
        println!("[ag-theme] dist/theme_payload.js missing; building payload...");
        let rep = build_payload(&BuildOptions {
            themes_path: paths.themes_json.clone(),
            core_js_path: paths.core_js.clone(),
            studio_js_path: paths.studio_js.clone(),
            out_path: paths.payload_js.clone(),
        })?;
        println!(
            "[ag-theme] Built {} ({:.1} KB in {} ms).",
            rep.out_path.display(),
            rep.size_bytes as f64 / 1024.0,
            rep.elapsed_ms
        );
    }

    if let Some(old_pid) = stop_daemon(paths)? {
        println!("[ag-theme] Stopped previous daemon (PID {old_pid}).");
    }

    let daemon_exe = resolve_daemon_exe();
    #[cfg(windows)]
    if !watch_themes {
        if let Some(pid) = try_start_via_windows_task(paths, &daemon_exe) {
            return Ok(pid);
        }
    }

    let root_str = paths.root.to_string_lossy().to_string();
    let is_dedicated_daemon = daemon_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("ag-theme-daemon"))
        .unwrap_or(false);

    let mut args: Vec<&str> = Vec::new();
    if !is_dedicated_daemon {
        args.push("daemon");
    }
    args.push("--root");
    args.push(&root_str);
    if watch_themes {
        args.push("--watch-themes");
    }

    let _spawned_pid = spawn_detached(&daemon_exe, &args, &paths.root)?;

    for _ in 0..20 {
        thread::sleep(Duration::from_millis(150));
        if let Some(pid) = read_running_pid(paths) {
            return Ok(pid);
        }
    }

    Err(format!(
        "Daemon did not write daemon.pid in time. Check {}",
        paths.log_file.display()
    )
    .into())
}

pub fn list_custom_shortcuts(paths: &AppPaths) -> Value {
    let manifest = read_manifest(paths);
    let items: Vec<Value> = manifest
        .shortcuts
        .iter()
        .map(|sc| {
            json!({
                "name": sc.name,
                "path": sc.path,
                "hasCustomIcon": sc.icon_path.as_deref().map(|p| Path::new(p).is_file()).unwrap_or(false),
                "exists": Path::new(&sc.path).is_file(),
            })
        })
        .collect();
    Value::Array(items)
}

/// Removes ONLY a tracked custom shortcut recorded in `install_manifest.json` (never arbitrary files).
pub fn delete_custom_shortcut(paths: &AppPaths, target_path: &str) -> Result<bool> {
    let mut manifest = read_manifest(paths);
    let Some(pos) = manifest
        .shortcuts
        .iter()
        .position(|sc| sc.path.eq_ignore_ascii_case(target_path))
    else {
        return Ok(false);
    };
    let removed = manifest.shortcuts.remove(pos);
    manifest
        .created_shortcuts
        .retain(|p| !p.eq_ignore_ascii_case(&removed.path));

    let p = PathBuf::from(&removed.path);
    if p.is_file() {
        let _ = fs::remove_file(&p);
    }
    if let Some(ref icon_p) = removed.icon_path {
        let still_used = manifest
            .shortcuts
            .iter()
            .any(|sc| sc.icon_path.as_deref() == Some(icon_p.as_str()));
        if !still_used {
            let ip = PathBuf::from(icon_p);
            if ip.is_file() && ip.starts_with(&paths.icons_dir) {
                let _ = fs::remove_file(&ip);
            }
        }
    }

    write_manifest(paths, &manifest)?;
    Ok(true)
}

/// Creates a dedicated custom shortcut with user-chosen name & optional custom image icon.
/// Original Antigravity shortcuts are NEVER modified.
pub fn create_custom_shortcut(
    paths: &AppPaths,
    spec: &ShortcutSpec,
) -> Result<(InstallManifest, Vec<ShortcutEntry>)> {
    let display_name = match spec.name.as_deref() {
        Some(n) if !n.trim().is_empty() => sanitize_shortcut_name(n)?,
        _ => DEFAULT_SHORTCUT_NAME.to_string(),
    };

    let mut manifest = read_manifest(paths);

    // Prepare custom .ico if user provided PNG bytes (from Studio canvas) or a local image/ico file.
    let prepared_icon: Option<PathBuf> = if let Some(ref png_bytes) = spec.icon_png_bytes {
        Some(write_png_icon_file(&paths.icons_dir, &display_name, png_bytes)?)
    } else if let Some(ref src_icon) = spec.icon_file {
        Some(prepare_icon_from_file(&paths.icons_dir, &display_name, src_icon)?)
    } else {
        None
    };

    let created_entries: Vec<ShortcutEntry>;

    #[cfg(windows)]
    {
        created_entries = create_windows_custom_shortcut(
            &mut manifest,
            &display_name,
            prepared_icon.as_deref(),
            spec.antigravity_exe.as_deref(),
            spec.also_start_menu,
        )?;
    }
    #[cfg(target_os = "macos")]
    {
        let _ = (spec.antigravity_exe.as_ref(), spec.also_start_menu);
        created_entries =
            create_macos_custom_launcher(&mut manifest, &display_name, prepared_icon.as_deref())?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = spec.also_start_menu;
        created_entries = create_linux_custom_desktop_entry(
            &mut manifest,
            &display_name,
            prepared_icon.as_deref(),
            spec.antigravity_exe.as_deref(),
        )?;
    }

    for entry in &created_entries {
        if let Some(existing) = manifest
            .shortcuts
            .iter_mut()
            .find(|s| s.path.eq_ignore_ascii_case(&entry.path))
        {
            *existing = entry.clone();
        } else {
            manifest.shortcuts.push(entry.clone());
        }
        if !manifest
            .created_shortcuts
            .iter()
            .any(|p| p.eq_ignore_ascii_case(&entry.path))
        {
            manifest.created_shortcuts.push(entry.path.clone());
        }
    }

    write_manifest(paths, &manifest)?;
    Ok((manifest, created_entries))
}

#[cfg(windows)]
fn create_windows_custom_shortcut(
    manifest: &mut InstallManifest,
    display_name: &str,
    icon_ico: Option<&Path>,
    explicit_exe: Option<&Path>,
    also_start_menu: bool,
) -> Result<Vec<ShortcutEntry>> {
    use std::process::Command;

    let explicit_q = explicit_exe
        .or_else(|| manifest.antigravity_exe.as_deref().map(Path::new))
        .map(|p| ps_single_quote(&p.to_string_lossy()))
        .unwrap_or_else(|| "''".to_string());
    let shortcut_file_name = format!("{display_name}.lnk");
    let shortcut_name_q = ps_single_quote(&shortcut_file_name);
    let icon_q = icon_ico
        .map(|p| ps_single_quote(&p.to_string_lossy()))
        .unwrap_or_else(|| "''".to_string());
    let desc_q = ps_single_quote(&format!(
        "{display_name} — Antigravity Clean Liquid Glass (Dedicated CDP Shortcut)"
    ));
    let also_sm = if also_start_menu { "$true" } else { "$false" };

    // Strictly READ-ONLY scan of existing shortcuts to locate Antigravity.exe,
    // then create ONLY our dedicated custom shortcut without modifying any original .lnk.
    let ps_script = format!(
        r#"
$ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [System.Text.Encoding]::UTF8
$WshShell = New-Object -ComObject WScript.Shell
$ExplicitExe = {explicit_q}
$TargetExe = ''

if ($ExplicitExe -and (Test-Path -LiteralPath $ExplicitExe -PathType Leaf)) {{
    $TargetExe = (Resolve-Path -LiteralPath $ExplicitExe).Path
}}

if (-not $TargetExe) {{
    $Candidates = @()
    if ($env:LOCALAPPDATA) {{
        $Candidates += (Join-Path $env:LOCALAPPDATA 'Programs\Antigravity\Antigravity.exe')
        $Candidates += (Join-Path $env:LOCALAPPDATA 'Programs\antigravity\Antigravity.exe')
    }}
    if ($env:ProgramFiles) {{
        $Candidates += (Join-Path $env:ProgramFiles 'Antigravity\Antigravity.exe')
    }}
    if (${{env:ProgramFiles(x86)}}) {{
        $Candidates += (Join-Path ${{env:ProgramFiles(x86)}} 'Antigravity\Antigravity.exe')
    }}
    $Found = @($Candidates | Where-Object {{ $_ -and (Test-Path -LiteralPath $_ -PathType Leaf) }})
    if ($Found.Count -gt 0) {{
        $TargetExe = $Found[0]
    }}
}}

if (-not $TargetExe) {{
    $ProbeRaw = @(
        [Environment]::GetFolderPath('Programs'),
        [Environment]::GetFolderPath('CommonPrograms'),
        [Environment]::GetFolderPath('DesktopDirectory'),
        [Environment]::GetFolderPath('CommonDesktopDirectory')
    )
    if ($env:APPDATA) {{
        $ProbeRaw += (Join-Path $env:APPDATA 'Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar')
    }}
    $ProbeDirs = @($ProbeRaw | Where-Object {{ $_ -and (Test-Path $_) }} | Select-Object -Unique)

    foreach ($Dir in $ProbeDirs) {{
        if ($TargetExe) {{ break }}
        Get-ChildItem -Path $Dir -Recurse -Filter '*.lnk' -ErrorAction SilentlyContinue | ForEach-Object {{
            if ($TargetExe) {{ return }}
            try {{
                $Sc = $WshShell.CreateShortcut($_.FullName)
                if ($Sc.TargetPath -and ($Sc.TargetPath -imatch '\\Antigravity\.exe$') -and (Test-Path -LiteralPath $Sc.TargetPath -PathType Leaf)) {{
                    $TargetExe = $Sc.TargetPath
                }}
            }} catch {{}}
        }}
    }}
}}

if (-not $TargetExe) {{
    Write-Error 'Could not locate Antigravity.exe automatically. Re-run with --antigravity-exe "C:\Path\To\Antigravity.exe".'
    exit 2
}}

$TargetDir = Split-Path -Parent $TargetExe
$DestDirs = @([Environment]::GetFolderPath('DesktopDirectory'))
if ({also_sm}) {{
    $DestDirs += [Environment]::GetFolderPath('Programs')
}}
$DestDirs = @($DestDirs | Where-Object {{ $_ -and (Test-Path $_) }} | Select-Object -Unique)

$CustomIcon = {icon_q}
$IconLoc = if ($CustomIcon -and (Test-Path -LiteralPath $CustomIcon -PathType Leaf)) {{ "$CustomIcon,0" }} else {{ "$TargetExe,0" }}

$Created = @()
foreach ($Dest in $DestDirs) {{
    $LnkPath = Join-Path $Dest {shortcut_name_q}
    $Sc = $WshShell.CreateShortcut($LnkPath)
    $Sc.TargetPath = $TargetExe
    $Sc.Arguments = '--remote-debugging-port=0'
    $Sc.WorkingDirectory = $TargetDir
    $Sc.IconLocation = $IconLoc
    $Sc.Description = {desc_q}
    $Sc.Save()
    $Created += $LnkPath
}}

$Out = @{{
    exe = $TargetExe
    shortcuts = $Created
}} | ConvertTo-Json -Compress
Write-Output $Out
"#
    );

    let output = Command::new("powershell.exe")
        .args([
            "-NoProfile",
            "-NonInteractive",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            &ps_script,
        ])
        .output()?;

    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("Failed to create dedicated shortcut: {}", stderr.trim()).into());
    }

    let stdout = String::from_utf8_lossy(&output.stdout);
    let last_line = stdout.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("{}");
    let parsed: Value = serde_json::from_str(last_line)
        .map_err(|e| format!("Unexpected shortcut helper output: {e} ({last_line})"))?;

    if let Some(exe) = parsed.get("exe").and_then(Value::as_str) {
        manifest.antigravity_exe = Some(exe.to_string());
    }

    let mut created_paths = Vec::new();
    match parsed.get("shortcuts") {
        Some(Value::Array(arr)) => {
            for item in arr {
                if let Some(s) = item.as_str() {
                    created_paths.push(s.to_string());
                }
            }
        }
        Some(Value::String(s)) => {
            created_paths.push(s.to_string());
        }
        _ => {}
    }

    let icon_str = icon_ico.map(|p| p.to_string_lossy().into_owned());
    let mut entries = Vec::with_capacity(created_paths.len());
    for sc in created_paths {
        println!("[shortcut] Created dedicated shortcut: {sc}");
        entries.push(ShortcutEntry {
            name: display_name.to_string(),
            path: sc,
            icon_path: icon_str.clone(),
        });
    }
    if let Some(ref ic) = icon_str {
        println!("[shortcut] Applied custom icon: {ic}");
    }
    println!("[shortcut] Original Antigravity shortcuts were NOT modified.");
    Ok(entries)
}

#[cfg(target_os = "macos")]
fn create_macos_custom_launcher(
    _manifest: &mut InstallManifest,
    display_name: &str,
    icon_ico: Option<&Path>,
) -> Result<Vec<ShortcutEntry>> {
    use std::os::unix::fs::PermissionsExt;
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let launcher = PathBuf::from(&home)
        .join("Desktop")
        .join(format!("{display_name}.command"));
    let content = "#!/usr/bin/env bash\nopen -a Antigravity --args --remote-debugging-port=0\n";
    fs::write(&launcher, content)?;
    let mut perms = fs::metadata(&launcher)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&launcher, perms)?;
    let s = launcher.to_string_lossy().into_owned();
    println!("[shortcut] Created dedicated macOS launcher: {s}");
    Ok(vec![ShortcutEntry {
        name: display_name.to_string(),
        path: s,
        icon_path: icon_ico.map(|p| p.to_string_lossy().into_owned()),
    }])
}

#[cfg(all(unix, not(target_os = "macos")))]
fn create_linux_custom_desktop_entry(
    manifest: &mut InstallManifest,
    display_name: &str,
    icon_path: Option<&Path>,
    explicit_exe: Option<&Path>,
) -> Result<Vec<ShortcutEntry>> {
    use crate::ico::icon_slug;
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let apps_dir = PathBuf::from(&home).join(".local/share/applications");
    fs::create_dir_all(&apps_dir)?;
    let desktop_file = apps_dir.join(format!("ag-theme-{}.desktop", icon_slug(display_name)));
    let exe_str = explicit_exe
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_else(|| "antigravity".to_string());
    let icon_line = icon_path
        .map(|p| format!("Icon={}\n", p.display()))
        .unwrap_or_default();
    let content = format!(
        "[Desktop Entry]\nType=Application\nName={display_name}\nComment=Antigravity Clean Liquid Glass (Dedicated CDP Shortcut)\nExec=\"{exe_str}\" --remote-debugging-port=0 %U\n{icon_line}Terminal=false\nCategories=Development;IDE;\n"
    );
    fs::write(&desktop_file, content)?;
    let s = desktop_file.to_string_lossy().into_owned();
    manifest.antigravity_exe = Some(exe_str);
    println!("[shortcut] Created dedicated .desktop launcher: {s}");
    Ok(vec![ShortcutEntry {
        name: display_name.to_string(),
        path: s,
        icon_path: icon_path.map(|p| p.to_string_lossy().into_owned()),
    }])
}

pub fn install(paths: &AppPaths, opts: &InstallOptions) -> Result<()> {
    if !paths.payload_js.is_file() {
        println!("[install] Building dist/theme_payload.js...");
        let rep = build_payload(&BuildOptions {
            themes_path: paths.themes_json.clone(),
            core_js_path: paths.core_js.clone(),
            studio_js_path: paths.studio_js.clone(),
            out_path: paths.payload_js.clone(),
        })?;
        println!(
            "[install] Built {} ({:.1} KB in {} ms).",
            rep.out_path.display(),
            rep.size_bytes as f64 / 1024.0,
            rep.elapsed_ms
        );
    }

    if let Some(old_pid) = stop_daemon(paths)? {
        println!("[install] Stopped previous daemon (PID {old_pid}).");
    }

    let (mut manifest, _) = create_custom_shortcut(paths, &opts.shortcut)?;

    #[cfg(windows)]
    {
        install_windows_service(paths, &mut manifest, opts.no_startup, opts.watch_themes)?;
    }
    #[cfg(target_os = "macos")]
    {
        install_macos_service(paths, &mut manifest, opts.no_startup, opts.watch_themes)?;
    }
    #[cfg(all(unix, not(target_os = "macos")))]
    {
        install_linux_service(paths, &mut manifest, opts.no_startup, opts.watch_themes)?;
    }

    write_manifest(paths, &manifest)?;
    Ok(())
}

#[cfg(windows)]
fn install_windows_service(
    paths: &AppPaths,
    manifest: &mut InstallManifest,
    no_startup: bool,
    watch_themes: bool,
) -> Result<()> {
    use std::process::Command;

    let daemon_exe = resolve_daemon_exe();
    let root_str = paths.root.to_string_lossy().to_string();
    let daemon_str = daemon_exe.to_string_lossy().to_string();
    let is_dedicated = daemon_exe
        .file_stem()
        .and_then(|s| s.to_str())
        .map(|s| s.eq_ignore_ascii_case("ag-theme-daemon"))
        .unwrap_or(false);

    let mut daemon_args = if is_dedicated {
        format!(r#"--root "{}""#, root_str)
    } else {
        format!(r#"daemon --root "{}""#, root_str)
    };
    if watch_themes {
        daemon_args.push_str(" --watch-themes");
    }

    if !no_startup {
        let ps_script = format!(
            r#"
$ErrorActionPreference = 'Stop'
$WshShell = New-Object -ComObject WScript.Shell
$StartupDir = [Environment]::GetFolderPath('Startup')
$StartupLnk = Join-Path $StartupDir {startup_lnk_q}
$TaskName = {task_q}
$Mode = 'none'
try {{
    $Action = New-ScheduledTaskAction -Execute {daemon_q} -Argument {args_q} -WorkingDirectory {root_q}
    $Trigger = New-ScheduledTaskTrigger -AtLogOn -User $env:USERNAME
    $Settings = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew
    Register-ScheduledTask -TaskName $TaskName -Action $Action -Trigger $Trigger -Settings $Settings -Description 'Clean Liquid Glass Theme Rust Daemon for Antigravity' -Force -ErrorAction Stop | Out-Null
    Start-ScheduledTask -TaskName $TaskName -ErrorAction Stop
    $Mode = 'task'
    if (Test-Path -LiteralPath $StartupLnk) {{
        Remove-Item -LiteralPath $StartupLnk -Force -ErrorAction SilentlyContinue
    }}
}} catch {{
    $Sc = $WshShell.CreateShortcut($StartupLnk)
    $Sc.TargetPath = {daemon_q}
    $Sc.Arguments = {args_q}
    $Sc.WorkingDirectory = {root_q}
    $Sc.WindowStyle = 7
    $Sc.Description = 'Clean Liquid Glass Theme Rust Daemon for Antigravity'
    $Sc.Save()
    $Mode = 'startup'
}}
$Res = @{{ mode = $Mode; startupLnk = $StartupLnk }} | ConvertTo-Json -Compress
Write-Output $Res
"#,
            startup_lnk_q = ps_single_quote(WIN_STARTUP_LNK),
            task_q = ps_single_quote(WIN_TASK_NAME),
            daemon_q = ps_single_quote(&daemon_str),
            args_q = ps_single_quote(&daemon_args),
            root_q = ps_single_quote(&root_str),
        );

        let output = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps_script,
            ])
            .output()?;

        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            return Err(format!("Windows daemon auto-start registration failed: {stderr}").into());
        }

        let stdout = String::from_utf8_lossy(&output.stdout);
        let last_line = stdout.lines().rev().find(|l| !l.trim().is_empty()).unwrap_or("{}");
        if let Ok(val) = serde_json::from_str::<Value>(last_line) {
            match val.get("mode").and_then(Value::as_str) {
                Some("task") => {
                    manifest.task_name = Some(WIN_TASK_NAME.to_string());
                    manifest.startup_shortcut = None;
                    println!("[install] Windows Scheduled Task registered & started: {WIN_TASK_NAME}");
                }
                Some("startup") => {
                    manifest.task_name = None;
                    let lnk = val
                        .get("startupLnk")
                        .and_then(Value::as_str)
                        .map(str::to_string);
                    if let Some(ref p) = lnk {
                        println!("[install] Task Scheduler unavailable; Startup shortcut created: {p}");
                    }
                    manifest.startup_shortcut = lnk;
                }
                _ => {}
            }
        }
    }

    let mut running_pid = None;
    if !no_startup {
        for _ in 0..12 {
            if let Some(pid) = read_running_pid(paths) {
                running_pid = Some(pid);
                break;
            }
            thread::sleep(Duration::from_millis(150));
        }
    }
    let pid = match running_pid {
        Some(p) => p,
        None => start_daemon(paths, watch_themes)?,
    };

    let mem_note = process_memory_stats(pid)
        .map(|m| format!(" (~{:.2} MB WS)", m.working_set_kb as f64 / 1024.0))
        .unwrap_or_default();
    println!("[install] Rust daemon running silently (PID {pid}){mem_note}.");

    if read_port_info().is_none() {
        println!("[install] Next step: Quit Antigravity completely (System Tray -> Quit), then launch it using your dedicated Desktop shortcut.");
    }
    Ok(())
}

#[cfg(target_os = "macos")]
fn xml_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}

#[cfg(target_os = "macos")]
fn install_macos_service(
    paths: &AppPaths,
    manifest: &mut InstallManifest,
    no_startup: bool,
    watch_themes: bool,
) -> Result<()> {
    use std::process::Command;
    if no_startup {
        let pid = start_daemon(paths, watch_themes)?;
        println!("[install] Rust daemon running (PID {pid}).");
        return Ok(());
    }
    let daemon_exe = resolve_daemon_exe();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let plist_dir = PathBuf::from(&home).join("Library/LaunchAgents");
    fs::create_dir_all(&plist_dir)?;
    let plist_path = plist_dir.join(format!("{SERVICE_LABEL}.plist"));

    let extra_arg = if watch_themes {
        "        <string>--watch-themes</string>\n"
    } else {
        ""
    };
    let plist = format!(
        r#"<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
    <key>Label</key>
    <string>{label}</string>
    <key>ProgramArguments</key>
    <array>
        <string>{exe}</string>
        <string>--root</string>
        <string>{root}</string>
{extra_arg}    </array>
    <key>WorkingDirectory</key>
    <string>{root}</string>
    <key>RunAtLoad</key>
    <true/>
    <key>KeepAlive</key>
    <true/>
    <key>StandardOutPath</key>
    <string>{log}</string>
    <key>StandardErrorPath</key>
    <string>{log}</string>
</dict>
</plist>
"#,
        label = xml_escape(SERVICE_LABEL),
        exe = xml_escape(&daemon_exe.to_string_lossy()),
        root = xml_escape(&paths.root.to_string_lossy()),
        log = xml_escape(&paths.log_file.to_string_lossy()),
    );
    fs::write(&plist_path, plist)?;

    let uid_out = Command::new("id").arg("-u").output().ok();
    let uid = uid_out
        .map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string())
        .unwrap_or_default();
    if !uid.is_empty() {
        let _ = Command::new("launchctl")
            .args(["bootout", &format!("gui/{uid}/{SERVICE_LABEL}")])
            .output();
        let boot = Command::new("launchctl")
            .args(["bootstrap", &format!("gui/{uid}"), &plist_path.to_string_lossy()])
            .output();
        if !boot.map(|o| o.status.success()).unwrap_or(false) {
            let _ = Command::new("launchctl")
                .args(["load", "-w", &plist_path.to_string_lossy()])
                .output();
        }
    } else {
        let _ = Command::new("launchctl")
            .args(["unload", &plist_path.to_string_lossy()])
            .output();
        let _ = Command::new("launchctl")
            .args(["load", "-w", &plist_path.to_string_lossy()])
            .output();
    }

    manifest.task_name = Some(SERVICE_LABEL.to_string());
    println!("[install] LaunchAgent installed: {}", plist_path.display());
    Ok(())
}

#[cfg(all(unix, not(target_os = "macos")))]
fn systemd_quote(s: &str) -> String {
    format!("\"{}\"", s.replace('\\', "\\\\").replace('"', "\\\""))
}

#[cfg(all(unix, not(target_os = "macos")))]
fn install_linux_service(
    paths: &AppPaths,
    manifest: &mut InstallManifest,
    no_startup: bool,
    watch_themes: bool,
) -> Result<()> {
    use std::process::Command;
    if no_startup {
        let pid = start_daemon(paths, watch_themes)?;
        println!("[install] Rust daemon running (PID {pid}).");
        return Ok(());
    }
    let daemon_exe = resolve_daemon_exe();
    let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
    let unit_dir = PathBuf::from(&home).join(".config/systemd/user");
    fs::create_dir_all(&unit_dir)?;
    let unit_path = unit_dir.join(SYSTEMD_UNIT);

    let extra = if watch_themes { " --watch-themes" } else { "" };
    let root_q = systemd_quote(&paths.root.to_string_lossy());
    let exe_q = systemd_quote(&daemon_exe.to_string_lossy());
    let unit = format!(
        "[Unit]\nDescription=Antigravity Clean Liquid Glass Theme Daemon\nAfter=graphical-session.target\n\n[Service]\nType=simple\nWorkingDirectory={root_q}\nExecStart={exe_q} --root {root_q}{extra}\nRestart=always\nRestartSec=3\n\n[Install]\nWantedBy=default.target\n"
    );
    fs::write(&unit_path, unit)?;

    let _ = Command::new("systemctl")
        .args(["--user", "daemon-reload"])
        .output();
    let status = Command::new("systemctl")
        .args(["--user", "enable", "--now", SYSTEMD_UNIT])
        .output();
    if status.map(|o| o.status.success()).unwrap_or(false) {
        manifest.task_name = Some(SYSTEMD_UNIT.to_string());
        println!("[install] systemd user service enabled & started: {SYSTEMD_UNIT}");
    } else {
        let pid = start_daemon(paths, watch_themes)?;
        println!("[install] systemd --user unavailable; started detached daemon (PID {pid}).");
    }
    Ok(())
}

pub fn uninstall(paths: &AppPaths) -> Result<()> {
    let manifest = read_manifest(paths);

    // 1. Remove ONLY the dedicated shortcut(s) & generated .ico icons created by ag-theme.
    for entry in &manifest.shortcuts {
        let p = PathBuf::from(&entry.path);
        if p.is_file() && fs::remove_file(&p).is_ok() {
            println!("[uninstall] Removed dedicated shortcut: {}", p.display());
        }
        if let Some(ref ic) = entry.icon_path {
            let ip = PathBuf::from(ic);
            if ip.is_file() && ip.starts_with(&paths.icons_dir) {
                let _ = fs::remove_file(&ip);
            }
        }
    }
    for sc in &manifest.created_shortcuts {
        let p = PathBuf::from(sc);
        if p.is_file() && fs::remove_file(&p).is_ok() {
            println!("[uninstall] Removed dedicated shortcut: {}", p.display());
        }
    }

    // 2. Remove OS daemon auto-start registration.
    remove_autostart(&manifest);

    // 3. Stop running daemon.
    if let Some(pid) = stop_daemon(paths)? {
        println!("[uninstall] Stopped daemon (PID {pid}).");
    } else {
        println!("[uninstall] No running daemon found.");
    }

    // 4. Restore default Antigravity UI on any currently open pages.
    match cleanup_open_pages() {
        Ok(n) if n > 0 => println!("[uninstall] Restored default UI on {n} open page(s)."),
        Ok(_) => println!("[uninstall] No active Antigravity pages needed UI cleanup."),
        Err(e) => println!("[uninstall] Skipped live page cleanup ({e})."),
    }

    // 5. Remove install manifest.
    if paths.manifest_json.is_file() {
        let _ = fs::remove_file(&paths.manifest_json);
    }

    println!("[uninstall] Done. Clean Liquid Glass theme removed; original Antigravity shortcuts were never modified.");
    Ok(())
}

fn remove_autostart(manifest: &InstallManifest) {
    #[cfg(windows)]
    {
        use std::process::Command;
        let task = manifest.task_name.as_deref().unwrap_or(WIN_TASK_NAME);
        let default_lnk = format!("{DEFAULT_SHORTCUT_NAME}.lnk");
        let ps = format!(
            "$ErrorActionPreference = 'SilentlyContinue'; \
             if (Get-ScheduledTask -TaskName {t} -ErrorAction SilentlyContinue) {{ Stop-ScheduledTask -TaskName {t}; Unregister-ScheduledTask -TaskName {t} -Confirm:$false; Write-Host '[uninstall] Removed Windows Scheduled Task: {name}' }}; \
             $p = Join-Path ([Environment]::GetFolderPath('Startup')) {s_lnk}; \
             if (Test-Path -LiteralPath $p) {{ Remove-Item -LiteralPath $p -Force; Write-Host \"[uninstall] Removed Startup shortcut: $p\" }}; \
             $d = Join-Path ([Environment]::GetFolderPath('DesktopDirectory')) {desk_lnk}; \
             if (Test-Path -LiteralPath $d) {{ Remove-Item -LiteralPath $d -Force; Write-Host \"[uninstall] Removed dedicated shortcut: $d\" }}",
            t = ps_single_quote(task),
            name = task,
            s_lnk = ps_single_quote(WIN_STARTUP_LNK),
            desk_lnk = ps_single_quote(&default_lnk),
        );
        if let Ok(out) = Command::new("powershell.exe")
            .args([
                "-NoProfile",
                "-NonInteractive",
                "-ExecutionPolicy",
                "Bypass",
                "-Command",
                &ps,
            ])
            .output()
        {
            let text = String::from_utf8_lossy(&out.stdout);
            if !text.trim().is_empty() {
                print!("{text}");
            }
        }
        if let Some(ref custom_startup) = manifest.startup_shortcut {
            let p = PathBuf::from(custom_startup);
            if p.is_file() {
                let _ = fs::remove_file(&p);
            }
        }
    }

    #[cfg(target_os = "macos")]
    {
        let _ = manifest;
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let plist = PathBuf::from(&home)
            .join("Library/LaunchAgents")
            .join(format!("{SERVICE_LABEL}.plist"));
        if plist.is_file() {
            let _ = std::process::Command::new("launchctl")
                .args(["unload", &plist.to_string_lossy()])
                .output();
            let _ = fs::remove_file(&plist);
            println!("[uninstall] Removed LaunchAgent: {}", plist.display());
        }
    }

    #[cfg(all(unix, not(target_os = "macos")))]
    {
        let _ = manifest;
        let home = std::env::var("HOME").unwrap_or_else(|_| ".".into());
        let unit = PathBuf::from(&home)
            .join(".config/systemd/user")
            .join(SYSTEMD_UNIT);
        if unit.is_file() {
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "disable", "--now", SYSTEMD_UNIT])
                .output();
            let _ = fs::remove_file(&unit);
            let _ = std::process::Command::new("systemctl")
                .args(["--user", "daemon-reload"])
                .output();
            println!("[uninstall] Removed systemd user service: {}", unit.display());
        }
    }
}

pub fn print_status(paths: &AppPaths) {
    let manifest = read_manifest(paths);
    println!("Root:        {}", paths.root.display());
    println!(
        "Payload:     {} ({})",
        paths.payload_js.display(),
        if let Ok(m) = fs::metadata(&paths.payload_js) {
            format!("{:.1} KB", m.len() as f64 / 1024.0)
        } else {
            "not built".to_string()
        }
    );

    if manifest.shortcuts.is_empty() && manifest.created_shortcuts.is_empty() {
        println!("Shortcut:    not created yet (run: ag-theme shortcut --name \"...\" --icon \"...\")");
    } else if !manifest.shortcuts.is_empty() {
        for sc in &manifest.shortcuts {
            let exists = Path::new(&sc.path).is_file();
            let icon_note = match sc.icon_path.as_deref() {
                Some(ic) if Path::new(ic).is_file() => format!(" | icon={ic}"),
                _ => String::new(),
            };
            println!(
                "Shortcut:    {} -> {} ({}){}",
                sc.name,
                sc.path,
                if exists { "present" } else { "missing" },
                icon_note
            );
        }
    } else {
        for sc in &manifest.created_shortcuts {
            let exists = Path::new(sc).is_file();
            println!(
                "Shortcut:    {} ({})",
                sc,
                if exists { "present" } else { "missing" }
            );
        }
    }

    if let Some(pid) = read_running_pid(paths) {
        let mem_str = match process_memory_stats(pid) {
            Some(ms) => match ms.private_kb {
                Some(priv_kb) => format!(
                    "WorkingSet {:.2} MB | Private {:.2} MB",
                    ms.working_set_kb as f64 / 1024.0,
                    priv_kb as f64 / 1024.0
                ),
                None => format!("RSS {:.2} MB", ms.working_set_kb as f64 / 1024.0),
            },
            None => "RAM unavailable".to_string(),
        };
        println!("Daemon:      RUNNING (PID {pid} | {mem_str})");
    } else {
        println!("Daemon:      STOPPED");
    }

    println!("Security:    CSP intact (no setBypassCSP) | HTTP server disabled (same-origin CDP Fetch) | Original shortcuts untouched");

    match read_port_info() {
        Some(info) => {
            let pages = fetch_targets(info.port, Duration::from_millis(1200))
                .map(filter_antigravity_pages)
                .map(|v| v.len())
                .unwrap_or(0);
            println!(
                "Antigravity: CDP port {} active ({} matching page(s)) [{}]",
                info.port,
                pages,
                info.port_file.display()
            );
        }
        None => {
            println!(
                "Antigravity: CDP port NOT active (expected at {}; launch via your dedicated custom shortcut)",
                resolve_port_file().display()
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validates_custom_shortcut_names() {
        assert_eq!(sanitize_shortcut_name("Furina IDE").unwrap(), "Furina IDE");
        assert_eq!(
            sanitize_shortcut_name("  My Glass.lnk  ").unwrap(),
            "My Glass"
        );
        assert!(sanitize_shortcut_name("").is_err());
        assert!(sanitize_shortcut_name("bad/name").is_err());
        assert!(sanitize_shortcut_name("CON").is_err());
        assert!(sanitize_shortcut_name("a:b").is_err());
    }
}
