# ag-theme — Clean Secure Liquid Glass Theme Engine (Rust Native)

Trình tùy biến giao diện **Liquid Glass** (Dark & Light) viết bằng **Rust native** dành cho **Antigravity**, thiết kế sạch từ đầu với ưu tiên **bảo mật tối đa**, hỗ trợ **Custom Shortcut (tên & ảnh/icon tùy thích)**, **ảnh động (GIF/WebP)**, **Video nền động (MP4/WebM)**, và **hiệu ứng animation nền**, nhưng vẫn giữ **0 HTTP listening port**, **0 `Page.setBypassCSP`**, và **60–120 FPS** (không đụng vào `app.asar` hay bất kỳ shortcut gốc nào của Antigravity).

---

## Kiến trúc Bảo mật (Security-First Design)

1. **Giữ nguyên 100% CSP gốc của Antigravity:** Tuyệt đối **không** gọi `Page.setBypassCSP`.
2. **Không mở Local HTTP Server (0 listening port):**
   - Không mở cổng `47821`, không có `Access-Control-Allow-Origin: *`, không có endpoint upload/delete HTTP -> miễn nhiễm với CSRF và truy cập chéo từ trình duyệt.
   - Ảnh động (GIF/WebP) và **Video nền MP4/WebM** được phát bằng **same-origin CDP `Fetch.enable`** (`*/__ag_theme_media__/*`) -> `Fetch.fulfillRequest` hỗ trợ **RFC 9110 Range (`206 Partial Content`, chunk 2 MiB)** nên chạy mượt như video nội bộ mà không cần mở cổng mạng hay tắt CSP.
3. **Custom Shortcut Riêng — Không bao giờ sửa Shortcut gốc:**
   - Người dùng có thể tạo 1 hoặc nhiều shortcut riêng với **tên tùy thích** và **ảnh/icon tùy thích** (`.png`, `.jpg`, `.webp`, `.gif`, `.bmp`, `.ico` — tự chuyển sang chuẩn Windows `.ico` 256×256 thuần Rust, chọn dáng **Squircle / Tròn / Vuông** ngay trong Studio).
   - **Không bao giờ** chỉnh sửa bất kỳ shortcut `Antigravity.lnk` có sẵn nào trên Desktop, Start Menu hay Taskbar.
   - Mọi shortcut và icon tạo ra đều được ghi sổ trong `install_manifest.json` -> có thể xóa từng shortcut trong Studio/CLI hoặc xóa sạch toàn bộ khi `uninstall`.
4. **Zero `.innerHTML` (Chống Stored XSS):** Toàn bộ `Liquid Glass Studio` dựng bằng DOM API thuần (`createElement`, `textContent`, `createElementNS`), không dùng `.innerHTML`.
5. **Allowlist & Magic-Byte Validation 2 lớp (Rust + JS):**
   - Mọi khóa cấu hình trong `theme_config.json` và `Import JSON` đều đi qua allowlist cứng, clamp phạm vi số, và chặn CSS injection.
   - Mọi tệp media/icon đều xác thực bằng **magic bytes nhị phân** (`RIFF/WEBP`, `\x89PNG`, `\xFF\xD8\xFF`, `GIF87a/89a`, MP4 `ftyp`, WebM EBML; ICO cho shortcut) — từ chối tuyệt đối `.svg`, HTML, JS, `http(s)://`, và path traversal (`..`).
6. **Vệ sinh CDP & Đa cửa sổ:**
   - Chỉ gắn vào trang `https://127.0.0.1:*`, `workbench`, `launchpad` (chặn `http://127.0.0.1:*` dev server và chặn WebSocket ngoài loopback).
   - Bỏ `Runtime.enable`, đồng bộ đa cửa sổ bằng delta `{ skipSave: true }` (không gây vòng lặp reinject).

---

## Tính năng Chính

- **27 Preset dựng sẵn (17 Dark + 10 Light, có bộ lọc nhanh trong Studio, 0 ảnh nặng đi kèm):**
  - **5 Liquid Glass gốc:** `Tahoe Midnight`, `Glacial Daylight`, `Aurora Prism`, `Amber Obsidian`, `Sakura Frosted`
  - **22 Discord Nitro Themes:**
    - *Light (8):* `Mint Apple`, `Citrus Sherbert`, `Retro Raincloud`, `Hanami`, `Sunrise`, `Cotton Candy`, `Lofi Vibes`, `Desert Khaki`
    - *Dark (14):* `Sunset`, `Chroma Glow`, `Forest`, `Crimson`, `Midnight Blurple`, `Mars`, `Dusk`, `Under The Sea`, `Retro Storm`, `Neon Nights`, `Strawberry Lemonade`, `Aurora`, `Sepia`, `Blurple Twilight`
