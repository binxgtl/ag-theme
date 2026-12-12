# ag-theme — Clean Secure Liquid Glass Theme Engine (Rust Native)

Trình tùy biến giao diện **Liquid Glass** (Dark & Light) viết bằng **Rust native** dành cho **Antigravity**, thiết kế sạch từ đầu theo định hướng **Security-First**, hỗ trợ **Custom Shortcut (tên & ảnh/icon tùy thích)**, **ảnh động (GIF/WebP)**, **Video nền động (MP4/WebM)**, và **hiệu ứng animation nền**, với **Isolated World CDP Bridge**, **0 HTTP listening port trong `ag-theme`**, **0 `Page.setBypassCSP`**, **Zero Live Blur**, và **Zero `:has()`** (không đụng vào `app.asar` hay bất kỳ shortcut gốc nào của Antigravity).

---

## Kiến trúc Bảo mật (Security-First Design — v0.2.1 Hardened)

1. **Cô lập Bridge trong CDP Isolated World (`ag_theme_isolated`) & Chống DOM Click Giả Lập:**
   - Toàn bộ engine (`core.js`, `studio.js`) và hai CDP binding đặc quyền (`agThemeSaveConfig`, `agThemeAction`) chạy **riêng trong CDP Isolated World** (`Page.createIsolatedWorld`), **không** xuất hiện trên `window` của Main World (`typeof window.agThemeAction === 'undefined'`).
   - Rust daemon xác minh `executionContextId`, giới hạn kích thước payload (`<= 8 MiB` config / `<= 4 MiB` action), rate-limit từng phiên; mọi native action chạy trên **bounded worker pool 2 thread (`sync_channel(16)`)**, và mỗi phiên CDP dùng **bounded coalescing `SessionMailbox`** (chống phình hàng đợi khi renderer chậm).
   - Mọi nút mở Studio và thao tác điều khiển/xóa trong Studio đều kiểm tra **`Event.isTrusted === true`** (chặn click tổng hợp từ Main World qua DOM dùng chung) và yêu cầu **xác nhận 2 bước** (`Confirm?` / `Confirm Remove?`) khi xóa media hoặc shortcut.
2. **Giữ nguyên 100% CSP gốc của Antigravity:** Tuyệt đối **không** gọi `Page.setBypassCSP` và không gọi `Runtime.enable`.
3. **Không mở Local HTTP Server trong `ag-theme` (0 listening port):**
   - Bản thân `ag-theme-daemon` mở **0 cổng TCP lắng nghe** (không mở cổng `47821`, không có `Access-Control-Allow-Origin: *`, miễn nhiễm CSRF từ trình duyệt).
   - *(Lưu ý minh bạch về CDP:* Shortcut riêng mà bạn tạo sẽ khởi chạy Antigravity với `--remote-debugging-port=0` trên loopback `127.0.0.1` thông qua `DevToolsActivePort` để daemon có thể gắn kết cục bộ.)
   - Ảnh động (GIF/WebP) và **Video nền MP4/WebM** được phát bằng **same-origin CDP `Fetch.enable`** (`*/__ag_theme_media__/*`) -> `Fetch.fulfillRequest` chuẩn **RFC 9110** (`206 Partial Content` theo chunk 2 MiB khi có `Range`, `200 OK` cho `HEAD` / ảnh `<= 15 MiB`, và `413 Content Too Large` kèm `Accept-Ranges: bytes` cho non-Range `GET > 15 MiB`).
