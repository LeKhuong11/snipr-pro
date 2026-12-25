# Phase 02: Popup và xuất ảnh
Status: pending

## Task 2.1: Lưu PNG
- Tier: light | Batch: 1
- Read: `src/platform/png.rs`
- Modify: `src/export.rs`, `src/platform/dialog.rs`
- Steps:
  1. Test trước: lưu ảnh nhỏ đè lên file lớn hơn -> nội dung file đúng bằng dữ liệu PNG mới, không dư byte nào.
  2. `save_png(path, &Image)`: tạo PNG trong bộ nhớ rồi `std::fs::write`.
  3. Hộp thoại lưu của Windows, tên mặc định `Snipr_YYYY-MM-DD_HH-MM-SS.png`; test hàm tạo tên.
- Verify: `cargo test export` -> pass.
- [ ] Done

## Task 2.2: Popup
- Tier: standard | Batch: 2
- Read: mockup mục 2, `src/platform/window.rs`, `src/platform/d2d.rs`
- Modify: `src/ui/popup.rs`, `src/ui/theme.rs`, `src/app.rs`
- Steps:
  1. `theme.rs`: bộ màu sáng/tối lấy từ mockup, đọc chế độ của Windows.
  2. Popup không cướp focus, nằm góc dưới bên phải vùng làm việc của màn hình vừa chụp, đúng tỉ lệ phóng của màn hình đó.
  3. Tự ẩn sau 6 giây, rê chuột vào thì dừng đếm; hàm đếm giờ thuần có test.
  4. Có ảnh nhỏ, kích thước, nút Lưu, nút đóng. Nút Ghim thêm ở phase 4. Copy lỗi thì ghi "Chưa copy được".
  5. Ẩn popup và gọi `DwmFlush` trước khi chụp tiếp.
- Verify: CHECK; thử tay: đang gõ trong app khác, chụp xong gõ tiếp được ngay; chụp liên tiếp không thấy popup trong ảnh.
- [ ] Done

## Task 2.3: Kéo ảnh ra ngoài
- Tier: standard | Batch: 3
- Modify: `src/platform/dragdrop.rs`, `src/temp_files.rs`, `src/ui/popup.rs`, `src/app.rs`
- Steps:
  1. Ghi PNG tạm vào `%TEMP%\snipr-pro\`; kéo bằng `SHCreateDataObject` và `SHDoDragDrop`.
  2. Xóa file tạm khi thoát và khi mở app; test: chỉ xóa trong đúng thư mục đó.
  3. Di chuột quá ngưỡng của Windows mới tính là kéo, dưới ngưỡng là bấm.
- Verify: CHECK; thử tay: thả vào thư mục, trình duyệt, Word, app chat.
- [ ] Done