- **Ảnh tĩnh, Ảnh động (GIF / Animated WebP) & Video nền động (MP4 / WebM):**
  - Chọn trực tiếp file từ ổ đĩa bằng hộp thoại Windows gốc (streaming 64 KiB chống phình RAM V8, tự chống trùng lặp bằng hash FNV-1a, giới hạn 15 MB ảnh/GIF, 100 MB video).
  - Chỉnh tốc độ video (`25–200%`), Tạm dừng / Phát, tự động tạm dừng giải mã khi thu nhỏ cửa sổ, và giải phóng decoder hoàn toàn khi chuyển nền.
- **Hiệu ứng Chuyển động Nền & UI (Ambient FX):**
  - **Aurora Drift** *(CSS GPU-composited radial orbs)*
  - **Ken Burns Breathe** *(zoom/trôi mượt cho ảnh & video)*
  - **Starlight Bokeh** *(30 FPS canvas bokeh hạt sáng)*
  - **Liquid Ripples** *(30 FPS canvas sóng khúc xạ)*
  - Tùy chỉnh tốc độ (`25–200%`), cường độ (`10–100%`), và **UI Micro-Animations**.
- **Tạo Custom Shortcut ngay trong Studio hoặc CLI:**
  - Tab **Custom Shortcuts** trong Studio: nhập tên bất kỳ, tải ảnh làm icon, xem trước 256px dáng **Squircle / Circle / Square**, bấm tạo là có ngay shortcut mới trên Desktop (và tùy chọn Start Menu).
- **Zero Live Blur & Zero `:has()` + Tương thích Split Browser:**
  - Pre-bake kính bão hòa màu trên offscreen canvas (`canvas.toBlob()` -> `blob:` URL có LRU cache) cho nền tĩnh; chuyển sang kính trong mượt cho nền video/GIF để chuyển động hiện rõ sau thanh tiêu đề & sidebar.
  - Bảo toàn lỗ cắt `evenodd` cho Split Browser (`data-has-browser-hole`) trên cả lớp video, ảnh động và canvas FX.

---

## Hướng dẫn Biên dịch & Chạy (Khi bạn sẵn sàng)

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

*(Hoặc chạy `.\target\release\ag-theme.exe install` với tên mặc định `Antigravity (Liquid Glass)` rồi tạo thêm bao nhiêu shortcut custom tùy thích trong tab **Custom Shortcuts** của Studio.)*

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
3. Kiểm tra trạng thái & xác thực live CDP:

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
│   ├── core.js                 # Bộ máy Liquid Glass + Video/GIF layer + FX canvas + action bridge
│   └── studio.js               # Studio 3 tab (Theme & Glass | Media/Video/FX | Custom Shortcuts)
├── src/
│   ├── lib.rs                  # Export module, UTC timestamp, safe_js_json
│   ├── main.rs                 # CLI ag-theme (build, install, shortcut, media, verify, ...)
│   ├── bin/daemon.rs           # Daemon chạy ngầm không cửa sổ console
│   ├── paths.rs                # Dò thư mục gốc, media_dir, icons_dir, DevToolsActivePort
│   ├── sys.rs                  # Win32/Unix PID, RAM stats, trim working set, breakaway spawn
│   ├── config.rs               # Allowlist schema, kiểm tra magic bytes WebP/PNG/JPEG, atomic write
│   ├── ico.rs                  # Bộ đóng gói PNG-in-ICO 256px thuần Rust
│   ├── media_store.rs          # Thư viện ảnh/GIF/MP4/WebM + magic bytes + RFC 9110 206 Range
│   ├── ws.rs                   # Loopback-only RFC 6455 WebSocket client thuần Rust (SHA-1)
│   ├── cdp.rs                  # HTTP /json client, lọc trang Antigravity, verify_live, cleanup
│   ├── builder.rs              # Trình đóng gói tự chứa + kiểm duyệt CSS/asset traversal
│   ├── daemon.rs               # Vòng lặp CDP + same-origin Fetch media + worker thread cho actions
│   └── installer.rs            # Tạo shortcut custom theo manifest + Scheduled Task + uninstall sạch
└── tests/
    └── integration_tests.rs    # Kiểm thử bảo mật, builder, config, ICO, media Range, shortcut, CDP
```

## Giấy phép

MIT