4. **Khóa Origin nghiêm ngặt, Xác thực Runtime (Antigravity 2.40+) & Toàn vẹn Đa Cửa Sổ / Đa Tiến Trình:**
   - Chỉ chấp nhận target thuộc `https://127.0.0.1:<port>/...` (Antigravity `<= 2.39`), `http://127.0.0.1:<port>/...` (Antigravity `>= 2.40.0`), hoặc `vscode-file://vscode-app/...` — từ chối domain ngoài kể cả URL chứa chữ `workbench`, từ chối URL spoof (`127.0.0.1:port@evil`), và WebSocket ngoài loopback.
   - Riêng target loopback `http://127.0.0.1:<port>` bắt buộc vượt qua **2 lớp bảo vệ** để chặn hoàn toàn các local HTTP dev server (Vite/Next.js/React): (1) lọc title/bootstrap token Antigravity ở tầng target, và (2) **pre-injection runtime attestation** xác minh `window.electronNative` (`contextBridge` non-configurable/non-writable/frozen) cùng `window.__APP_CONFIG__.productName === 'antigravity'` hoặc `.agy-shell` **trước** khi bật `Fetch.enable`, tạo Isolated World hay gắn binding đặc quyền.
   - Xác minh top-level frame qua `Page.getFrameTree` và trên mọi `Page.frameNavigated`; tự động detach nếu trang điều hướng ra ngoài origin đã duyệt.
   - Lưu `theme_config.json` theo giao thức delta **`{ baseRev, patch }`** dưới **khóa liên tiến trình cấp OS** (`LockFileEx` / `flock`), lưu bền vững **`_rev`** trên đĩa kết hợp **`epoch`** CSPRNG (không mất cập nhật đa cửa sổ, không reset revision khi restart daemon), ghi file tạm duy nhất + atomic replace (`MoveFileExW`).
   - WebSocket client RFC 6455 dùng **OS CSPRNG** (`BCryptGenRandom` / `/dev/urandom`) cho nonce & masking key, kiểm duyệt chặt cờ RSV / control frame / fragmentation.
5. **Custom Shortcut Riêng & Installer Transactional An Toàn:**
   - Từ chối đặt tên `Antigravity` và từ chối ghi đè bất kỳ shortcut sẵn có nào không nằm trong `install_manifest.json`.
   - `install()` có **rollback journal** tự dọn shortcut/icon mới tạo và khôi phục manifest cũ nếu bước cài service/daemon lỗi; khóa manifest liên tiến trình `.manifest.lock`; xác minh quyền sở hữu Scheduled Task / Startup shortcut trước khi gỡ và không bỏ qua lỗi xóa file.
   - Single-instance lock nguyên tử bằng **Windows Named Mutex** (`Local\ag_theme_daemon_*`) / Unix exclusive lock, và **xác minh tên tiến trình** (`QueryFullProcessImageNameW`) trước khi dừng daemon (chống PID reuse).
6. **Allowlist, Magic-Byte & Chống Decompression Bomb Thống Nhất:**
   - Zero `.innerHTML` toàn bộ UI Studio (dựng bằng DOM API thuần `createElement`, `textContent`, `createElementNS`).
   - Dùng chung bộ đọc kích thước pixel thuần Rust cho **cả file media lẫn ảnh inline data URI** (`customWp` / `userAvatar` / `agentAvatar` / icon PNG): wallpaper `<= 8192×8192` (`<= 32 MP`), avatar `<= 2048×2048` (`<= 4 MP`), quota thư viện `themes/media/` `<= 512 MiB` khóa nguyên tử bằng `.media.lock`, khử trùng lặp có đối chiếu byte-for-byte.

---

## Tính năng Chính

- **27 Preset dựng sẵn (17 Dark + 10 Light, có bộ lọc nhanh trong Studio, 0 ảnh nặng đi kèm):**
  - **5 Liquid Glass gốc:** `Tahoe Midnight`, `Glacial Daylight`, `Aurora Prism`, `Amber Obsidian`, `Sakura Frosted`
  - **22 Discord Nitro Themes:**
    - *Light (8):* `Mint Apple`, `Citrus Sherbert`, `Retro Raincloud`, `Hanami`, `Sunrise`, `Cotton Candy`, `Lofi Vibes`, `Desert Khaki`
    - *Dark (14):* `Sunset`, `Chroma Glow`, `Forest`, `Crimson`, `Midnight Blurple`, `Mars`, `Dusk`, `Under The Sea`, `Retro Storm`, `Neon Nights`, `Strawberry Lemonade`, `Aurora`, `Sepia`, `Blurple Twilight`
