<div align="center">

<img src="docs/images/logo.svg" width="96" alt="Logo Snipr Pro">

# Snipr Pro

**Chụp màn hình siêu nhẹ cho Windows. Chụp xong là `Ctrl+V` được ngay.**

[English](README.md) · **Tiếng Việt**

[![Build](https://github.com/LeKhuong11/snipr-pro/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/LeKhuong11/snipr-pro/actions/workflows/build.yml)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2F6FED)
[![MIT](https://img.shields.io/badge/License-MIT-FB8C00)](LICENSE)
[![Không gửi ảnh ra mạng](https://img.shields.io/badge/%E1%BA%A2nh-kh%C3%B4ng_g%E1%BB%ADi_ra_m%E1%BA%A1ng-8E24AA)](#-quyền-riêng-tư)

[![Tải về snipr-pro.msi](https://img.shields.io/badge/%E2%AC%87_T%E1%BA%A3i_v%E1%BB%81-snipr--pro.msi-2F6FED?style=for-the-badge)](https://github.com/LeKhuong11/snipr-pro/releases/latest/download/snipr-pro.msi)

<img src="docs/images/demo.svg" width="820" alt="Minh họa động: chụp một vùng, che số điện thoại, khoanh chỗ lỗi rồi dán ảnh vào khung chat và dùng OCR lấy chữ từ ảnh">

</div>

## 🚀 Dùng ngay

1. Bấm nút **Tải về** ở trên rồi mở **snipr-pro.msi**. App chỉ cài cho tài khoản của bạn, không cần quyền admin.
2. Bấm **`Win+Shift+S`** và chọn vùng cần chụp.
3. Dán vào đâu cũng được, hoặc bấm vào ảnh nhỏ ở góc màn hình để sửa trước.

App chạy nền, icon nằm cạnh đồng hồ. Muốn gỡ thì vào **Settings > Apps** của Windows. Muốn app tự chạy khi mở máy thì bật **Khởi động cùng Windows** trong menu của icon, hoặc giữ dấu tick ở bước cài.

**Windows có thể hiện cảnh báo** khi mở bộ cài, vì file chưa được ký số. Bạn chỉ nên tải từ trang này. Để kiểm tra file, chạy `Get-FileHash snipr-pro.msi` trong PowerShell rồi so với mã SHA-256 ở [trang phát hành](https://github.com/LeKhuong11/snipr-pro/releases/latest).

## ✨ Tính năng

Lấy chữ tiếng Việt, Anh và Nhật. Chọn **Lấy chữ** khi chụp hoặc trong trình sửa ảnh. Bộ đọc dùng Tesseract và Leptonica. Xem [giấy phép](ocr/LICENSES.txt).

<img src="docs/images/popup.png" align="right" width="320" alt="Popup sau khi chụp">

- 📸 Chụp vùng, cửa sổ hoặc cả màn hình
- 📜 Chụp cuộn để ghép nội dung thành một ảnh dài
- 🎨 Lấy màu dưới con trỏ, xem HEX và RGB, bấm để sao chép mã HEX
- ✏️ Mũi tên, khung, bút, highlight, chữ, số thứ tự, cắt ảnh
- 🖼️ Thêm nền chuyển màu, chỉnh độ dày viền và bo góc ảnh
- 🔒 Che thông tin, không ai khôi phục được từ ảnh đã sửa
- 📌 Ghim ảnh nổi, kéo góc để đổi kích thước và chỉnh độ mờ
- 🖱️ Kéo ảnh từ popup thả sang app khác
- 📋 Mở **Sửa ảnh từ clipboard** ở khay hệ thống để dán ảnh hoặc kéo thả file ảnh vào trình sửa
- 🕘 Mở lại tối đa 5 ảnh gần nhất từ khay
- 🔄 Bật **Báo khi có bản mới** trong menu khay để biết khi có bản mới và cập nhật bằng một lần bấm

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

## 🔐 Quyền riêng tư

- **Không gửi ảnh của bạn đi đâu.** Không cần tài khoản, không quảng cáo, không theo dõi cách bạn dùng app.
- App kết nối GitHub khi kiểm tra hoặc cài bản cập nhật, hoặc khi bạn chọn tải bộ đọc chữ và ngôn ngữ. GitHub thấy địa chỉ IP của bạn. Ảnh được đọc ngay trên máy. Gỡ bản MSI sẽ xóa bộ đọc. Nếu dùng file exe rời, bạn có thể tự xóa `%LOCALAPPDATA%\snipr-pro\ocr`.
- **Không ghi lại phím bạn gõ.** Windows giữ riêng `Win+Shift+S`, nên app phải nhận tín hiệu bàn phím từ Windows thì mới dùng được phím tắt này. App chỉ so xem có đúng phím tắt đó không, không lưu và không gửi phím nào. Bạn có thể xem [mã nguồn](src/platform/hotkey.rs).
- **Ảnh chụp nằm trong clipboard.** Nếu bạn bật lịch sử clipboard của Windows (`Win+V`), ảnh gốc vẫn còn ở đó, kể cả khi bạn đã che thông tin trong ảnh sửa. App yêu cầu Windows không đồng bộ ảnh gốc sang máy khác. Ảnh đã sửa có thể được đồng bộ nếu bạn đã bật việc này trong Windows.
- **Lưu rất ít trên ổ đĩa.** Ảnh gần đây chỉ nằm trong bộ nhớ và mất khi thoát app. Ảnh kéo từ popup sang app khác được ghi vào thư mục tạm, app tự xóa khi thoát và khi mở lại. Cài đặt nằm ở `%APPDATA%\snipr-pro` và vẫn còn sau khi gỡ app.

## 🛡️ Bảo mật

- App chỉ cài bản cập nhật được ký bằng khóa của tác giả. Khóa này không lưu trên GitHub.
- GitHub tự build và kiểm tra mỗi bản phát hành từ mã nguồn ở đây. Bản đó chỉ được phát hành khi file exe giống hệt file tác giả đã ký.

Bạn thấy lỗ hổng bảo mật? Hãy [báo riêng](SECURITY.md) giúp tôi. Lỗi khác hoặc góp ý thì [mở issue](https://github.com/LeKhuong11/snipr-pro/issues).

Cách tự build từ mã nguồn: xem [Build from source](README.md#-build-from-source).

[Lịch sử phiên bản](CHANGELOG.md) · Giấy phép [MIT](LICENSE)
