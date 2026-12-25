# Phase 01: Chụp cơ bản
Status: code done, waiting for the user's manual check

## Task 1.1: Khung project chạy nền
- Tier: standard | Batch: 1
- Read: skill `rust`, file thiết kế mục 5
- Modify: `Cargo.toml`, `.gitignore`, `src/main.rs`, `src/platform/mod.rs`, `src/platform/window.rs`
- Steps:
  1. `cargo init --name snipr-pro`; release profile theo skill; `#![windows_subsystem = "windows"]`.
  2. Dòng đầu của `main`: `SetProcessDpiAwarenessContext(PER_MONITOR_AWARE_V2)`.
  3. Chỉ cho một bản chạy bằng named mutex; bản thứ hai thoát ngay.
  4. `platform/window.rs`: tạo cửa sổ và đổi message thành enum `Event` an toàn cho `ui` dùng; panic không được thoát khỏi `wndproc`.
- Verify: CHECK; chạy exe hai lần -> chỉ còn một tiến trình.
- [x] Done

## Task 1.2: Hình học và bộ đệm ảnh
- Tier: light | Batch: 2
- Modify: `src/geometry.rs`, `src/image.rs`
- Steps:
  1. Viết test trước: `Rect` từ hai điểm kéo theo mọi hướng; giao hai vùng; gốc tọa độ âm (0, -10); vùng rỗng.
  2. `Image { width, height, pixels: Vec<u8> }` dạng BGRA; `crop(Rect)` có test ở mép ảnh và vùng vượt ra ngoài.
- Verify: `cargo test` -> pass.
- [x] Done

## Task 1.3: Chụp màn hình và liệt kê cửa sổ
- Tier: standard | Batch: 3
- Read: `src/geometry.rs`, `src/image.rs`
- Modify: `src/platform/capture.rs`, `src/platform/desktop.rs`
- Steps:
  1. `capture_virtual_screen() -> Result<Image>` bằng `BitBlt`; mỗi handle GDI có kiểu sở hữu tự giải phóng.
  2. `monitors()` và `visible_windows()` theo thứ tự trên xuống dưới, dùng `DWMWA_EXTENDED_FRAME_BOUNDS`; bỏ cửa sổ ẩn, thu nhỏ, cloaked.
  3. Test: chụp 200 lần, `GetGuiResources` không tăng.
- Verify: `cargo test` -> pass, kích thước ảnh bằng tổng màn hình ảo.
- [x] Done

## Task 1.4: Phím tắt
- Tier: standard | Batch: 3
- Modify: `src/platform/hotkey.rs`
- Steps:
  1. Phần quyết định là hàm thuần `ComboState::on_key(key, down) -> Action`; test: đúng tổ hợp, thừa `Ctrl`/`Alt`, giữ phím lặp lại, nhả phím khác thứ tự.
  2. Hook `WH_KEYBOARD_LL` trên luồng riêng; callback chỉ so phím và gửi message.
  3. Khi chặn `S`, gửi thêm một phím vô hại để Start menu không bật lúc nhả `Win`.
  4. `PrtScn` bằng `RegisterHotKey`; trả lỗi rõ khi bị app khác chiếm.
- Verify: CHECK; thử tay: Snipping Tool và Start menu không mở, `Win`, `Win+S`, `Win+E` vẫn bình thường.
- [x] Done

## Task 1.5: Clipboard
- Tier: standard | Batch: 3
- Modify: `src/platform/clipboard.rs`, `src/platform/png.rs`
- Steps:
  1. `png::encode(&Image) -> Result<Vec<u8>>` bằng WIC, ghi vào bộ nhớ.
  2. `clipboard::write_image(&Image, CloudSync)` ghi `PNG` và `CF_DIBV5`; thử lại khi bị khóa.
  3. Ảnh gốc: `CanUploadToCloudClipboard = 0`; không đặt gì chặn lịch sử `Win+V`.
  4. Test phần tạo dữ liệu DIB: header, thứ tự màu, chiều dòng.
- Verify: CHECK; thử tay: dán vào Paint, trình duyệt, Word và thấy ảnh trong `Win+V`.
- [x] Done

## Task 1.6: Lớp chọn vùng, phần logic
- Tier: standard | Batch: 4
- Read: `src/geometry.rs`
- Modify: `src/selection.rs`
- Steps:
  1. Hàm thuần nhận sự kiện chuột/phím, trả `Selecting`, `Done(Rect)`, `CopyColor(Point)` hoặc `Cancelled`.
  2. Test: kéo vùng; bấm không kéo thì lấy cửa sổ dưới chuột; bấm nền desktop hoặc `Enter` thì lấy màn hình; giữ `Space` dời khung; `C`; `Esc`; chuột phải.
- Verify: `cargo test selection` -> pass.
- [x] Done

## Task 1.7: Lớp chọn vùng, phần vẽ
- Tier: standard | Batch: 5
- Read: mockup mục 1, `src/selection.rs`, `src/platform/window.rs`
- Modify: `src/platform/d2d.rs`, `src/ui/mod.rs`, `src/ui/overlay.rs`
- Steps:
  1. `d2d.rs`: bọc Direct2D/DirectWrite, dựng lại khi gặp `D2DERR_RECREATE_TARGET`.
  2. Vẽ ảnh đóng băng, lớp tối, viền vùng chọn, nhãn kích thước, kính lúp có tọa độ và mã màu, dòng gợi ý phím.
  3. Cửa sổ phủ toàn bộ màn hình ảo, luôn trên cùng, chỉ hiện sau khi vẽ xong khung đầu tiên để không chớp.
- Verify: CHECK; so với mockup trên cả 2 màn hình.
- [x] Done

## Task 1.8: Nối luồng và đo
- Tier: standard | Batch: 6
- Modify: `src/main.rs`, `src/app.rs`, `src/platform/tray.rs`
- Steps:
  1. Phím tắt -> chụp -> chọn -> cắt -> clipboard. Bấm phím khi lớp chọn đang mở thì bỏ qua.
  2. Icon khay tối thiểu: Chụp mới, Thoát; thêm lại icon khi nhận `TaskbarCreated`.
  3. Đo từ lúc chụp tới khung đầu tiên bằng test `overlay_opens_fast` (chỉ chạy khi gọi riêng, vì nó nháy màn hình).
- Verify: CHECK; đo 20 lần -> trung vị dưới 100 ms; exe dưới 2 MB. Người dùng chạy thử với vùng, cửa sổ, cả màn hình trên 2 màn hình.
- [x] Done