- **Ảnh tĩnh, Ảnh động (GIF / Animated WebP) & Video nền động (MP4 / WebM):**
  - Chọn trực tiếp file từ ổ đĩa bằng hộp thoại Windows gốc (streaming 64 KiB, giới hạn 15 MiB ảnh/GIF, 100 MiB video, quota thư viện 512 MiB).
  - Chỉnh tốc độ video (`25–200%`), Tạm dừng / Phát, tự động tạm dừng giải mã khi ẩn cửa sổ hoặc khi bật **OS Reduced Motion** (`prefers-reduced-motion: reduce`), và giải phóng decoder hoàn toàn khi chuyển nền.
- **Hiệu ứng Chuyển động Nền & UI (Ambient FX) + Accessibility:**
  - **Aurora Drift**, **Ken Burns Breathe**, **Starlight Bokeh** (30 FPS canvas), **Liquid Ripples** (30 FPS canvas), tôn trọng `prefers-reduced-motion: reduce`.
  - Modal Studio hỗ trợ `role="dialog"`, `aria-modal="true"`, `Escape` để đóng, và điều khiển bàn phím.
- **Tạo Custom Shortcut ngay trong Studio hoặc CLI:**
  - Tab **Custom Shortcuts** trong Studio: nhập tên bất kỳ, tải ảnh làm icon, xem trước 256px dáng **Squircle / Circle / Square**, tự đóng gói Windows `.ico` thuần Rust.
- **Turbo Performance Engine v2 (`v0.4.0`, bật mặc định, công tắc bật/tắt ngay trong Studio & tự khôi phục 100% khi tắt):**
  - **In-Place Atomic CSS `:has()` JIT Rewriter:** Tự động viết lại **48 rule `:has()`** nặng nhất trong stylesheet của Antigravity (28 rule Tailwind v4 `focus-visible`, 19 rule layout/hover/sash/takeover, và rule bảng Markdown) thành các attribute O(1) (`[data-ag-fv]`, `[data-ag-dragging]`, `[data-ag-has-home]`, pure CSS `tbody:first-child`...) — không chạm `app.asar`, hoàn trả nguyên trạng 100% khi tắt Turbo hoặc gỡ theme.
  - **In-Place `[data-md-table] :nth-child(N) > div` JIT Rewriter:** Viết lại các rule độ rộng cột bảng Markdown sang `[data-ag-md-col="<id>:<col>"]`, chặn bão invalidation `ChildrenAffectedByForwardPositionalRules` lan sang toàn bộ `<div>` trong ứng dụng (kể cả danh sách Project).
  - **Native 0%-JS CSS Scrollbar cho Sidebar & Chat:** Tắt thanh cuộn JS Overlay nặng (`Lfc`/`Pfc` `MutationObserver` + `ResizeObserver` + ép reflow đồng bộ `scrollTop`) bằng chính cơ chế `.scrollbar-none` của Antigravity (kèm tự hủy thanh nổi đang tồn tại ngay ở `0 ms`) và thay bằng thanh cuộn CSS thuần `6px` bo tròn.
  - **Streaming Word-Fade Killer & Offscreen Animation Freezer:** Tắt hiệu ứng `fade-in 200ms` tách từng từ (`JAb`) trên nội dung Markdown đang stream (`[data-markdown-root]`) để chữ hiện sắc nét tức thì mà không đụng spinner/shimmer; tự động đóng băng animation vô hạn khuất màn hình qua `IntersectionObserver` (`rootMargin: 120px`) và khi ẩn cửa sổ (`document.hidden`).
  - **Project Sidebar Virtualizer & Fast-Swipe Tuning:** Loại bỏ transition hover cưỡng bức và bóng mờ Gaussian nặng trong danh sách Project ảo, tối ưu `contain: strict` / `contain: layout style`, và tạm tắt `pointer-events` trên khối dòng bên trong chỉ khi vuốt nhanh liên tục (0 khung hình trắng, tự mở lại sau `65 ms` hoặc ngay khi bấm chuột).
  - **Hiệu năng đo A/B thực tế trên Antigravity sống (8 luồng CPU, không chạm `app.asar`):**
    - *AI Streaming text (120 token):* Thời gian giảm **−96.3%** (`4,867 ms → 180 ms`, nhanh **27.1×**), Blink `RecalcStyle` giảm **−98.4%** (`4,949 ms → 80 ms`, nhanh **61.6×**), tổng OS CPU giảm **−95.5%**.
    - *AI Streaming Markdown list + word `fade-in` (360 `<span>`):* Tổng OS CPU giảm **−92.3%** (`18.66 s → 1.44 s`), đỉnh Task Manager giảm **`34.1% → 16.7%`**, `gpu-process` giảm **−75.9%**.
    - *Thanh Project Sidebar:* Rê chuột qua 50 dòng giảm **−58.1% CPU** (`18.0% → 7.9%` TM, GPU **−64.7%**); cuộn thường 30 nấc giảm **−51.0% CPU** (`26.2% → 18.3%`); vuốt nhanh liên tục 60Hz giảm **−25.6% CPU** (`29.2% → 22.3%`, GPU thấp hơn cả bản gốc **−20.5%**).
  - Tự động **khử trùng lặp thẻ `<style>` inline**, áp dụng `content-visibility: auto` cho turn chat cũ, gắn `decoding="async"` / `loading="lazy"` cho ảnh, và giữ toàn bộ selector của `ag-theme` ở dạng $O(1)$ (**0 live blur**, **0 `:has()`** trong CSS phát sinh).
