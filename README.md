# CCTV Manager (Tauri v2 · Rust · Multi-Channel VMS)

> **Hệ thống quản lý camera an ninh đa hãng (Multi-Channel VMS)** mã nguồn mở phát hành theo giấy phép **GNU GPLv3 (`GPL-3.0-or-later`)**, xây dựng trên lõi **Tauri v2 (Rust)** kết hợp **React + TypeScript + Tailwind CSS**, đồng bộ kèm **Mobile PWA (GitHub Pages & LAN)** và **Ứng dụng Android Native (Kotlin)**.
>
> 🌐 **Mở ngay Web App / PWA Bộ Công cụ KTV Offline & Xem từ xa:** [https://duyhien94k.github.io/CCTV-Manager/](https://duyhien94k.github.io/CCTV-Manager/)  
> 📦 **Tải bản cài đặt (Windows Setup / Android APK / Linux / macOS):** [GitHub Releases](https://github.com/duyhien94k/CCTV-Manager/releases)

---

## Tính năng nổi bật

### 1. Giám sát trực tiếp (Live Wall 1–64 kênh) & Tối ưu 24/7
- **Lưới hiển thị linh hoạt (1 đến 64 ô / 8×8):** Hỗ trợ bố cục `1, 4, 6, 8, 9, 13, 16, 25, 35, 64` ô (phím tắt `1–9` / `0`), phân trang không giới hạn số lượng camera, chế độ **Auto-Tour** tự xoay trang và cửa sổ **Spot Monitor** kéo sang màn hình phụ.
- **Độ trễ cực thấp & Mở HD tức thì:**
  - Luồng **SD** dùng **WebRTC (H.264)** siêu mượt `< 0.5s`.
  - Luồng **HD (1080p / 1440p / 4K)** dùng **WebSocket MSE (`avc1` + `mp4a`)** mở hình tức thì trong ~1 giây kèm **âm thanh AAC gốc**, tự cắt bộ đệm mỗi 6 giây giữ RAM ổn định khi chạy 24/7.
- **Cơ chế vận hành 24/7 Eco:** Tự động tạm dừng giải mã video khi thu nhỏ xuống khay hệ thống hoặc khóa màn hình (giải phóng GPU/RAM tối đa), tự làm mới kết nối so le mỗi 4 giờ (`Soft Recycle`) chống rò rỉ bộ nhớ.
- **Thanh điều khiển nổi 10 nút trên từng ô:** Chụp ảnh nhanh, Ghi hình nhanh, Bật/Tắt tiếng, Đàm thoại 2 chiều (WebRTC backchannel), Đổi nhanh `SUB ↔ HD`, `FIT ↔ FILL`, Xem lại nhanh, PTZ trực tiếp trên màn hình, Phóng to toàn màn hình ô, Đóng kênh.

### 2. Kiến trúc Tăng tốc H.265 / HEVC 2 Hướng (Không cần mua Microsoft HEVC Store)
Ghi hình 24/7 **luôn giữ nguyên luồng H.265 gốc (`-c:v copy`)** để tiết kiệm ~50% dung lượng ổ cứng và ~0% CPU. Riêng hiển thị Live View hỗ trợ 2 chế độ chuyển đổi ngay trong tab **Plugin**:
- **Hướng 1 — FFmpeg Đa-GPU (Bật mặc định · Khuyên dùng 1–16 camera):** Tự nhận diện và cấu hình phần cứng **NVIDIA CUDA (`h264_nvenc`) · Intel QuickSync (`h264_qsv`) · AMD AMF (`h264_amf`) · Windows DXVA2/MF (`h264_mf`) · Linux VA-API (`h264_vaapi`)** để phát H.265 cực nhẹ trên mọi máy Windows, Web App PWA & Android.
- **Hướng 2 — Native GPU Player `mpv` (Tùy chọn cho Kỹ thuật viên triển khai 16–64 cam H.265 4K/8MP · 0% chuyển mã):** Tải & cài đặt tự động 1 chạm từ GitHub Releases (`GPLv2+/LGPL`) ngay trong tab **Plugin**. Giải mã cứng trực tiếp H.265/4K/AV1 bằng GPU (`D3D11VA / NVDEC / VAAPI`) với nút **Native H.265 Wall** và nút **`MPV`** trên từng ô camera.

### 3. Kết nối đa hãng thuần Rust (Không cần ONVIF, không đóng gói SDK đóng)
- **Hikvision / HiLook / EZVIZ LAN:** **ISAPI** (Digest Auth SHA-256/MD5 — PTZ 8 hướng, Preset, Home, Snapshot, Xem lại thẻ nhớ SD).
- **Dahua / KBVision / IMOU LAN:** **Dahua HTTP CGI** (PTZ, Preset, Auto-Patrol, Snapshot, Xem lại thẻ nhớ SD, nhận diện camera đa mắt 2–3 ống kính).
- **Danale / Zesic / J-Tech / ZOSI / OEM:** **Hi3510 / CamHi CGI** + **RTSP DESCRIBE Auto-Prober** (`/11`, `/12`, `/live/ch00_0`, `/ucast/11`, `/ch0_0.264`, `/stream0`).
- **XMEye / iCSee / OEM DVRIP (TCP 34567):** Tự dò và phát trực tiếp qua `dvrip://` của `go2rtc`.
- **TP-Link Tapo:** Hỗ trợ RTSP LAN (`/stream1`, `/stream2` với Camera Account) + cổng mở rộng **External Driver Plugin (KLAP)**.
- **ONVIF SOAP (WS-Security PasswordDigest):** Sẵn sàng làm lớp chuẩn mở dự phòng cho mọi camera IP.

### 4. Hạ tầng Thiết bị, Bộ Công cụ Kỹ thuật viên & SADP Tools Đa hãng
- **Quản lý Hạ tầng (Camera · Đầu thu NVR/DVR · Switch PoE):**
  - Thêm đầu ghi NVR/DVR tới 256 kênh, kiểm tra nhanh / đồng bộ giờ / khởi động lại không cần trình duyệt.
  - **Chế độ Legacy IE 32-bit ActiveX** (COM `InternetExplorer.Application` + `msedge --ie-mode-file-url`) mở giao diện web các đầu thu đời cũ trên Windows 10/11.
  - Quản lý Switch PoE, theo dõi trạng thái trực tuyến và khởi động lại nguồn từng cổng PoE (Hikvision ISAPI / Dahua CGI).
- **Bộ Công cụ Thi công (Field Technician Toolkit — 6 công cụ):** Tính dung lượng ổ cứng & băng thông, Tính ngân sách PoE & sụt áp dây nguồn 12V/48V, Quét song song 11 cổng CCTV / dải IP LAN / đo Ping & rớt gói, Tính góc kính (FOV) & chuẩn nhận diện IEC 62676-4 DORI, Xuất biên bản nghiệm thu công trình A4 (HTML/PDF), Bảng tra nhanh RTSP/Port các hãng.
- **SADP Tools Đa hãng (Clean-Room Rust + Kotlin):** Quét thiết bị **xuyên lớp mạng** qua UDP Multicast (`37020` Hikvision SADP, `37810` Dahua/KBVision/IMOU DHIP, `3702` ONVIF), đổi IP đơn lẻ & đổi IP tăng dần hàng loạt, kích hoạt thiết bị mới (`Activate`), xuất tệp `ResetPassword_<SN>.xml` (`EncryptString`), xuất CSV và thêm 1 chạm vào app.

### 5. Ghi hình 7×24, Xem lại & AI An ninh 2 tầng
- **Ghi hình an toàn khi mất điện:** Định dạng fMP4 phân mảnh (`-c:v copy`), lịch ghi chi tiết 7 ngày × 24 giờ, Smart Storage tự xoay vòng ổ cứng & khóa bằng chứng.
- **Xem lại (Playback):** Timeline 24h, dải lịch 7 ngày, xem lại thẻ nhớ SD trực tiếp từ camera, tìm kiếm ngữ nghĩa tiếng Việt (**SQLite FTS5**), chế độ đồng bộ 2×2 và xuất clip bằng chứng MP4 kèm **mã băm SHA-256**.
- **AI An ninh & Cảnh báo đa kênh:**
  - **Plugin AI Cục bộ tùy chọn (Opt-in):** `YOLOX Nano` (DirectML GPU) + `MediaPipe Pose 33 khớp` phát hiện té ngã, chỉ tải khi người dùng chủ động chọn cài.
  - Vẽ vùng cấm **ROI / Tripwire / Privacy Mask**, tích hợp **Gemini Vision 2 tầng**, **Telegram Bot `/pair`**, răn đe chủ động (còi hú, TTS tiếng Việt, Spot Monitor) và **Bản đồ E-Map**.

### 6. GitHub Pages PWA, Mobile PWA LAN, Ứng dụng Android Native, MCP & Phân quyền
- **GitHub Pages Field Toolkit & Remote PWA ([duyhien94k.github.io/CCTV-Manager](https://duyhien94k.github.io/CCTV-Manager/)):** Cài trực tiếp lên màn hình chính iOS/Android, chạy **100% Offline** bộ công cụ kỹ thuật viên (Ổ cứng/Băng thông, PoE/Sụt áp 12V/48V, FOV/DORI IEC 62676-4, Biên bản A4 & Checklist 10 mục, Bảng tra RTSP/Port), đồng thời hỗ trợ kết nối từ xa qua **HTTPS Tunnel** (Cloudflare Tunnel / Tailscale Serve) để xem Live WebRTC/fMP4, PTZ và quét SADP/Port từ xa qua PC! Tự động triển khai qua [.github/workflows/pages.yml](./.github/workflows/pages.yml).
- **Mobile PWA LAN tích hợp sẵn (`:8088`):** Mặc định tắt; khi bật mà chưa đặt PIN Admin/Viewer, máy chủ chỉ nghe tại `127.0.0.1` trên máy tính CCTV Manager. Đặt mã PIN để mở truy cập điện thoại trong mạng LAN/tunnel, xem mượt không cần Internet; hỗ trợ thêm/xóa camera thủ công, cấu hình NTP Internet / đọc HDD / DDNS / chuyển chế độ XVR và đọc tổng quan Switch PoE Dahua `CS4xxx/TS`.
- **Ứng dụng Android Native (`mobile-android/`):** Ứng dụng Kotlin đi kèm động cơ **Native Android SADP/DHIP/ONVIF Multicast** và **`NativeDeviceClient`** (gọi thẳng Switch PoE Dahua `CS4xxx/TS` qua giao thức nhị phân TSP, cấu hình NTP & đọc HDD Hikvision ISAPI / Dahua CGI không cần PC), kèm workflow tự động build APK trên GitHub Actions ([.github/workflows/release.yml](./.github/workflows/release.yml)).
- **MCP JSON-RPC HTTP Server (`:3840/mcp`):** Hỗ trợ tự sinh Bearer Token an toàn cho AI Agent (`camera_status`, `camera_snapshot`, `camera_ptz`).
- **Tự đóng gói Phiên bản theo Quyền (Role Editions):** Xuất nhanh 3 phiên bản **Operator** (Chỉ xem), **Manager** (Xem lại + PTZ) và **Administrator** (Toàn quyền) — tự động ẩn/tắt các tính năng ngoài quyền để giao diện gọn nhẹ, an toàn vận hành.
- **Giao diện Cyber-Radar & Windows System Tray:** Hỗ trợ 3 chế độ **Tự động / Sáng / Tối** với logo song bản Sáng/Tối, hỏi hành vi khi bấm nút `X` (thu nhỏ khay / tắt hẳn + ghi nhớ), khởi động cùng Windows (hiện hoặc chạy ẩn nền).

> 🧪 **Mức độ kiểm chứng phần cứng:** xem [Ma trận kiểm thử phần cứng thật](docs/HARDWARE_TEST_MATRIX.md) — tài liệu phân biệt rõ tính năng đã chạy trên thiết bị thật với tính năng mới có trong code.

---

## Kiến trúc hệ thống

```
┌─────────────────────────────────────────────────────────────────────────┐
│  CCTV Manager UI (React + TypeScript + Tailwind · Cyber-Radar Theme)    │
│  Live Wall (1–64) · Playback · Infra Hub · Field Tools · SADP · Plugins │
└───────────────────────────────┬─────────────────────────────────────────┘
                                │ Tauri v2 IPC
┌───────────────────────────────▼─────────────────────────────────────────┐
│  Rust Core (GPLv3 · Zero Proprietary SDKs)                              │
│  ├─ Native Drivers: ISAPI · Dahua CGI · Hi3510 · DVRIP · ONVIF SOAP     │
│  ├─ Discovery & Field: Multi-NIC SADP/DHIP/ONVIF · Port/Ping/PoE Tools  │
│  ├─ Storage & Security: SQLite WAL FTS5 · fMP4 Recorder · Role Editions │
│  ├─ Servers: Local Web App / PWA (:8088) · MCP JSON-RPC (:3840)         │
│  └─ Out-of-Process Bridges: JSON-RPC 2.0 Drivers (drivers/)             │
└───────┬───────────────────────┬──────────────────────────┬──────────────┘
        │                       │                          │
┌───────▼────────┐   ┌──────────▼───────────┐   ┌──────────▼──────────────┐
│ go2rtc (MIT)   │   │ FFmpeg Multi-GPU     │   │ Optional Plugins (bin/) │
│ WebRTC / WS-MSE│   │ CUDA·QSV·AMF·DXVA2   │   │ · Native mpv (0% CPU)   │
│ RTSP Relay     │   │ fMP4 -c:v copy Rec   │   │ · Local AI YOLOX+Pose   │
└────────────────┘   └──────────────────────┘   └─────────────────────────┘
```

---

## Cài đặt công cụ Media & Plugin (Tách ly khỏi mã nguồn Git)

Để kho mã nguồn gọn nhẹ và tuân thủ tuyệt đối giấy phép mã nguồn mở, dự án **không commit** file nhị phân ngoài (`go2rtc`, `ffmpeg`, `ffprobe`, `mpv`, model AI, SDK hãng).

Sau khi khởi chạy ứng dụng, mở tab **Plugin**:
1. **`go2rtc` (MIT):** Bấm **"Tải & Cài go2rtc"** để tự tải bản mới nhất đúng hệ điều hành.
2. **`FFmpeg` & `FFprobe` (LGPL / GPLv3):** Tải bản dựng chính thức (VD: `BtbN/FFmpeg-Builds` trên Windows/Linux hoặc `brew install ffmpeg` trên macOS) và đặt vào `./bin/` cạnh file chạy hoặc `%LOCALAPPDATA%\CCTV-Manager\bin\`.
3. **Hướng 2 — Native GPU Player `mpv` (Tùy chọn cho 16–64 cam H.265 4K):** Bấm **"Tải & Cài mpv tự động"** trong tab **Plugin** để tự tải bản chính thức từ GitHub Releases (`GPLv2+/LGPL`).
4. **Plugin AI Cục bộ (Tùy chọn):** Bấm **"Tải & Cài đặt Plugin AI"** trong tab **Plugin** (hoặc tích chọn trong bộ cài Inno Setup [installer/CCTV-Manager-Setup.iss](./installer/CCTV-Manager-Setup.iss)).

---

## Kiến trúc External Driver Plugin (JSON-RPC 2.0)

Để tích hợp các giao thức riêng hoặc cầu nối tới SDK hãng do người dùng tự tải (Hikvision `HCNetSDK`, Dahua `NetSDK`, TP-Link Tapo `KLAP`, Danale/EZVIZ P2P), mỗi plugin chạy trong tiến trình tách biệt dưới `<app_data_dir>/drivers/`:

```json
{
  "id": "tapo-klap",
  "name": "TP-Link Tapo KLAP Community Driver",
  "version": "1.0.0",
  "brands": ["Tapo", "TP-Link"],
  "executable": "tapo-driver.exe",
  "args": ["--stdio"],
  "description": "Out-of-process JSON-RPC 2.0 driver",
  "license": "Third-party (User-installed)"
}
```

Giao tiếp 1 dòng JSON-RPC 2.0 qua `stdin`/`stdout`:
- Request: `{"jsonrpc":"2.0","id":1,"method":"ptz_control","params":{"camera":{...},"command":{...}}}`
- Response: `{"jsonrpc":"2.0","id":1,"result":{"message":"OK"}}`

---

## Build từ mã nguồn

### Desktop (Windows / Linux / macOS)
```bash
npm install
npm run build
cd src-tauri
cargo build --release
```

### Android Companion App (`mobile-android/`)
```bash
cd mobile-android
./gradlew assembleRelease
```
Hoặc push tag `v*` lên GitHub để GitHub Actions ([.github/workflows/release.yml](./.github/workflows/release.yml)) tự động build Desktop & Android APK.

### Kiểm tra tuân thủ giấy phép Rust (`cargo-deny`)
```bash
cd src-tauri
cargo deny check licenses
```

---

## Cập nhật v2.1.6

- **Cập nhật trong ứng dụng:** Desktop tự kiểm tra bản mới khi mở app và có thẻ "Cập nhật phần mềm" trong Cài đặt (tải bộ cài đúng hệ điều hành, xác minh SHA-256, mở bộ cài). Android có nút kiểm tra cập nhật, tự tải APK và mở trình cài đặt. Bản phát hành kèm `SHA256SUMS.txt`.
- **Sửa giao diện chồng chéo:** Ô nhập/ô chọn không còn tràn sang cột bên cạnh (thẻ Web App, form Thêm camera, thẻ cloud).

---

## Cập nhật v2.1.5

- **Web App an toàn mặc định:** Tắt mặc định; bật mà chưa đặt PIN Admin/Viewer thì chỉ nghe `127.0.0.1`, đặt PIN mới mở LAN/tunnel. Viewer theo nguyên tắc deny-by-default (chỉ xem/PTZ theo quyền), webhook bắt buộc secret.
- **Bảo mật dữ liệu:** PIN lưu dạng hash có salt, bỏ PIN mặc định `1234`, mật khẩu camera/NVR và cấu hình mã hoá khi lưu bằng khoá trong OS keyring; token MCP dài 64 ký tự hex.
- **CSP Tauri** và thu hẹp phạm vi asset protocol; vá XSS tên camera/sự kiện trên PWA và Web App nhúng.
- **CI pull request** (frontend + Rust test), bổ sung test SADP/parser/secret migration, khôi phục mutex poisoned thay vì panic.
- **Hiệu năng & cấu trúc:** Code-splitting theo màn hình (bundle chính ~363 kB), tách file lớn, icon app bung tràn viền hết khung trắng, Android tắt backup + minify bản release.
- **Ma trận kiểm thử phần cứng thật:** `docs/HARDWARE_TEST_MATRIX.md`.

---

## Cập nhật v2.1.4

- **SNMPv2c (`RFC 3621` `POWER-ETHERNET-MIB`) & Auto-Watchdog PoE (`drivers/snmp.rs`, `field_tools.rs`):** Tự reset cổng PoE khi camera mất phản hồi TCP theo ngưỡng lỗi, có cooldown & giới hạn số lần/giờ để tránh lặp vô hạn khi đứt cáp; fallback SNMP khi Switch không hỗ trợ HTTP/TSP.
- **Quét XMEye UDP `34569` & UNV LAPI (`sadp.rs`, `NativeSadpEngine.kt`, `drivers/unv_lapi.rs`):** Hỗ trợ dò thiết bị Xiongmai/XMEye qua broadcast UDP `34569` (`NetWork.NetCommon`) trên cả PC và Android; thêm driver thuần Rust cho Uniview LAPI (`/LAPI/V1.0/...`).
- **ONVIF SOAP ghi cấu hình (`onvif.rs`):** Bổ sung `SetNetworkInterfaces`, `SetNetworkProtocols`, `SetNTP` + `SetSystemDateAndTime` làm fallback đổi IP/cổng/NTP chuẩn ONVIF.
- **Quản trị đầu thu nâng cao & tự chữa pin CMOS:** Tắt còi bíp (Buzzer), đọc System Log, đọc/ghi Encode (Codec/Bitrate), danh sách User, sao lưu cấu hình (Backup) qua ISAPI/CGI/DVRIP; kiểm tra định kỳ lệch giờ / pin CMOS và tự đồng bộ + bật NTP. Bổ sung form ghi **DDNS / XVR IP↔Analog / OSD / Tắt còi / Encode / Log** trên app Android.
- **Adapter UI dùng chung (`pwa/cctv-shared.js`, `scripts/sync_shared_ui.sh`):** Hợp nhất tiện ích thoát XSS, tính ổ cứng/PoE, phiên đăng nhập và backup JSON giữa PWA, LAN Web App và Android Assets.
- **Tách quyền Viewer / Admin & bỏ `?pin=` trên URL (`web_server.rs`, `models.rs`, `pwa/index.html`):** Đăng nhập qua `POST /api/auth/login` nhận session token (`Authorization: Bearer` + cookie `HttpOnly; SameSite=Lax`); chặn quyền `403` đối với Viewer trên mọi API ghi/reset/format.
- **Topology thật & Rollback cấu hình:** API lưu liên kết `Camera ↔ Cổng Switch PoE ↔ Kênh NVR` (`/api/field/topology`) và snapshot tự động trước khi ghi cấu hình đầu thu để khôi phục nhanh (`/api/field/snapshots`, `/api/field/rollback`).

---

## Tuyên bố Pháp lý & Nhãn hiệu (Legal & Trademark Notice)

- **CCTV Manager** phát hành theo giấy phép **GNU General Public License v3.0 (`GPL-3.0-or-later`)** — xem [LICENSE](./LICENSE) và [THIRD_PARTY_LICENSES.md](./THIRD_PARTY_LICENSES.md).
- Liên hệ cấp phép thương mại riêng (**Commercial / OEM Dual-License**): `duyhien94k@gmail.com`.
- Các nhãn hiệu **Hikvision, HiLook, Dahua, KBVision, IMOU, EZVIZ, TP-Link, Tapo, Danale, Zesic, J-Tech, ZOSI, XMEye, Uniview, ONVIF** thuộc quyền sở hữu của các chủ sở hữu tương ứng.
- Dự án là phần mềm mã nguồn mở độc lập, **không liên kết, không đại diện và không được bảo trợ** bởi bất kỳ hãng sản xuất camera nào kể trên.
- Dự án **không phân phối** bất kỳ SDK, DLL, khóa bí mật (AppSecret) hay phần mềm độc quyền nào của nhà sản xuất (bao gồm gói Microsoft HEVC Store). Mọi kết nối Cloud hoạt động theo cơ chế **BYOK (Bring Your Own Key)** do người dùng tự đăng ký.
