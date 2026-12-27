<div align="center">

<img src="docs/images/logo.svg" width="96" alt="Logo Snipr Pro">

# Snipr Pro

**Chụp màn hình siêu nhẹ cho Windows. Chụp xong là `Ctrl+V` được ngay.**

![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2F6FED)
![Rust](https://img.shields.io/badge/Rust-E43717?logo=rust&logoColor=white)
[![MIT](https://img.shields.io/badge/License-MIT-FB8C00)](LICENSE)
![Không gửi ảnh ra mạng](https://img.shields.io/badge/%E1%BA%A2nh-kh%C3%B4ng_g%E1%BB%ADi_ra_m%E1%BA%A1ng-8E24AA)

[![Tải về snipr-pro.exe](https://img.shields.io/badge/%E2%AC%87_T%E1%BA%A3i_v%E1%BB%81-snipr--pro.exe-2F6FED?style=for-the-badge)](https://github.com/LeKhuong11/snipr-pro/releases/latest/download/snipr-pro.exe)

<img src="docs/images/editor.png" width="820" alt="Minh họa Snipr Pro với ảnh đã chú thích, che số điện thoại và thêm nền chuyển màu">

</div>

## 🚀 Dùng ngay

1. Bấm nút **Tải về** ở trên, hoặc clone repo này.
2. Run `snipr-pro.exe`.
3. Bấm **`Win+Shift+S`** để chụp. App chạy nền, icon nằm ở khay hệ thống.

> **Về bản tải:** Snipr Pro là mã nguồn mở và xử lý ảnh trên máy. File `.exe` chưa ký số nên Windows có thể hiện cảnh báo khi mở. Bạn có thể tự build từ mã nguồn hoặc quét file tải về bằng Windows Security trước khi chạy.

## ✨ Tính năng

<img src="docs/images/popup.png" align="right" width="320" alt="Popup sau khi chụp">

- 📸 Chụp vùng, cửa sổ hoặc cả màn hình
- 📜 Chụp cuộn để ghép nội dung thành một ảnh dài
- 🎨 Lấy màu dưới con trỏ, xem HEX và RGB, bấm để sao chép mã HEX
- ✏️ Mũi tên, khung, bút, highlight, chữ, số thứ tự, cắt ảnh
- 🖼️ Thêm nền chuyển màu, chỉnh độ dày viền và bo góc ảnh
- 🔒 Che thông tin, người nhận không khôi phục được
- 📌 Ghim ảnh nổi, kéo góc để đổi kích thước và chỉnh độ mờ
- 🖱️ Kéo ảnh từ popup thả sang app khác
- 📋 Mở **Sửa ảnh từ clipboard** ở khay hệ thống để dán ảnh hoặc kéo thả file ảnh vào trình sửa
- 🕘 Mở lại 5 ảnh gần nhất từ khay
- 🔄 Có thể bật **Báo khi có bản mới** trong menu khay để nhận thông báo và cập nhật bằng một lần bấm

Sửa xong chỉ cần chuyển sang app khác và dán, ảnh đã được copy sẵn.

Để chụp cuộn, chọn **Chụp cuộn** trên thanh công cụ chụp, kéo vùng cao ít nhất **50%** màn hình rồi tự cuộn xuống. Vùng cao từ **70%** dễ ghép hơn khi cuộn nhanh. Nếu có cảnh báo mất điểm nối, cuộn lại một chút rồi tiếp tục chậm hơn. Bấm **Hoàn tất** để mở ảnh dài trong trình sửa.

## ⌨️ Phím tắt

| Phím | Việc |
|---|---|
| `Win+Shift+S` / `PrtScn` | Chụp |
| `Enter` / `Esc` khi chọn vùng | Cả màn hình / hủy |
| `C` khi chọn vùng | Chuyển giữa Chụp và Lấy màu. Bấm vào điểm cần lấy để copy mã HEX |
| `Ctrl+Z` / `Ctrl+Y` | Hoàn tác / làm lại |
| `Ctrl+C` trong trình sửa | Sao chép ảnh đã sửa |
| `Ctrl+S` | Lưu PNG |
| `Ctrl` + lăn chuột trong trình sửa | Phóng to hoặc thu nhỏ ảnh |
| Lăn chuột trên ảnh ghim | Phóng to hoặc thu nhỏ ảnh ghim |
| `Ctrl` + lăn chuột trên ảnh ghim | Chỉnh độ mờ ảnh ghim |

> ⚠️ Đang dùng cửa sổ quyền admin thì bấm `PrtScn` thay cho `Win+Shift+S`.

[Mockup tương tác](docs/mockups/ui-mockup.html) · [Lịch sử phiên bản](CHANGELOG.md) · Giấy phép [MIT](LICENSE)
