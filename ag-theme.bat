@echo off
setlocal EnableExtensions
set "REPO_ROOT=%~dp0"
if "%REPO_ROOT:~-1%"=="\" set "REPO_ROOT=%REPO_ROOT:~0,-1%"
set "CLI_EXE=%REPO_ROOT%\target\release\ag-theme.exe"
set "DAEMON_EXE=%REPO_ROOT%\target\release\ag-theme-daemon.exe"
if exist "%REPO_ROOT%\ag-theme.exe" if exist "%REPO_ROOT%\ag-theme-daemon.exe" (
    set "CLI_EXE=%REPO_ROOT%\ag-theme.exe"
    set "DAEMON_EXE=%REPO_ROOT%\ag-theme-daemon.exe"
)

pushd "%REPO_ROOT%" >nul 2>&1

if not "%~1"=="" (
    call :ensure_built
    if errorlevel 1 (
        popd >nul 2>&1
        exit /b 1
    )
    "%CLI_EXE%" --root "%REPO_ROOT%" %*
    set "EXIT_CODE=%errorlevel%"
    popd >nul 2>&1
    exit /b %EXIT_CODE%
)

call :ensure_built
if errorlevel 1 (
    pause
    popd >nul 2>&1
    exit /b 1
)

:menu
cls
echo ============================================================================
echo   ag-theme - Clean Secure Liquid Glass Theme Engine (Rust Native)
echo ============================================================================
echo   [1] Cai dat ^& tao shortcut rieng + bat daemon ngam (install)
echo   [2] Bien dich lai payload (build)
echo   [3] Kiem tra trang thai daemon, shortcut ^& RAM (status)
echo   [4] Kiem tra live CDP tren Antigravity (verify)
echo   [5] Xem danh sach preset Liquid Glass (themes)
echo   [6] Tao shortcut CUSTOM (chon ten ^& anh icon tuy thich)
echo   [7] Nhap Video / Anh dong GIF / Anh nen vao thu vien (media add)
echo   [8] Tat daemon ngam (stop)
echo   [9] Go cai dat sach se - xoa tat ca shortcut rieng ^& hoan nguyen UI
echo   [R] Bien dich lai Rust Release (cargo build --release)
echo   [0] Thoat
echo ============================================================================
set /p "CHOICE=Chon tac vu [0-9/R]: "

if "%CHOICE%"=="1" goto do_install
if "%CHOICE%"=="2" goto do_build
if "%CHOICE%"=="3" goto do_status
if "%CHOICE%"=="4" goto do_verify
if "%CHOICE%"=="5" goto do_themes
if "%CHOICE%"=="6" goto do_shortcut
if "%CHOICE%"=="7" goto do_media_add
if "%CHOICE%"=="8" goto do_stop
if "%CHOICE%"=="9" goto do_uninstall
if /i "%CHOICE%"=="R" goto do_rebuild_rust
if "%CHOICE%"=="0" goto do_exit

echo [!] Lua chon khong hop le.
pause
goto menu

:do_install
"%CLI_EXE%" --root "%REPO_ROOT%" install
echo.
pause
goto menu

:do_build
"%CLI_EXE%" --root "%REPO_ROOT%" build
echo.
pause
goto menu

:do_status
"%CLI_EXE%" --root "%REPO_ROOT%" status
echo.
pause
goto menu

:do_verify
"%CLI_EXE%" --root "%REPO_ROOT%" verify
echo.
pause
goto menu

:do_themes
"%CLI_EXE%" --root "%REPO_ROOT%" themes
echo.
pause
goto menu

:do_shortcut
set "SC_NAME="
set "SC_ICON="
set /p "SC_NAME=Nhap ten Shortcut (bo trong = Antigravity (Liquid Glass)): "
set /p "SC_ICON=Nhap duong dan anh icon (.ico/.png/.jpg, bo trong = icon goc): "
if not "%SC_NAME%"=="" set "SC_NAME=%SC_NAME:"=%"
if not "%SC_ICON%"=="" set "SC_ICON=%SC_ICON:"=%"
if not "%SC_NAME%"=="" if not "%SC_ICON%"=="" (
    "%CLI_EXE%" --root "%REPO_ROOT%" shortcut --name "%SC_NAME%" --icon "%SC_ICON%"
) else if not "%SC_NAME%"=="" (
    "%CLI_EXE%" --root "%REPO_ROOT%" shortcut --name "%SC_NAME%"
) else if not "%SC_ICON%"=="" (
    "%CLI_EXE%" --root "%REPO_ROOT%" shortcut --icon "%SC_ICON%"
) else (
    "%CLI_EXE%" --root "%REPO_ROOT%" shortcut
)
echo.
pause
goto menu

:do_media_add
set "MEDIA_PATH="
set /p "MEDIA_PATH=Nhap duong dan tep anh/GIF/MP4/WebM: "
if not "%MEDIA_PATH%"=="" (
    set "MEDIA_PATH=%MEDIA_PATH:"=%"
    "%CLI_EXE%" --root "%REPO_ROOT%" media add "%MEDIA_PATH%"
)
echo.
pause
goto menu

:do_stop
"%CLI_EXE%" --root "%REPO_ROOT%" stop
echo.
pause
goto menu

:do_uninstall
"%CLI_EXE%" --root "%REPO_ROOT%" uninstall
echo.
pause
goto menu

:do_rebuild_rust
where cargo >nul 2>&1
if errorlevel 1 (
    echo [Loi] Khong tim thay Rust ^(cargo^).
    pause
    goto menu
)
"%CLI_EXE%" --root "%REPO_ROOT%" stop >nul 2>&1
timeout /t 1 /nobreak >nul
echo [Build] Dang bien dich ban Release (cargo build --release)...
cargo build --release
if errorlevel 1 (
    echo [Loi] Bien dich that bai!
) else (
    echo [OK] Bien dich thanh cong!
)
echo.
pause
goto menu

:do_exit
popd >nul 2>&1
exit /b 0

:ensure_built
if exist "%CLI_EXE%" if exist "%DAEMON_EXE%" exit /b 0
where cargo >nul 2>&1
if errorlevel 1 (
    echo [Loi] Chua co binary trong target\release va chua tim thay cargo.
    exit /b 1
)
echo [Setup] Dang bien dich ban Release lan dau (cargo build --release)...
cargo build --release
if errorlevel 1 (
    echo [Loi] cargo build --release that bai.
    exit /b 1
)
exit /b 0
