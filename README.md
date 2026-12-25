# CCTV Manager (`v2.2.0`)

> **Hệ thống quản lý camera an ninh đa hãng (Multi-Channel VMS)** mã nguồn mở (`GPL-3.0-or-later`), xây dựng trên lõi **Tauri v2 (Rust)** kết hợp **React + TypeScript + Tailwind CSS**, kèm **Web App / Mobile PWA** và **Android Companion (Kotlin)**.
>
> 🌐 **Bộ Công cụ KTV Offline & Remote PWA:** [https://duyhien94k.github.io/CCTV-Manager/](https://duyhien94k.github.io/CCTV-Manager/)  
> 📦 **Tải bản cài đặt (Windows / Linux / macOS / Android APK + `SHA256SUMS.txt`):** [GitHub Releases](https://github.com/duyhien94k/CCTV-Manager/releases)

---

## Tổng quan tính năng

### 1. Giám sát trực tiếp (Live Wall 1–64 kênh) & Ghi hình 24/7
- **Lưới hiển thị linh hoạt:** Bố cục `1, 4, 6, 8, 9, 13, 16, 25, 35, 64` ô, phân trang không giới hạn, **Auto-Tour** và cửa sổ **Spot Monitor** cho màn hình phụ.
- **Độ trễ thấp:** Luồng **SD** qua **WebRTC (H.264)**; luồng **HD** qua **WebSocket MSE** kèm âm thanh gốc.
- **Vận hành 24/7 Eco:** Tạm dừng giải mã khi thu nhỏ khay hệ thống, tự làm mới kết nối so le (`Soft Recycle`) chống rò rỉ bộ nhớ.
- **H.265 / HEVC 2 hướng:**
  - Ghi hình 24/7 luôn giữ nguyên luồng gốc (`-c:v copy`).
  - Live View hỗ trợ **FFmpeg Multi-GPU** (`NVENC / QSV / AMF / DXVA2 / VAAPI`) mặc định và **Native `mpv`** (tùy chọn, cài qua tab **Plugin**).
- **Ghi hình & Xem lại (Playback):** Định dạng `fMP4` an toàn khi mất điện, lịch ghi 7×24, timeline 24h, tìm kiếm ngữ nghĩa tiếng Việt (**SQLite FTS5**), xem lại thẻ nhớ SD trực tiếp từ camera, xuất clip bằng chứng kèm **SHA-256**.

### 2. Kết nối đa hãng thuần Rust (Zero Proprietary SDKs)
- **Hikvision / HiLook / EZVIZ (LAN):** ISAPI (Digest Auth SHA-256/MD5 — PTZ, Preset, Snapshot, SD playback, HDD/NTP/DDNS).
- **Dahua / KBVision / IMOU (LAN):** HTTP CGI & DHIP (PTZ, Preset, Snapshot, SD playback, cấu hình đầu thu, Switch PoE `CS4xxx/TS`).
- **XMEye / iCSee / OEM DVRIP:** TCP `34567` qua `go2rtc` + quét UDP `34569`.
- **Danale / Zesic / J-Tech / ZOSI / OEM:** Hi3510 / CamHi CGI + tự dò đường dẫn RTSP.
- **Uniview (UNV):** LAPI (`/LAPI/V1.0/...`).
- **TP-Link Tapo & hãng khác:** RTSP LAN + **ONVIF SOAP** (WS-Security, ghi Network/NTP/DateTime) + **External Driver Plugin (JSON-RPC 2.0)**.

### 3. Bộ Công cụ Kỹ thuật viên & SADP Tools Đa hãng
- **Quản lý hạ tầng:** Camera, đầu thu NVR/DVR (hỗ trợ **Legacy IE ActiveX** trên Windows cho đầu thu cũ), Switch PoE (HTTP/TSP & **SNMPv2c** `POWER-ETHERNET-MIB`, Auto-Watchdog tự reset cổng PoE khi treo).
- **SADP Tools xuyên lớp mạng (Rust + Kotlin):** Quét UDP Multicast (`37020` Hikvision, `37810` Dahua DHIP, `3702` ONVIF, `34569` XMEye), đổi IP đơn/hàng loạt, kích hoạt thiết bị, xuất `ResetPassword_<SN>.xml`, xuất CSV.
- **Field Toolkit:** Tính ổ cứng/băng thông, ngân sách PoE & sụt áp dây, quét cổng CCTV/Ping, FOV/DORI (IEC 62676-4), biên bản nghiệm thu A4 & checklist 10 mục, bảng tra RTSP/Port.
- **Topology & Rollback:** Liên kết `Camera ↔ Cổng PoE ↔ Kênh NVR` và snapshot tự động trước khi ghi cấu hình đầu thu (giữ tối đa 50 bản).

### 4. Bảo mật & Phân quyền (`v2.2.0`)
- **Web App / Mobile PWA LAN (`:8088`):**
  - Mặc định **tắt**. Khi bật mà chưa đặt PIN, chỉ bind `127.0.0.1` và chặn request proxy/tunnel, cross-origin, DNS-rebinding.
  - Phải đặt PIN Admin/Viewer mới mở LAN/tunnel.
  - Phân quyền **Viewer theo deny-by-default** — chỉ truy cập luồng xem (`/api/info`, `/api/frame.jpeg`, `/api/webrtc`, `/api/stream.mp4`, `/api/ptz` khi bật `allow_ptz`); mọi API quản trị/kỹ thuật/audit/topology/snapshot đều yêu cầu Admin.
  - Xác thực qua `POST /api/auth/login` (session token + cookie `HttpOnly; SameSite=Lax`), rate-limit chống dò PIN, **audit log** cho đăng nhập (kể cả header `X-Access-Pin` cũ).
  - Kiểm tra chặt `camera_id` trước khi proxy tới `go2rtc` nội bộ, chống parameter injection; URL-encode thông tin đăng nhập trong URL RTSP.
  - Loại bỏ inline `onclick` ghép chuỗi trong `web_app.html` (dùng `data-*` + `addEventListener`).
- **Lưu trữ secret:** PIN lưu dạng hash có salt (bỏ PIN mặc định `1234`); mật khẩu camera/NVR, RTSP URL và cấu hình `kv_config` mã hoá **ChaCha20-Poly1305** với khoá chính lưu trong **OS Keyring** (fallback file `.secret_key` quyền `0600`). Không âm thầm xoay khoá ghi đè khi keyring lỗi tạm thời; không trả ciphertext ra ngoài như mật khẩu thật khi giải mã lỗi.
- **MCP Server (`:3840/mcp`):** Xác thực Bearer token **fail-closed** (từ chối khi token rỗng), so khớp **constant-time** chính xác, có read timeout, audit log khi sai token, tắt wildcard CORS.
- **Tự động cập nhật (Updater):** Chỉ tải từ repo chính thức và **bắt buộc xác minh SHA-256 (`SHA256SUMS.txt`) fail-closed** trước khi chạy bộ cài.
- **Tauri CSP & Android Release:** Đặt `withGlobalTauri: false`, CSP chặt, thu hẹp `assetProtocol.scope`; Android đặt `allowBackup="false"`, bật ProGuard minify + `shrinkResources`, cảnh báo rõ khi thiếu keystore ký release.

> **Mức độ kiểm chứng phần cứng:** Xem [docs/HARDWARE_TEST_MATRIX.md](docs/HARDWARE_TEST_MATRIX.md). Mọi dòng chưa test thiết bị thật đều được ghi rõ **⬜ Chưa kiểm chứng**.

---

## Kiến trúc hệ thống

```text
┌─────────────────────────────────────────────────────────────────────────┐
│  Desktop UI (React + TypeScript + Tailwind, lazy code-splitting)        │
│  Live Wall · Playback · Cameras/NVR · Field Tools · SADP · AI · Plugins │
└───────────────────────────────┬─────────────────────────────────────────┘
                                │ Tauri v2 IPC (CSP + narrow asset scope)
┌───────────────────────────────▼─────────────────────────────────────────┐
│  Rust Core (src-tauri/src/)                                             │
│  ├─ drivers/: ISAPI · Dahua CGI · TS Switch · Hi3510 · DVRIP · UNV/SNMP │
│  ├─ sadp.rs · onvif.rs · field_tools.rs                                 │
│  ├─ db.rs (SQLite WAL + FTS5) · secrets.rs (ChaCha20 + OS keyring)      │
│  ├─ web_server.rs (:8088) · mcp_server.rs (:3840) · updater.rs          │
│  └─ media.rs (go2rtc / FFmpeg / mpv) · commands_plugins.rs              │
└─────────────────────────────────────────────────────────────────────────┘
```

---

## Build từ mã nguồn

### Desktop (Windows / Linux / macOS)
```bash
npm ci
npm run build
cd src-tauri
cargo test --lib
cargo build --release --bins
```

Trên Linux (Ubuntu/Debian), cài trước các thư viện hệ thống Tauri:
```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf libssl-dev build-essential pkg-config file
```

### Android Companion (`mobile-android/`)
```bash
cd mobile-android
./gradlew assembleRelease
```
Cần cấu hình các biến môi trường `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS`, `ANDROID_KEY_PASSWORD` (hoặc GitHub Secrets tương ứng) để APK phát hành có chữ ký cố định.

### Kiểm tra giấy phép Rust
```bash
cd src-tauri
cargo deny check licenses
```

---

## Cài đặt công cụ Media & Plugin (Tách khỏi Git)
Dự án **không commit** binary bên ngoài (`go2rtc`, `ffmpeg`, `ffprobe`, `mpv`, model AI, SDK hãng). Sau khi mở ứng dụng, vào tab **Plugin** để tải `go2rtc` (MIT), `mpv` (tùy chọn), hoặc plugin AI cục bộ (tùy chọn).

---

## Ghi chú phiên bản `v2.2.0`
- **Bảo mật MCP Server:** Sửa lỗi fail-open khi token rỗng, thay `contains()` bằng so khớp constant-time chính xác, thêm read timeout, bỏ wildcard CORS, thêm audit log và dùng `env!("CARGO_PKG_VERSION")`.
- **Bảo mật Updater:** Chuyển xác minh SHA-256 sang fail-closed (từ chối tự chạy bộ cài nếu thiếu/lệch mã băm) và chặn path traversal trong `asset_url`.
- **Bảo mật Secrets:** Ngăn xoay khoá mới ghi đè khi file khoá tồn tại nhưng lỗi đọc, không trả ciphertext ra ngoài như mật khẩu thật khi giải mã lỗi, ghi log lỗi mã hoá/giải mã rõ ràng.
- **Bảo mật Web App:** Validate `camera_id` trước khi proxy tới `go2rtc` nội bộ, lọc CR/LF khỏi header `Content-Type`, thêm read timeout 10s, ghi audit log cho `X-Access-Pin`, bỏ wildcard CORS trên phản hồi đặt cookie, URL-encode tài khoản/mật khẩu trong URL RTSP và gộp helper dùng chung.
- **Chống XSS `web_app.html`:** Chuyển toàn bộ inline `onclick` ghép chuỗi sang `data-*` + `addEventListener`.
- **CI & Android:** Bổ sung `cargo clippy` (advisory) vào `.github/workflows/ci.yml`; thêm cảnh báo rõ khi release Android thiếu keystore.
- **Tài liệu:** Viết lại `README.md` gọn gàng, đồng bộ phiên bản `2.2.0` trên toàn bộ cấu hình (Desktop, Cargo, Tauri, Installer, Android).

---

## Pháp lý & Nhãn hiệu
- Phát hành theo giấy phép **GNU General Public License v3.0 (`GPL-3.0-or-later`)** — xem [LICENSE](LICENSE) và [THIRD_PARTY_LICENSES.md](THIRD_PARTY_LICENSES.md).
- Liên hệ cấp phép thương mại riêng: `duyhien94k@gmail.com`.
- Các nhãn hiệu **Hikvision, HiLook, Dahua, KBVision, IMOU, EZVIZ, TP-Link, Tapo, Danale, Zesic, J-Tech, ZOSI, XMEye, Uniview, ONVIF** thuộc sở hữu của các hãng tương ứng. Dự án độc lập, không phân phối SDK/DLL độc quyền.
