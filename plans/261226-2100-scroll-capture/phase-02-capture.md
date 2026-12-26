# Luồng chụp

- [x] Bổ sung biểu tượng và hướng dẫn trong `src/ui/icons.rs`, `README.md`.
- [x] Nối nút Chụp cuộn trong `src/ui/overlay.rs` với phiên cuộn trong `src/ui/scroll_capture.rs`, bộ chọn trong `src/selection.rs` và trình sửa trong `src/app.rs`. Dùng lại lớp Win32 trong `src/platform/window.rs`.
- Kiểm tra bằng `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test` và `cargo build --release`.
