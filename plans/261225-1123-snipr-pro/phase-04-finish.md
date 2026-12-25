# Phase 04: Ghim, khay, hoàn thiện
Status: pending

## Task 4.1: Ghim ảnh
- Tier: standard | Batch: 1
- Read: mockup mục 4, `src/platform/window.rs`
- Modify: `src/ui/pin.rs`, `src/ui/popup.rs`, `src/ui/editor.rs`, `src/app.rs`
- Steps:
  1. Cửa sổ không viền, luôn trên cùng; nút Ghim ở popup và cửa sổ sửa (bản đã `flatten`).
  2. Kéo để dời; lăn chuột đổi cỡ; `Ctrl` + lăn đổi độ mờ; bấm đúp, `Esc` hoặc nút đóng để bỏ. Giới hạn cỡ và độ mờ có test.
- Verify: CHECK; thử tay với 3 ảnh ghim cùng lúc.
- [ ] Done

## Task 4.2: Cài đặt
- Tier: light | Batch: 1
- Modify: `src/settings.rs`, `src/platform/autostart.rs`
- Steps:
  1. File `%APPDATA%\snipr-pro\settings.ini` dạng `key=value`: màu, độ dày, bật `PrtScn`. File thiếu hoặc hỏng thì dùng mặc định; test cả hai.
  2. Khởi động cùng Windows bằng `HKCU\Software\Microsoft\Windows\CurrentVersion\Run`.
- Verify: `cargo test settings` -> pass; bật/tắt thấy khóa registry đổi theo.
- [ ] Done

## Task 4.3: Menu khay và ảnh gần đây
- Tier: standard | Batch: 2
- Modify: `src/recent.rs`, `src/platform/tray.rs`, `src/app.rs`, `src/ui/editor.rs`
- Steps:
  1. `recent.rs` giữ 5 `Document`; test: ảnh thứ 6 đẩy ảnh cũ nhất, không đẩy ảnh đang mở trong cửa sổ sửa.
  2. Menu đủ mục theo mockup mục 4; báo khi `PrtScn` bị app khác chiếm.
  3. Đóng cửa sổ sửa giữ chú thích; thoát app khi còn thay đổi chưa copy/lưu thì hỏi.
- Verify: CHECK; thử tay: đóng cửa sổ sửa rồi mở lại từ khay, chú thích còn nguyên.
- [ ] Done

## Task 4.4: Kiểm tra tổng và README
- Tier: standard | Batch: 3
- Modify: `README.md`
- Steps:
  1. Đo lại thời gian hiện lớp chọn, cỡ exe, RAM và CPU khi chờ; chụp 200 lần xem handle có tăng không.
  2. Cùng người dùng đi hết danh sách thử tay ở mục 8 của thiết kế, kể cả đổi tỉ lệ phóng một màn hình sang 125% và `PrtScn` khi cửa sổ admin đang focus.
  3. README: app là gì, phím tắt, cách build, giới hạn đã biết.
- Verify: CHECK; bảng kết quả đo và thử tay, ghi rõ mục nào chưa thử được.
- [ ] Done
