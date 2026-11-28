param(
    [switch]$NoStartup,
    [switch]$WatchThemes,
    [switch]$StartMenu,
    [string]$ShortcutName = '',
    [string]$ShortcutIcon = '',
    [string]$AntigravityExe = ''
)

$ErrorActionPreference = 'Stop'

$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$RepoRoot = Split-Path -Parent $ScriptDir
$CliExe = Join-Path $RepoRoot 'target\release\ag-theme.exe'
$DaemonExe = Join-Path $RepoRoot 'target\release\ag-theme-daemon.exe'
$PortableCli = Join-Path $RepoRoot 'ag-theme.exe'
$PortableDaemon = Join-Path $RepoRoot 'ag-theme-daemon.exe'
if ((Test-Path $PortableCli) -and (Test-Path $PortableDaemon)) {
    $CliExe = $PortableCli
    $DaemonExe = $PortableDaemon
}

if (-not (Test-Path $CliExe) -or -not (Test-Path $DaemonExe)) {
    $CargoCmd = Get-Command cargo -ErrorAction SilentlyContinue
    if (-not $CargoCmd) {
        Write-Error "Release binaries missing and 'cargo' not found in PATH. Install Rust or build first."
    }
    Write-Host "[install-win] Building Rust release binaries (cargo build --release)..."
    Push-Location $RepoRoot
    try {
        & $CargoCmd.Source build --release
        if ($LASTEXITCODE -ne 0) {
            Write-Error "cargo build --release failed with exit code $LASTEXITCODE."
        }
    } finally {
        Pop-Location
    }
}

$ArgsList = @('--root', $RepoRoot, 'install')
if ($NoStartup) { $ArgsList += '--no-startup' }
if ($WatchThemes) { $ArgsList += '--watch-themes' }
if ($StartMenu) { $ArgsList += '--start-menu' }
if ($ShortcutName) {
    $ArgsList += '--name'
    $ArgsList += $ShortcutName
}
if ($ShortcutIcon) {
    $ArgsList += '--icon'
    $ArgsList += $ShortcutIcon
}
if ($AntigravityExe) {
    $ArgsList += '--antigravity-exe'
    $ArgsList += $AntigravityExe
}

& $CliExe @ArgsList
exit $LASTEXITCODE
