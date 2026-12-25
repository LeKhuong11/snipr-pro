---
title: Snipr Pro
status: pending
created: 2026-12-25
---
# Plan: Snipr Pro

Hợp đồng: [file thiết kế](../../docs/superpowers/specs/2026-12-25-snipr-pro-design.md). Kiểu dáng: [mockup](../../docs/mockups/ui-mockup.html). Quy tắc code: skill `rust` trong project.

## Phases

| # | Phase | Status | Depends on | Dùng thử được gì |
|---|---|---|---|---|
| 1 | [Chụp cơ bản](phase-01-capture.md) | chờ thử tay | - | `Win+Shift+S`, chọn vùng/cửa sổ/màn hình, dán bằng `Ctrl+V` |
| 2 | [Popup và xuất ảnh](phase-02-popup.md) | pending | 1 | Popup, lưu PNG, kéo thả |
| 3 | [Cửa sổ sửa ảnh](phase-03-editor.md) | pending | 2 | Đủ bộ công cụ, che thông tin, copy bản đã sửa |
| 4 | [Ghim, khay, hoàn thiện](phase-04-finish.md) | pending | 3 | Ghim, ảnh gần đây, khởi động cùng Windows |

Hết mỗi phase thì dừng để người dùng chạy thử và commit, rồi mới sang phase sau.

## Cấu trúc code

| Nơi | Chứa gì |
|---|---|
| `src/*.rs` | Logic thuần, không gọi Windows, test được: ảnh, hình học, chú thích, undo, che |
| `src/platform/` | Mọi `unsafe` và lệnh gọi API Windows |
| `src/ui/` | Lớp chọn vùng, popup, cửa sổ sửa, ảnh ghim; chỉ gọi qua `platform` |

## Lệnh kiểm tra (gọi tắt là CHECK)

    cargo fmt --check
    cargo clippy --all-targets -- -D warnings
    cargo test
    cargo build --release

Kết quả mong đợi: cả 4 lệnh thoát với mã 0.

## Acceptance criteria

| Tiêu chí trong thiết kế | Task |
|---|---|
| Hai phím tắt; vùng, cửa sổ, cả màn hình | 1.4, 1.6, 1.7, 1.8 |
| Vào `Ctrl+V` và `Win+V` | 1.5, 1.8 |
| Undo/redo, dời, xóa, cắt, tọa độ, ràng buộc `Shift` | 1.2, 3.1, 3.2 |
| Vùng che không còn điểm ảnh gốc, mosaic không đoán ngược được | 3.3, 3.4 |
| Lưu đè không để sót dữ liệu cũ | 2.1 |
| Dán, kéo thả ra và vào | 2.3, 3.8 |
| Gõ tiếng Việt bằng UniKey, EVKey | 3.7 |
| 2 màn hình lệch nhau, khác tỉ lệ phóng | 1.8, 4.4 |
| Hiện lớp chọn dưới 100 ms, exe dưới 2 MB, CPU gần 0% | 1.8, 4.4 |

## Risks and rollback

- **Chặn `Win+Shift+S`** là rủi ro lớn nhất, nên làm ở phase 1. Không ổn thì tắt app, Windows tự dùng lại Snipping Tool.
- **Build không có Visual Studio:** đã thử được với một chương trình nhỏ. Gặp lỗi không gỡ được thì chuyển sang bộ MSVC, code giữ nguyên.
- **Icon của file exe:** bộ build hiện tại không có công cụ nhúng icon, nên file exe tạm dùng icon mặc định. Icon ở khay không bị ảnh hưởng vì được tạo lúc chạy.
- **Windows 11 và máy khác** chưa có để thử.
- Project chưa có git nên chưa quay lui được theo từng bước. Cần `git init` trước task 1.1 nếu người dùng đồng ý; chỉ commit khi được yêu cầu.
