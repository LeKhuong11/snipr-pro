# Phase 03: Cửa sổ sửa ảnh
Status: pending

## Task 3.1: Mô hình chú thích
- Tier: standard | Batch: 1
- Read: `src/geometry.rs`, file thiết kế mục 3.3
- Modify: `src/annotation.rs`
- Steps:
  1. `enum Annotation`: Arrow, Line, Pen, Rect, Ellipse, Highlight, Redact, Text, Counter; kèm màu và độ dày.
  2. Hàm thuần: tìm chú thích dưới chuột, dời, đổi cỡ, đổi màu, khung bao, làm mượt nét bút.
  3. Test cho từng loại: chọn trúng/trượt, dời, đổi cỡ; ràng buộc `Shift` 45°, hình vuông, hình tròn.
- Verify: `cargo test annotation` -> pass.
- [ ] Done

## Task 3.2: Tài liệu và undo/redo
- Tier: standard | Batch: 2
- Read: `src/annotation.rs`, `src/image.rs`
- Modify: `src/document.rs`
- Steps:
  1. `Document`: ảnh gốc, danh sách chú thích, vùng cắt, ngăn undo/redo, cờ chưa lưu.
  2. Cắt ảnh chỉ lưu vùng cắt, để undo được.
  3. Test: undo/redo cho thêm, dời, đổi màu, xóa, cắt; sửa sau undo thì xóa nhánh redo; số thứ tự kế tiếp sau undo.
- Verify: `cargo test document` -> pass.
- [ ] Done

## Task 3.3: Che thông tin
- Tier: standard | Batch: 1
- Read: file thiết kế mục 4
- Modify: `src/redact.rs`
- Steps:
  1. Test trước:
     - Hai vùng khác nội dung nhưng cùng màu trung bình, cùng seed -> kết quả giống hệt từng byte.
     - Mọi điểm ảnh trong vùng đều bị thay; điểm ảnh ngoài vùng giữ nguyên.
     - Vùng tràn mép ảnh không lỗi.
  2. `mosaic(&mut Image, Rect, seed)`: màu mỗi ô = màu trung bình cả vùng cộng độ lệch ngẫu nhiên từ seed.
  3. `solid(&mut Image, Rect, Color)`.
  4. Seed sinh một lần khi tạo vùng che, để hoa văn không nhấp nháy khi vẽ lại.
- Verify: `cargo test redact` -> pass.
- [ ] Done

## Task 3.4: Gộp thành ảnh phẳng
- Tier: standard | Batch: 3
- Read: `src/document.rs`, `src/redact.rs`, `src/platform/d2d.rs`
- Modify: `src/platform/render.rs`
- Steps:
  1. `flatten(&Document) -> Result<Image>`: chép ảnh, che trước, vẽ các chú thích khác lên trên, rồi cắt.
  2. Dùng chung hàm vẽ với màn hình sửa để ảnh xuất ra giống những gì đang thấy.
  3. Test: vùng che đặt dưới highlight và chữ -> thay nội dung gốc dưới vùng che (cùng màu trung bình) mà PNG xuất ra không đổi.
- Verify: `cargo test` -> pass.
- [ ] Done

## Task 3.5: Cửa sổ và thanh công cụ
- Tier: standard | Batch: 4
- Read: mockup mục 3, `src/ui/theme.rs`
- Modify: `src/ui/editor.rs`, `src/ui/toolbar.rs`, `src/ui/icons.rs`, `src/app.rs`
- Steps:
  1. Bấm popup mở cửa sổ mới; mỗi ảnh một cửa sổ; nhỏ nhất vừa đủ thanh công cụ.
  2. 11 công cụ, 7 màu, 3 độ dày, undo/redo, tên và phím tắt khi rê chuột, dòng gợi ý ở thanh dưới.
  3. Zoom bằng `Ctrl` + lăn chuột quanh con trỏ; lăn chuột để cuộn; hàm đổi tọa độ màn hình/ảnh có test.
- Verify: CHECK; so với mockup ở nền sáng và nền tối.
- [ ] Done

## Task 3.6: Vẽ và sửa chú thích bằng chuột
- Tier: standard | Batch: 5
- Modify: `src/ui/editor.rs`, `src/ui/canvas.rs`
- Steps:
  1. Vẽ mọi loại trừ Text; giữ `Shift`; công cụ Chọn với 8 điểm kéo; `Delete`; đổi màu và độ dày của mục đang chọn.
  2. Công cụ Che có nút chuyển mosaic/tô đặc, mặc định mosaic.
  3. Cắt ảnh; `Ctrl+Z`, `Ctrl+Y`.
- Verify: CHECK; thử tay từng công cụ rồi undo hết và redo hết.
- [ ] Done

## Task 3.7: Chữ
- Tier: standard | Batch: 6
- Modify: `src/text_edit.rs`, `src/ui/canvas.rs`
- Steps:
  1. Logic soạn thảo thuần, có test: chèn, xóa lùi, mũi tên, chọn, xuống dòng, ký tự ngoài BMP, chuỗi `backspace` rồi chèn mà UniKey gửi.
  2. Nhận chữ từ `WM_CHAR`; `Esc` kết thúc; `Ctrl+C` copy chữ đang chọn; bấm đúp để sửa lại.
- Verify: CHECK; người dùng gõ thử bằng UniKey và EVKey, kiểu Telex và VNI.
- [ ] Done

## Task 3.8: Xuất ảnh và nhận ảnh có sẵn
- Tier: standard | Batch: 7
- Modify: `src/ui/editor.rs`, `src/platform/png.rs`, `src/platform/clipboard.rs`, `src/app.rs`
- Steps:
  1. `Enter`/`Ctrl+C`/nút Copy: `flatten` -> clipboard -> đóng. Copy lỗi thì báo và giữ cửa sổ. `Ctrl+S`: lưu. `Esc`: đóng.
  2. `Ctrl+V` và thả file ảnh: mở ảnh; cửa sổ đang có ảnh thì mở cửa sổ khác. File không đọc được thì báo lỗi rõ.
  3. Cửa sổ trống theo mockup mục 5.
- Verify: CHECK; thử tay: che số điện thoại, copy, dán vào app chat -> chỉ có ảnh đã che.
- [ ] Done