- **Khung hội thoại sạch gọn như bản gốc:**
  - AI Response mặc định không bọc card (có nút gạt **Response Card** trong Studio nếu cần tăng tương phản trên ảnh/video nền rối), User Prompt Bubble kính không viền mềm mại (Borderless Glass).
- **Zero Live Blur & Zero `:has()` + Tương thích Split Browser:**
  - Pre-bake kính bão hòa màu trên offscreen canvas (`canvas.toBlob()` -> `blob:` URL với full-content 64-bit hash LRU cache) cho nền tĩnh; chuyển sang kính trong cho nền video/GIF.
  - Bảo toàn lỗ cắt `evenodd` cho Split Browser (`data-has-browser-hole`) trên cả lớp video, ảnh động và canvas FX.

---

## Hướng dẫn Biên dịch & Chạy

### 1. Chạy unit + integration tests & biên dịch bản Release

```powershell
cargo test
cargo build --release
```

### 2. Biên dịch payload & Cài đặt (có thể đặt tên & icon ngay lúc cài)

```powershell
.\target\release\ag-theme.exe build
.\target\release\ag-theme.exe install --name "Antigravity (Kính Lỏng)" --icon "C:\path\to\my-icon.png"
```

*(Hoặc chạy `.\target\release\ag-theme.exe install` với tên mặc định `Antigravity (Liquid Glass)` rồi tạo thêm shortcut custom tùy thích trong tab **Custom Shortcuts** của Studio.)*

### 3. Lệnh quản lý Shortcut & Media qua CLI (hoặc mở `ag-theme.bat`)

```powershell
# Tạo shortcut riêng với tên & ảnh tùy thích
.\target\release\ag-theme.exe shortcut --name "My Antigravity" --icon "C:\path\to\avatar.png" --start-menu

# Liệt kê / xóa shortcut đã tạo
.\target\release\ag-theme.exe shortcut list
.\target\release\ag-theme.exe shortcut remove "C:\Users\...\Desktop\My Antigravity.lnk"

# Nhập ảnh động GIF / WebP hoặc video MP4 / WebM vào thư viện
.\target\release\ag-theme.exe media add "C:\path\to\wallpaper.mp4"
.\target\release\ag-theme.exe media list
```

