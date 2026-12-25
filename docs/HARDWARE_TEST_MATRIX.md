# Ma trận kiểm thử phần cứng thật (Hardware Test Matrix)

Tài liệu này ghi lại thiết bị thật đã được kiểm chứng với CCTV Manager.
Mục tiêu: phân biệt rõ tính năng **đã chạy trên phần cứng thật** với tính
năng mới chỉ có trong code, để người dùng và kỹ thuật viên biết mức độ tin
cậy trước khi triển khai tại công trình.

> Trạng thái khởi tạo (2026-12-21): mọi dòng đều là **Chưa kiểm chứng**.
> Chỉ đổi trạng thái khi đã test trên thiết bị thật và ghi đủ thông tin
> theo mẫu ở cuối tài liệu. Không suy diễn kết quả từ hãng/model tương tự.

## Ký hiệu trạng thái

| Ký hiệu | Ý nghĩa |
|---|---|
| ⬜ Chưa kiểm chứng | Chưa test trên phần cứng thật |
| ✅ Đạt | Đã test, đạt tiêu chí ở mục Quy trình |
| ⚠️ Đạt có lưu ý | Dùng được nhưng có giới hạn (ghi rõ ở cột Ghi chú) |
| ❌ Không đạt | Đã test và lỗi (kèm link issue/log) |

## 1. Camera IP

| Hãng / dòng | Model đã test | Firmware | Giao thức | Live SD | Live HD/H.265 | PTZ/Preset | Snapshot | Đàm thoại 2 chiều | Xem lại thẻ SD | SADP/đổi IP | Trạng thái |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Hikvision | | | ISAPI | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| HiLook | | | ISAPI | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| EZVIZ (LAN) | | | ISAPI/RTSP | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Dahua | | | HTTP CGI | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| KBVision | | | HTTP CGI | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| IMOU (LAN) | | | HTTP CGI/DHIP | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Danale / Zesic / J-Tech / ZOSI (Hi3510/CamHi) | | | Hi3510 CGI | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| XMEye / iCSee (DVRIP 34567) | | | DVRIP/go2rtc | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| TP-Link Tapo | | | RTSP | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | — | ⬜ Chưa kiểm chứng |
| ONVIF phổ thông (hãng khác) | | | ONVIF SOAP | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |

## 2. Đầu ghi NVR/DVR/XVR

| Hãng / dòng | Model đã test | Firmware | Số kênh | Thêm kênh vào Live | Đồng bộ giờ/NTP | Đọc HDD | DDNS | Đổi XVR IP/Analog | Reboot từ app | Backup cấu hình | Trạng thái |
|---|---|---|---|---|---|---|---|---|---|---|---|
| Hikvision NVR | | | | ⬜ | ⬜ | ⬜ | ⬜ | — | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Dahua NVR/XVR | | | | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| KBVision DVR/NVR | | | | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| XMEye DVR | | | | ⬜ | ⬜ | ⬜ | ⬜ | — | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Đầu ghi đời cũ (IE ActiveX) | | | | ⬜ | — | — | — | — | — | — | ⬜ Chưa kiểm chứng |

## 3. Switch PoE

| Hãng / dòng | Model đã test | Firmware | Đọc trạng thái cổng | Reboot PoE từng cổng | Watchdog PoE | Đọc cloud/PoE budget | Trạng thái |
|---|---|---|---|---|---|---|---|
| Dahua CS4xxx/TS | | | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Hikvision PoE switch | | | ⬜ | ⬜ | ⬜ | ⬜ | ⬜ Chưa kiểm chứng |
| Switch PoE phổ thông (chỉ ping) | | | ⬜ | — | — | — | ⬜ Chưa kiểm chứng |

## 4. Nền tảng & quy mô

| Hạng mục | Cấu hình đã test | Tiêu chí | Kết quả | Trạng thái |
|---|---|---|---|---|
| Live Wall 16 kênh H.264 | | 30 phút không rớt hình, CPU/RAM ghi rõ | | ⬜ Chưa kiểm chứng |
| Live Wall 35 kênh | | 30 phút không rớt hình | | ⬜ Chưa kiểm chứng |
| Live Wall 64 kênh | | 30 phút không rớt hình | | ⬜ Chưa kiểm chứng |
| H.265 qua FFmpeg NVENC | | Mở HD < 2 giây, GPU load ghi rõ | | ⬜ Chưa kiểm chứng |
| H.265 qua QuickSync/AMF/DXVA2 | | Mở HD < 2 giây | | ⬜ Chưa kiểm chứng |
| H.265 native mpv | | 0% chuyển mã, mở HD < 2 giây | | ⬜ Chưa kiểm chứng |
| Ghi hình 24/7 + mất điện | | File fMP4 phát lại được tới sát thời điểm mất điện | | ⬜ Chưa kiểm chứng |
| Web App LAN + PIN (điện thoại) | | Đăng nhập Admin/Viewer, Viewer không gọi được API quản trị | | ⬜ Chưa kiểm chứng |
| Android SADP/DHIP/ONVIF | | Quét thấy thiết bị xuyên lớp mạng | | ⬜ Chưa kiểm chứng |
| MCP server + AI agent | | `camera_status/snapshot/ptz` với Bearer token | | ⬜ Chưa kiểm chứng |

## Quy trình test một thiết bị

1. Ghi model, firmware, IP, giao thức và phiên bản CCTV Manager.
2. Thêm thiết bị bằng quét SADP (nếu có) rồi thêm thủ công; cả hai đường
   đều phải ra hình.
3. Live SD 5 phút, chuyển HD/H.265 5 phút, chụp snapshot, PTZ đủ 8 hướng
   + preset (nếu có), đàm thoại 2 chiều (nếu có loa/mic).
4. Ghi hình 10 phút, xem lại, xuất clip bằng chứng và kiểm tra SHA-256.
5. Ngắt mạng thiết bị 1 phút rồi cắm lại: app phải tự hồi hình không cần
   khởi động lại.
6. Với NVR/switch: chạy từng thao tác quản trị trong bảng, xác nhận thay
   đổi có hiệu lực thật trên thiết bị (không chỉ báo thành công trên app),
   và thử rollback snapshot nếu thao tác có hỗ trợ.
7. Điền kết quả từng ô ✅/⚠️/❌ kèm ghi chú; lỗi thì mở issue kèm log và
   link vào cột Ghi chú.

## Mẫu ghi kết quả

```text
Ngày test: YYYY-MM-DD
Người test:
CCTV Manager: vX.Y.Z (commit ...)
Thiết bị: <hãng> <model>, firmware <...>, IP <...>
Máy chạy app: <CPU/GPU/RAM/OS>
Kết quả từng mục: <liệt kê>
Ghi chú / giới hạn / link issue:
```
