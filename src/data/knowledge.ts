export interface KnowledgeArticle {
  id: string;
  title: string;
  summary: string;
  category: string;
  read_time: string;
  published_at: string;
  content: string;
}

export const KNOWLEDGE_CATEGORIES = [
  "Tất cả",
  "Tổng quan & GPLv3",
  "H.265 / HEVC & Hiệu năng",
  "Giao thức & Tự dò",
  "Giám sát & PTZ",
  "Hạ tầng & Thi công",
  "NVR, PWA, Android & MCP",
  "Ghi hình & Xem lại",
  "AI & Cảnh báo",
  "Hệ thống & Bảo trì",
];

export const KNOWLEDGE_ARTICLES: KnowledgeArticle[] = [
  {
    id: "guide-01-arch-gplv3",
    title: "Kiến trúc CCTV Manager (Tauri v2 · Rust), Phân quyền Phiên bản & Giấy phép GPLv3",
    summary:
      "Lõi Rust Tauri v2 không giới hạn số camera/đầu ghi, hỗ trợ tự đóng gói 3 phiên bản Operator / Manager / Administrator và tách ly hoàn toàn Plugin theo chuẩn GPLv3.",
    category: "Tổng quan & GPLv3",
    read_time: "4 phút đọc",
    published_at: "2026-12-20",
    content:
      "CCTV Manager sử dụng lõi Rust Tauri v2 kết hợp WebView2 gốc (chế độ GUI không mở cửa sổ đen) và cơ sở dữ liệu SQLite WAL FTS5.\n\n• Không giới hạn tổng số camera, đầu thu NVR/DVR hay Switch PoE lưu trữ trong hệ thống.\n• Giao diện Cyber-Radar hỗ trợ 3 chế độ: Tự động theo Windows (Auto), Sáng (Light) và Tối (Dark) cùng bộ logo song bản.\n• Tự đóng gói Phiên bản theo Quyền (Cài đặt → Phân quyền & Phiên bản): xuất nhanh bản Operator (Chỉ xem), Manager (Xem lại + PTZ) hoặc Administrator (Toàn quyền) — tự động ẩn các mô-đun ngoài quyền để gọn nhẹ và an toàn.\n• Phát hành theo giấy phép GNU GPLv3 (GPL-3.0-or-later), bảo vệ mã nguồn mở và hỗ trợ Dual-License thương mại (duyhien94k@gmail.com).",
  },
  {
    id: "guide-02-hevc-dual-engine",
    title: "Tăng tốc H.265 / HEVC 2 Hướng (FFmpeg Đa-GPU mặc định & Native mpv 0% chuyển mã)",
    summary:
      "Xem mượt camera H.265/4K trên mọi máy Windows không cần mua Microsoft HEVC Store: Hướng 1 (FFmpeg Đa-GPU) bật mặc định, Hướng 2 (Native mpv) tùy chọn cho 16–64 cam 4K.",
    category: "H.265 / HEVC & Hiệu năng",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "Ghi hình 24/7 luôn giữ nguyên luồng H.265 gốc (-c:v copy) để tiết kiệm ~50% ổ cứng và ~0% CPU. Riêng hiển thị trực tiếp, tab Plugin cung cấp 2 hướng tăng tốc sạch bản quyền GPLv3:\n\n1. HƯỚNG 1 — FFmpeg Đa-GPU (Bật mặc định · Khuyên dùng 1–16 camera):\n• Tự động cấu hình phần cứng NVIDIA CUDA (h264_nvenc), Intel QuickSync (h264_qsv), AMD AMF (h264_amf), Windows DXVA2/MF (h264_mf) và Linux VA-API (h264_vaapi).\n• Luồng HD tự mở thẳng WebSocket MSE (avc1 + mp4a) trong ~1 giây kèm âm thanh AAC gốc; luồng SD dùng WebRTC siêu mượt < 0.5 giây.\n• Hoạt động đồng bộ trên mọi máy Windows (không cần mua HEVC Store), Web App PWA và Android.\n\n2. HƯỚNG 2 — Native GPU Player mpv (Tùy chọn cho Kỹ thuật viên triển khai 16–64 cam H.265 4K):\n• Vào tab Plugin → Tăng tốc Giải mã H.265 / HEVC → bấm 'Tải & Cài mpv tự động' (~35 MB, GPLv2+/LGPL từ GitHub Releases) rồi bấm 'Bật Hướng 2 (Kỹ thuật)'.\n• Giải mã cứng trực tiếp H.265/4K/8MP bằng GPU (D3D11VA / NVDEC / VAAPI) với 0% chuyển mã.\n• Khi bật Hướng 2, tab Giám sát hiện thêm nút 'Native H.265 Wall' (mở lưới tường video tối đa 16 cửa sổ GPU), nút đóng tất cả cửa sổ Native và nút nhanh 'MPV' trên từng ô camera.\n\n3. TỐI ƯU CHẠY 24/7 (ECO MODE):\n• Tự động tạm dừng giải mã video khi thu nhỏ xuống khay hệ thống hoặc khóa màn hình (giải phóng GPU/RAM).\n• Tự động cắt bộ đệm MSE mỗi 6 giây và xoay vòng kết nối so le mỗi 4 giờ chống rò rỉ bộ nhớ.",
  },
  {
    id: "guide-03-native-drivers",
    title: "Driver giao thức gốc không cần ONVIF (ISAPI, Dahua CGI, Danale/Zesic, DVRIP, Tapo) & Camera đa mắt",
    summary:
      "Tự dò giao thức & đường dẫn RTSP bằng Rust thuần, hỗ trợ nhận diện camera đa mắt (2–3 ống kính) cùng lúc cho Hikvision, Dahua/IMOU/KBVision, Danale, XMEye và Tapo.",
    category: "Giao thức & Tự dò",
    read_time: "6 phút đọc",
    published_at: "2026-12-20",
    content:
      "Trong hộp thoại Thêm/Sửa camera, nhấn 'Tự dò giao thức (Không cần ONVIF)' để lõi Rust tự động quét:\n1. Giao thức HTTP gốc (Digest Auth SHA-256/MD5): Hikvision ISAPI (/ISAPI/...), Dahua/KBVision/IMOU HTTP CGI (/cgi-bin/...), Hi3510/Danale OEM CGI.\n2. Cổng hãng TCP: 37777 (Dahua/IMOU/KBVision), 8000 (Hikvision/HiLook), 34567 (XMEye/iCSee/OEM DVRIP qua dvrip:// của go2rtc), 2020 (TP-Link Tapo).\n3. Tự nhận diện Camera đa mắt (2–3 ống kính): tự kiểm tra channel=1, 2, 3 (Dahua/IMOU) hoặc 101/201/301 (Hikvision) và cho phép thêm hàng loạt từng mắt camera chỉ bằng 1 chạm.\n4. Bộ dò RTSP DESCRIBE tự kiểm tra Main/Sub cho IMOU/Dahua, Hikvision, EZVIZ, Danale/Zesic (/11 & /12, /live/ch00_0, /ucast/11), Tapo (/stream1 & /stream2) và Uniview.\n\nLưu ý IMOU Wi-Fi: Nhập đúng Safety Code in trên tem camera; nếu chưa nhập, trình tự dò vẫn nhận diện cổng 37777 & RTSP 554 (401) để nhắc bạn nhập mật khẩu.",
  },
  {
    id: "guide-04-infra-ie-poe",
    title: "Quản lý Hạ tầng (Camera · Đầu thu NVR/DVR · Switch PoE) & Chế độ IE 32-bit ActiveX",
    summary:
      "Quản lý tập trung toàn bộ thiết bị công trình ngay từ Trang chủ, mở đầu thu đời cũ bằng chế độ IE ActiveX và khởi động lại cổng PoE từ xa.",
    category: "Hạ tầng & Thi công",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "Tại Trang chủ → nhóm 'Giám sát & Kiểm soát' có 3 biểu tượng quản trị hạ tầng chuyên biệt:\n\n1. Đầu thu NVR/DVR (hỗ trợ tới 256 kênh/đầu ghi):\n• Quản lý thông số HTTP/RTSP/SDK, kiểm tra trạng thái sống, đồng bộ thời gian NTP và khởi động lại đầu thu không cần trình duyệt.\n• Khắc phục đầu thu cũ cần IE ActiveX: Nút 'Mở IE Mode' hỗ trợ khởi chạy Internet Explorer 32-bit COM (InternetExplorer.Application) hoặc Microsoft Edge IE Mode (--ie-mode-file-url), kèm nút mở nhanh Internet Options (ActiveX Security) trên Windows 10/11.\n\n2. Switch PoE:\n• Lưu sơ đồ đấu nối từng cổng (ghi chú camera/uplink gắn trên từng port), kiểm tra trạng thái trực tuyến và ngân sách công suất PoE.\n• Hỗ trợ khởi động lại nguồn PoE từ xa từng cổng (Managed Switch Hikvision ISAPI / Dahua CGI) hoặc mở nhanh giao diện Web quản trị Switch.",
  },
  {
    id: "guide-05-field-sadp-tools",
    title: "Bộ Công cụ Kỹ thuật viên Thi công (6 công cụ) & SADP Tools Đa hãng xuyên lớp mạng",
    summary:
      "Tính ổ cứng/băng thông, PoE/sụt áp dây, quét 11 cổng CCTV/Ping, tính FOV & DORI, xuất biên bản bàn giao A4 và quét đổi IP hàng loạt qua SADP/DHIP/ONVIF.",
    category: "Hạ tầng & Thi công",
    read_time: "6 phút đọc",
    published_at: "2026-12-20",
    content:
      "Cả 2 bộ công cụ kỹ thuật đều tích hợp đồng bộ trên Desktop, Mobile PWA và Ứng dụng Android:\n\n1. BỘ CÔNG CỤ THI CÔNG (6 Tiện ích hiện trường):\n• Tính Dung lượng Ổ cứng & Băng thông mạng theo chuẩn nén H.264 / H.265 / H.265+.\n• Tính Ngân sách PoE & Sụt áp cáp nguồn 12V DC / 48V PoE theo tiết diện dây đồng (AWG / mm²).\n• Quét mạng & Kiểm tra đường truyền: quét song song 11 cổng CCTV thông dụng, dò dải IP LAN và đo Ping / độ trễ / tỷ lệ rớt gói.\n• Tính góc kính (Lens FOV) & khoảng cách nhận diện chuẩn IEC 62676-4 (DORI: Detect · Observe · Recognize · Identify).\n• Xuất Biên bản Nghiệm thu & Bàn giao công trình khổ A4 (HTML/PDF in ngay) kèm checklist 10 hạng mục kỹ thuật.\n• Bảng tra cứu nhanh RTSP URL & cổng mặc định các hãng.\n\n2. SADP TOOLS ĐA HÃNG (Clean-Room UDP Multicast):\n• Quét xuyên lớp mạng đồng thời trên mọi card mạng với 3 giao thức: Hikvision SADP (UDP 37020), Dahua/KBVision/IMOU DHIP (UDP 37810) và ONVIF WS-Discovery (UDP 3702).\n• Đổi IP đơn lẻ hoặc đổi IP tăng dần hàng loạt (Batch IP), Kích hoạt thiết bị mới (Activate), xuất tệp ResetPassword_<SN>.xml (EncryptString), xuất bảng CSV và thêm 1 chạm vào CCTV Manager.",
  },
  {
    id: "guide-06-live-toolbar",
    title: "Giám sát tới 64 ô (8×8), Sidebar tự co giãn, Thanh công cụ 10 nút & PTZ Auto-Patrol",
    summary:
      "Lưới 1 đến 64 ô, Sidebar tự thu gọn khi cửa sổ nhỏ, thanh điều khiển nổi 10 chức năng (âm thanh, mic 2 chiều, SUB/HD, FIT/FILL, MPV, PTZ) và tuần tra PTZ tự động.",
    category: "Giám sát & PTZ",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "• Sidebar thông minh: Trang chủ luôn hiện đầy đủ icon + chữ; các tab khác (kể cả Giám sát) hiển thị đầy đủ ở kích thước bình thường và tự thu gọn thành cột icon khi kéo nhỏ cửa sổ (< 1280px).\n• Trên mỗi ô camera khi rê chuột sẽ hiện thanh công cụ nổi:\n  1. Chụp ảnh nhanh (.jpg)\n  2. Ghi hình nhanh (nhấp nháy đỏ khi REC)\n  3. Bật/tắt âm thanh trực tiếp (hỗ trợ AAC gốc trên WebSocket MSE)\n  4. Mic đàm thoại 2 chiều (WebRTC backchannel qua go2rtc)\n  5. SUB / HD: chuyển riêng luồng SD ↔ HD cho ô đó\n  6. MPV (khi bật Hướng 2): mở riêng kênh đó bằng trình phát Native GPU 0% chuyển mã\n  7. FIT / FILL: giữ tỷ lệ khung hình hoặc lấp đầy ô\n  8. Xem lại nhanh: chuyển thẳng sang tab Xem lại đúng camera\n  9. PTZ trực tiếp: mở bàn phím xoay 8 hướng + Zoom + Home ngay trên video\n  10. Toàn màn hình ô & Đóng kênh.\n• Cột PTZ bên phải hỗ trợ la bàn 8 hướng, Zoom/Focus, lưu & gọi Preset 1–8 và lập lịch Tuần tra PTZ tự động (Auto-Patrol).",
  },
  {
    id: "guide-07-external-plugins",
    title: "Danh mục Bộ SDK Hãng & Công cụ Media (Hướng dẫn tự tìm & cài đặt theo từng OS)",
    summary:
      "Danh sách tên chính xác các bộ SDK độc quyền (Hikvision HCNetSDK, Dahua NetSDK, Tapo, EZVIZ/Danale) và công cụ Media (go2rtc, FFmpeg, mpv) tuân thủ GPLv3.",
    category: "Giao thức & Tự dò",
    read_time: "6 phút đọc",
    published_at: "2026-12-20",
    content:
      "Vì CCTV Manager phát hành theo giấy phép GNU GPLv3, phần mềm không đóng gói sẵn tệp SDK độc quyền của các hãng camera. Bạn có thể dùng driver gốc tích hợp sẵn trong lõi hoặc tự đặt SDK chính hãng vào thư mục sdk/:\n\n1. HIKVISION / HILOOK (Device Network SDK — HCNetSDK):\n• Từ khóa chính hãng: \"Hikvision Device Network SDK\" (khuyên dùng v6.1.9.48+).\n• Windows x64: HCNetSDK.dll, HCCore.dll, PlayCtrl.dll và thư mục HCNetSDKCom\\.\n• Linux x64 / ARM64: libhcnetsdk.so, libHCCore.so, libPlayCtrl.so và HCNetSDKCom/.\n• Vị trí đặt: Tab Plugin → 'Thư mục SDK hãng' → sdk/hikvision/.\n\n2. DAHUA / IMOU / KBVISION (General NetSDK):\n• Từ khóa chính hãng: \"Dahua General NetSDK\" (khuyên dùng v3.057+).\n• Windows x64: dhnetsdk.dll, dhconfigsdk.dll, avnetsdk.dll, dhplay.dll, Infra.dll, StreamConvertor.dll.\n• Linux x64: libdhnetsdk.so, libdhconfigsdk.so, libavnetsdk.so, libStreamConvertor.so.\n• Vị trí đặt: Tab Plugin → 'Thư mục SDK hãng' → sdk/dahua/.\n\n3. TP-LINK TAPO / DANALE / ZESIC / EZVIZ:\n• Tapo: Tạo 'Camera Account' trong app Tapo điện thoại → dùng RTSP (/stream1, /stream2) + ONVIF 2020 hoặc cầu nối KLAP trong tab Plugin.\n• EZVIZ / Danale: Dùng Verification Code trên tem camera hoặc cầu nối P2P JSON-RPC 2.0.\n\n4. CÔNG CỤ MEDIA (Tự tải trong tab Plugin hoặc đặt vào bin/):\n• go2rtc (MIT — AlexxIT/go2rtc): Bấm 'Tải & Cài go2rtc' tự động trong tab Plugin.\n• FFmpeg & FFprobe (LGPL/GPLv3 — BtbN FFmpeg-Builds): Đặt vào bin/ để kích hoạt Hướng 1 (Đa-GPU) và ghi hình fMP4.\n• Native GPU Player mpv (GPLv2+/LGPL — shinchiro/mpv-winbuild-cmake): Bấm 'Tải & Cài mpv tự động' trong tab Plugin để kích hoạt Hướng 2 (0% chuyển mã 16–64 cam H.265 4K).\n\n5. LƯU Ý CHO macOS:\n• Hikvision và Dahua không phát hành NetSDK cho macOS (.dylib), nhưng CCTV Manager vẫn chạy đầy đủ bằng driver Rust thuần (ISAPI, Dahua CGI, DVRIP, Hi3510, ONVIF/RTSP) kết hợp go2rtc, FFmpeg và mpv (brew install ffmpeg mpv).",
  },
  {
    id: "guide-08-webapp-android-mcp",
    title: "Web App (Mobile PWA), Ứng dụng Android Native, MCP Server & VPN Tailscale/WireGuard",
    summary:
      "Giám sát, PTZ và chạy SADP/Thi công trên điện thoại qua Mobile PWA (:8088) hoặc Android App Kotlin, kết nối AI Agent qua MCP Bearer Token và Cloud BYOK.",
    category: "NVR, PWA, Android & MCP",
    read_time: "6 phút đọc",
    published_at: "2026-12-20",
    content:
      "• Mobile PWA (:8088): Chạy máy chủ HTTP tích hợp ngay trong app, đồng bộ giao diện Cyber-Radar, hỗ trợ mã PIN, xem Live HD/SD, PTZ, Công cụ Thi công và SADP Tools trực tiếp trên Safari iOS & Chrome Android qua LAN hoặc VPN.\n• Ứng dụng Android Native (thư mục mobile-android/): Viết bằng Kotlin tích hợp động cơ Native Android SADP/DHIP/ONVIF Multicast chạy độc lập ngoài hiện trường (không cần PC), có sẵn workflow GitHub Actions tự biên dịch file APK.\n• MCP Server (127.0.0.1:3840/mcp): Hỗ trợ nút 'Tạo token mới' ngẫu nhiên an toàn, sao chép JSON cấu hình AI Agent với 3 công cụ: camera_status, camera_snapshot và camera_ptz.\n• Cloud BYOK & Quota thông minh: Hỗ trợ IMOU OpenAPI, EZVIZ, Hik-Connect, DMSS, Xiaomi với cơ chế cache token, batching và webhook giảm quota API; tích hợp chẩn đoán sống Tailscale, WireGuard và bảng định tuyến IPv4.",
  },
  {
    id: "guide-09-recording-playback",
    title: "Ghi hình fMP4 chống mất điện, Xem lại thẻ nhớ SD Camera & Xuất clip chứng cứ SHA-256",
    summary:
      "Ghi phân đoạn fMP4 không re-encode siêu nhẹ CPU, xem lại lịch sử lưu trên thẻ nhớ SD của camera (IMOU/Dahua/Hikvision/ONVIF) và xuất clip chứng cứ kèm mã băm SHA-256.",
    category: "Ghi hình & Xem lại",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "• Ghi hình PC dùng ffmpeg -c:v copy kèm cờ movflags=+frag_keyframe+empty_moov+default_base_moof nên video không bị hỏng khi mất điện đột ngột.\n• Smart Storage tự xoay vòng ổ cứng theo giới hạn GB hoặc số ngày lưu giữ, luôn bảo vệ các đoạn đã Khóa bằng chứng.\n• Xem lại thẻ nhớ SD trên Camera: Chuyển nguồn sang 'Thẻ nhớ Camera (SD)' trong tab Xem lại để dò và phát trực tiếp các đoạn ghi chuyển động lưu trên thẻ nhớ (hỗ trợ Dahua/IMOU CGI mediaFileFind, Hikvision ISAPI ContentMgmt/search và ONVIF Profile G).\n• Hỗ trợ tìm kiếm ngữ nghĩa FTS5 tiếng Việt, đồng bộ 4 kênh (2×2), che mờ riêng tư và xuất clip MP4 kèm mã kiểm chứng SHA-256.",
  },
  {
    id: "guide-10-ai-telegram-gemini",
    title: "AI An ninh Cục bộ (YOLOX + Pose 33 khớp), ROI/Tripwire, Telegram /pair & Gemini Vision",
    summary:
      "Cài đặt tùy chọn Plugin AI cục bộ chạy GPU DirectML, vẽ vùng cấm ROI/Tripwire, ghép nối Telegram bằng /pair trong 30 giây và phân tích Gemini AI 2 tầng.",
    category: "AI & Cảnh báo",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "1. Plugin AI Cục bộ (Tab Plugin): Bấm 'Tải & Cài đặt Plugin AI' (~9.2 MB, Apache-2.0) để tải YOLOX Nano (nhận diện Người/Phương tiện tăng tốc DirectML) và MediaPipe Pose (33 khớp xương phát hiện té ngã).\n2. Tab AI An ninh: Chọn camera → Làm mới khung hình → vẽ Vùng cấm (Polygon), Vạch vượt rào (Tripwire) hoặc Vùng riêng tư (Privacy Mask) rồi lưu.\n3. Tab Cảnh báo: Nhập Bot Token từ @BotFather → Xác minh getMe → Tạo mã /pair 6 ký tự → gửi /pair <MÃ> cho bot trên Telegram → Kiểm tra ghép nối.\n4. Răn đe chủ động & Gemini: Nhập Gemini API Key (BYOK) để phân tích sự kiện 2 tầng bằng tiếng Việt và tự động kích hoạt còi hú, đọc TTS tiếng Việt hoặc bật cửa sổ Spot Monitor.",
  },
  {
    id: "guide-11-tray-backup-troubleshoot",
    title: "Khay hệ thống (Tray), Sao lưu .firecfg & Xử lý lỗi thường gặp",
    summary:
      "Tùy chọn hành vi nút X, tự khởi động ẩn cùng Windows, sao lưu toàn bộ cấu hình sang máy mới (.firecfg) và xử lý nhanh sự cố luồng, PTZ hay quyền micro.",
    category: "Hệ thống & Bảo trì",
    read_time: "5 phút đọc",
    published_at: "2026-12-20",
    content:
      "• Khay hệ thống & Khởi động (Cài đặt): Tùy chọn khi bấm nút X (Luôn hỏi / Thu nhỏ khay hệ thống / Tắt hẳn), bật Khởi động cùng Windows (hiện cửa sổ hoặc chạy ẩn nền 24/7).\n• Sao lưu & Chuyển máy: Xuất toàn bộ camera, NVR, Switch PoE, E-Map và cấu hình ra 1 tệp .firecfg (JSON), hoặc chạy PRAGMA integrity_check kiểm tra toàn vẹn SQLite.\n• Xử lý nhanh:\n  - Màn hình đen khi xem HD (H.265): Kiểm tra ffmpeg.exe trong tab Plugin (Hướng 1 tự dùng GPU CUDA/QSV/AMF/DXVA2 chuyển H.265 → H.264-MSE); nếu dùng nhiều cam 4K có thể cài và bật Hướng 2 (Native mpv).\n  - Tự dò báo 401: Nhập đúng tài khoản và Mật khẩu / Safety Code trên tem camera rồi bấm Tự dò lại.\n  - Không nghe tiếng / không nói được mic: Bật nút Loa trên ô camera và kiểm tra quyền Microphone trong Windows Privacy Settings.\n\n• Tuyên bố pháp lý (GPLv3): CCTV Manager phát hành theo GNU GPLv3 (GPL-3.0-or-later) — duyhien94k@gmail.com. Dự án độc lập, không liên kết và không phân phối SDK độc quyền của các hãng camera.",
  },
];