### 4. Mở Antigravity & Kiểm chứng

1. Đóng hẳn Antigravity cũ (chuột phải biểu tượng System Tray -> **Quit**).
2. Mở shortcut riêng bạn vừa tạo trên Desktop.
3. Kiểm tra trạng thái & xác thực live CDP (kiểm tra cả Isolated World `mainWorldBridgeLeaked: false`):

```powershell
.\target\release\ag-theme.exe status
.\target\release\ag-theme.exe verify
```

4. Bấm mục **Liquid Glass** ở thanh sidebar bên trái trong Antigravity để mở Studio với 3 tab: **Theme & Glass**, **Images, Video & FX**, và **Custom Shortcuts**.

### 5. Gỡ cài đặt sạch sẽ

```powershell
.\target\release\ag-theme.exe uninstall
```

Xóa sạch toàn bộ shortcut riêng và icon đã tạo theo `install_manifest.json`, gỡ Scheduled Task (`AgThemeLiquidGlassDaemon`), dừng daemon nền và trả giao diện gốc cho các cửa sổ đang mở.

---

## Cấu trúc Thư mục

```text
ag-theme/
├── Cargo.toml                  # Crate ag-theme (CLI) & ag-theme-daemon (silent Windows subsystem)
├── ag-theme.bat                # Menu CLI nhanh trên Windows (kèm tạo shortcut & nhập media)
├── scripts/
│   ├── install-win.ps1         # Wrapper PowerShell
│   └── install-unix.sh         # Wrapper macOS / Linux
├── themes/
│   ├── themes.json             # 27 preset (5 Liquid Glass + 22 Discord Nitro, Dark & Light)
│   ├── assets/                 # Ảnh nền preset tùy chọn
│   └── media/                  # Thư viện ảnh/GIF/video người dùng (gitignored)
├── icons/                      # File .ico 256px của shortcut riêng (gitignored)
├── engine/
│   ├── core.js                 # Bộ máy Liquid Glass + Video/GIF layer + FX canvas + isolated bridge
│   └── studio.js               # Studio 3 tab (Theme & Glass | Media/Video/FX | Custom Shortcuts)
├── src/
│   ├── lib.rs                  # Export module, UTC timestamp, safe_js_json
│   ├── main.rs                 # CLI ag-theme (build, install, shortcut, media, verify, ...)
│   ├── bin/daemon.rs           # Daemon chạy ngầm không cửa sổ console
│   ├── paths.rs                # Dò thư mục gốc, media_dir, icons_dir, DevToolsActivePort
│   ├── sys.rs                  # CSPRNG, MoveFileExW atomic replace, PID identity, Named Mutex
│   ├── config.rs               # Single-writer mutex, revisions, allowlist schema, magic bytes
│   ├── ico.rs                  # Bộ đóng gói PNG-in-ICO 256px thuần Rust
│   ├── media_store.rs          # Media library + dimension check + quota + RFC 9110 Range
│   ├── ws.rs                   # Loopback-only RFC 6455 WebSocket client (CSPRNG + frame checks)
│   ├── cdp.rs                  # HTTP /json client, strict origin filter, verify_live, cleanup
│   ├── builder.rs              # Trình đóng gói tự chứa + kiểm duyệt CSS/asset traversal
│   ├── daemon.rs               # Isolated World CDP loop + bounded worker pool + same-origin Fetch
│   └── installer.rs            # Overwrite-safe shortcut creator + manifest-scoped uninstaller
└── tests/
    └── integration_tests.rs    # Kiểm thử bảo mật, builder, config, ICO, RFC 9110, manifest, CDP
```

## Giấy phép

MIT
