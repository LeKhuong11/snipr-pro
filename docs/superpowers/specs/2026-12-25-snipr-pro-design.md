# Snipr Pro: thiết kế

Ngày: 2026-12-25. Trạng thái: chờ duyệt.

Ký hiệu: **[Bạn]** là điều bạn đã yêu cầu hoặc đã chọn. **[Đề xuất]** là lựa chọn của tôi, sửa được.

Hình minh họa giao diện: [ui-mockup.html](../../mockups/ui-mockup.html).

## 1. Mục đích

App chụp màn hình cho Windows, viết bằng Rust, siêu nhẹ, đẹp, mở tức thì, dùng thay Snipping Tool, có thêm các tính năng cơ bản của CleanShot (app này chỉ có trên macOS). **[Bạn]**

**Thành công nghĩa là:** bấm phím là chụp được ngay, dán được ngay, và khi cần chú thích thì chỉ một cú bấm là tới cửa sổ sửa ảnh.

**Coi như thất bại nếu:** phải chờ mới hiện lớp chọn vùng, app nặng máy khi chỉ chạy nền, hoặc người nhận ảnh khôi phục được phần đã che.

## 2. Luồng sử dụng

1. Bấm `Win+Shift+S` **[Bạn]**, hoặc `PrtScn` làm phím dự phòng **[Đề xuất]**.
2. Mọi màn hình đóng băng và tối đi, rồi chọn phần cần chụp (mục 3.1).
3. Ảnh gốc được copy vào clipboard ngay khi chọn xong. **[Bạn]**
4. Popup có ảnh thu nhỏ hiện ở góc phải. **[Bạn]**
5. Bấm popup thì mở ảnh trong một cửa sổ mới, có thanh công cụ phía trên. **[Bạn]**
6. Chú thích, rồi copy, lưu hoặc ghim.

## 3. Chi tiết từng phần

### 3.1 Chọn vùng chụp

| Muốn | Thao tác |
|---|---|
| Chụp một vùng **[Bạn]** | Kéo chuột. Giữ `Space` khi đang kéo để dời cả khung **[Bạn]** |
| Chụp một cửa sổ **[Bạn]** | Rê vào cửa sổ (được viền sáng) rồi bấm |
| Chụp cả màn hình **[Đề xuất]** | Bấm vào nền desktop, hoặc nhấn `Enter` để lấy màn hình đang có chuột |
| Lấy mã màu **[Bạn]** | Nhấn `C` để copy mã màu của điểm ảnh dưới con trỏ, ví dụ `#2F6FED` |
| Hủy | `Esc` hoặc chuột phải |

- Kính lúp cạnh con trỏ phóng to điểm ảnh, kèm tọa độ và mã màu. **[Bạn]**
- Chụp cửa sổ lấy đúng những gì đang thấy, kể cả phần bị cửa sổ khác che, và không lấy bóng đổ. **[Đề xuất]**
- `C` copy mã màu rồi đóng lớp chọn vùng, không chụp ảnh. **[Đề xuất]**

### 3.2 Popup

```
┌──────────────────────────────┐
│ ┌────────┐  Đã copy        ✕ │
│ │  ảnh   │  1280 × 419       │
│ └────────┘  [Lưu] [Ghim]     │
└──────────────────────────────┘
```

- Bấm vào ảnh để sửa. Kéo ảnh thả vào chat, email hoặc thư mục. **[Bạn]**
- Có nút Lưu **[Bạn]** và Ghim **[Đề xuất]**. Không có nút Copy, vì ảnh đã nằm sẵn trong clipboard. **[Bạn]** Cần copy lại thì mở ảnh rồi nhấn `Ctrl+C`.
- Nằm ở góc dưới bên phải màn hình vừa chụp, phía trên taskbar. **[Đề xuất]**
- Sau 6 giây tự trượt sang phải rồi biến mất **[Bạn]**; rê chuột vào thì dừng đếm. **[Đề xuất]**
- Vuốt (giữ chuột kéo) sang phải để bỏ popup; vuốt chưa đủ xa thì popup trượt về chỗ cũ. Kéo các hướng khác là kéo ảnh ra ngoài. **[Bạn]**
- Màu sáng/tối theo chế độ hệ thống của Windows (màu taskbar), không theo chế độ app. **[Bạn]**
- Không cướp focus, để người dùng dán ngay vào app đang mở.
- Là cửa sổ tự vẽ, không dùng thông báo của Windows, vì thông báo có thể bị chế độ không làm phiền chặn mất.
- Chụp tiếp thì popup mới thay popup cũ; ảnh cũ vẫn còn trong khay. Popup phải ẩn hẳn trước khi chụp để không lọt vào ảnh.

### 3.3 Cửa sổ sửa ảnh

```
┌ Snipr Pro ───────────────────────────────── ─ □ ✕ ┐
│ [↖ ↗ ╱ ✎ ▭ ◯ ▨ ▦ T ① ✂] [● màu] [━ nét] [↶ ↷]      │
├───────────────────────────────────────────────────┤
│                   ảnh vừa chụp                    │
├───────────────────────────────────────────────────┤
│ 1280 × 419  100%  gợi ý    [Ghim] [Lưu] [Thoát]   │
└───────────────────────────────────────────────────┘
```

| Công cụ | Cách hoạt động |
|---|---|
| Chọn **[Bạn]** | Bấm vào một chú thích để dời, đổi cỡ, đổi màu, hoặc nhấn `Delete` để xóa |
| Mũi tên, đóng khung **[Bạn]** | Kéo để vẽ, theo màu và độ dày đang chọn. |
| Đường thẳng, elip, bút vẽ tay **[Bạn]** | Như trên; nét vẽ tay được làm mượt, con trỏ chuột là hình bút chì |
| Highlight **[Bạn]** | Kéo để tô một vùng bằng màu trong suốt, chữ bên dưới vẫn rõ |
| Che **[Bạn]** | Hai kiểu: mosaic (mặc định) và tô đặc. Xem mục 4 |
| Chữ **[Đề xuất]** | Bấm rồi gõ, phải gõ được tiếng Việt bằng UniKey và EVKey |
| Số thứ tự **[Đề xuất]** | Mỗi lần bấm đặt số kế tiếp |
| Cắt ảnh **[Đề xuất]** | Chỉnh lại vùng nếu chọn dư |
| Undo/redo **[Đề xuất]** | Áp dụng cho mọi thao tác, kể cả dời, xóa và cắt ảnh |

- Khi đang chọn mũi tên, đường thẳng, đóng khung, elip hoặc highlight, rê chuột lên hình cùng loại đã vẽ thì con trỏ thành mũi tên 4 chiều và kéo để dời hình đó. Khung và elip rỗng nên phải rê lên đường viền. **[Bạn]**
- Rê chuột lên chấm tròn của hình đang chọn thì con trỏ thành mũi tên 2 đầu theo hướng đổi cỡ. **[Bạn]**
- Giữ `Shift` khi vẽ: mũi tên và đường thẳng bám theo góc 45°, khung thành hình vuông, elip thành hình tròn. **[Bạn]**
- Thanh dưới hiện một dòng gợi ý theo công cụ đang chọn. **[Đề xuất]**
- 7 màu có sẵn: đỏ, cam, vàng, xanh lá, xanh dương, đen, trắng. 3 độ dày nét. App nhớ lựa chọn lần trước.
- `Ctrl` + lăn chuột để zoom.
- Sửa xong dán được ngay: app tự copy bản đã sửa khi chuyển sang cửa sổ khác hoặc đóng cửa sổ sửa. Không có thay đổi mới thì không đụng vào clipboard. **[Bạn]**
- Không có nút Copy, vì app đã tự copy. **[Bạn]** `Enter` hoặc `Ctrl+C`: copy bản đã sửa rồi đóng. `Ctrl+S`: lưu PNG qua hộp thoại, có sẵn tên theo ngày giờ. `Esc` hoặc nút **Thoát**: đóng cửa sổ sửa, app vẫn chạy ngầm. **[Bạn]**
- Khi đang gõ chữ, `Enter` xuống dòng, `Esc` kết thúc ô chữ, `Ctrl+C` copy chữ đang chọn.
- Đóng cửa sổ không hỏi lại, vì ảnh kèm chú thích vẫn mở lại được từ khay (mục 3.5).
- Mỗi ảnh mở một cửa sổ riêng. Màu sáng/tối theo chế độ hệ thống của Windows, giống popup.

**Chú thích ảnh có sẵn [Bạn]:** mở cửa sổ sửa từ khay, rồi dán ảnh bằng `Ctrl+V` hoặc kéo một file ảnh vào. Nếu cửa sổ đang có ảnh thì ảnh mới mở ở cửa sổ khác, không ghép vào ảnh cũ. **[Đề xuất]**

### 3.4 Ghim ảnh **[Bạn]**

- Ảnh nổi trên mọi cửa sổ, ghim được nhiều ảnh cùng lúc.
- Kéo để di chuyển, lăn chuột để đổi cỡ, `Ctrl` + lăn chuột để đổi độ mờ. Bấm đúp hoặc `Esc` để bỏ ghim. **[Đề xuất]**

### 3.5 Khay hệ thống **[Đề xuất]**

- Chụp mới, sửa ảnh từ clipboard.
- **Ảnh gần đây:** 5 ảnh gần nhất kèm chú thích, mở lại sửa tiếp được. Tổng dung lượng tối đa 96 MB: có ảnh cuộn dài thì giữ được ít ảnh hơn, nhưng luôn giữ ảnh mới nhất. Chỉ nằm trong RAM, thoát app là mất.
- Bật/tắt khởi động cùng Windows, bật/tắt `PrtScn`, thoát.
- Thoát khi có chú thích chưa copy hoặc lưu thì hỏi lại.

## 4. Quy tắc quan trọng

- **Ảnh xuất ra là ảnh phẳng:** copy, lưu, ghim hoặc kéo ra đều gộp ảnh và chú thích thành một ảnh duy nhất. Không kèm lớp riêng, lịch sử undo hay ảnh gốc. Vùng che luôn nằm dưới các chú thích khác.
- **Che không đoán ngược được [Bạn]:**
  - Tô đặc: một màu, không còn thông tin gì.
  - Mosaic: ô caro 10 px với hai màu cố định `#E4E7EC` và `#C5CAD3` **[Bạn]**, không lấy gì từ ảnh bên dưới. Mosaic thường và blur không được dùng, vì có công cụ dò lại được chữ bên dưới.
- **Lưu file luôn ghi mới hoàn toàn.** Lưu đè lên file cũ không được để sót dữ liệu cũ ở cuối file (lỗi kiểu "aCropalypse" của Snipping Tool năm 2023).
- **Ảnh gốc copy tự động chưa được che, và có vào lịch sử `Win+V` [Bạn].** Copy bản đã che không xóa ảnh gốc khỏi lịch sử; cần thì xóa tay trong `Win+V`. Riêng đồng bộ clipboard lên cloud thì app chặn với ảnh gốc. **[Đề xuất]**
- **File tạm:** kéo thả cần một file PNG tạm. App xóa file này khi thoát, và dọn file còn sót ở lần mở sau.
- **Báo bản mới [Bạn]:** tùy chọn mặc định tắt. Khi người dùng bật từ menu khay, app kiểm tra GitHub Releases ở chế độ nền khi mở app và theo chu kỳ 24 giờ. Có bản mới thì app hiện popup ở góc phải với nội dung mới và nút **Cập nhật**, không dùng thông báo của Windows. **Để sau** thì lần kiểm tra tiếp theo nhắc lại; mục cập nhật vẫn nằm trong menu khay. Popup ẩn trong lúc chụp và khi popup ảnh vừa chụp đang hiện.
  - Chỉ nhận bản có chữ ký đúng khóa của tác giả và có số phiên bản cao hơn. Khóa bí mật nằm ngoài repo.
  - Kiểm tra bị lỗi mạng thì bỏ qua, lần sau thử lại. Cập nhật không được thì popup có nút **Thử lại**, không mở trang web.
  - Đang có ảnh sửa dở khi tải xong thì không tự mở lại, mà hiện nút **Mở lại ngay**.
- **Phiên bản:** số nằm ở một chỗ là `Cargo.toml`, theo dạng `lớn.nhỏ.sửa lỗi`. Mỗi bản có một mục trong `CHANGELOG.md`; `scripts/release.ps1` không build nếu thiếu.
- **Riêng tư:** không gửi ảnh hay dữ liệu của người dùng ra mạng. App chỉ kết nối tới GitHub để cập nhật. Hook bàn phím chỉ kiểm tra `Win+Shift+S`, không ghi lại phím nào.

## 5. Cách xây dựng

### Các hướng đã cân nhắc

| Phần | Chọn | Hướng khác và lý do không chọn |
|---|---|---|
| Giao diện | Win32 + Direct2D/DirectWrite | egui/Slint: nặng hơn, khó kiểm soát lớp phủ. Tauri: kéo theo WebView2 |
| Nơi sửa ảnh | Popup rồi cửa sổ riêng **[Bạn]** | Vẽ tại chỗ: chật khi vùng chụp nhỏ hoặc sát mép |
| Chụp | GDI BitBlt | Windows Graphics Capture: có viền vàng không tắt được trên Windows 10 |
| Phím chính | Hook bàn phím | `RegisterHotKey`: Windows đã giữ `Win+Shift+S` |

"Win32" là tên bộ API gốc của Windows, không có nghĩa là app 32-bit. App build ra bản 64-bit.

### Kỹ thuật

- Một file exe, dùng crate `windows`. Lưu PNG bằng WIC có sẵn của Windows.
- Chỉ một bản app chạy cùng lúc.
- Chú thích được giữ dưới dạng từng đối tượng (loại, vị trí, màu, độ dày) cho tới lúc xuất ảnh, để chọn và sửa lại được.
- Hook chạy trên luồng riêng và trả về thật nhanh, vì Windows có thể gỡ hook phản hồi chậm. Khi chặn phím, không để Start menu bật lên lúc nhả `Win`.
- Khai báo Per-Monitor DPI V2. Mọi tọa độ dùng pixel thật và chấp nhận số âm.
- Clipboard ghi cả PNG và bitmap (`CF_DIBV5`). Đang bị app khác khóa thì thử lại vài lần, vẫn lỗi thì popup báo rõ "Chưa copy được".
- Chặn đồng bộ cloud cho ảnh gốc bằng định dạng clipboard `CanUploadToCloudClipboard`.
- Kéo thả dùng OLE với `CF_HDROP`.
- `PrtScn` bị app khác chiếm thì báo ở khay, `Win+Shift+S` vẫn chạy.

### Mục tiêu hiệu năng (phải đo, chưa kiểm chứng)

- Từ lúc bấm phím đến khi hiện lớp chọn vùng: dưới 100 ms với 2 màn hình 1920×1080.
- File exe dưới 2 MB. CPU gần 0% khi chờ.
- Mỗi ảnh gần đây tốn khoảng 8 MB RAM nếu là nguyên một màn hình 1920×1080, vùng nhỏ thì ít hơn.

## 6. Giới hạn đã biết

- Khi cửa sổ quyền admin đang được focus, `Win+Shift+S` sẽ mở Snipping Tool; dùng `PrtScn` thay thế. Không cần gỡ Snipping Tool.
- Không kéo thả ảnh vào app chạy quyền admin được, do Windows chặn.
- Video có bản quyền ra màu đen. Một số game fullscreen không chụp được. Màn hình HDR có thể sai màu.
- Chưa ký số nên SmartScreen hoặc antivirus có thể cảnh báo khi chia sẻ.

## 7. Phạm vi

- **Hỗ trợ:** Windows 10 và 11. Giả định bạn dùng trước, chia sẻ sau nếu cần. Bộ cài MSI cài cho từng người dùng, không cần quyền admin, có ô khởi động cùng Windows tick sẵn.
- **Không làm [Bạn]:** chụp lại vùng vừa rồi, quay video, Khung, spotlight, hẹn giờ, lịch sử lưu trên ổ đĩa.
- **Chưa làm [Bạn]:** copy chữ trong ảnh (OCR). Trên máy hiện tại, bộ nhận dạng có sẵn của Windows chỉ đọc được tiếng Anh. Sau này thêm được dưới dạng một nút trong cửa sổ sửa.
- **Không làm [Đề xuất]:** upload cloud, ghép nhiều ảnh thành một.

## 8. Tiêu chí hoàn thành

- Đi hết luồng ở mục 2 bằng cả hai phím tắt, với vùng, cửa sổ và cả màn hình.
- Test tự động:
  - Undo/redo, dời và xóa chú thích, cắt ảnh, đổi tọa độ.
  - Ràng buộc khi giữ `Shift`.
  - Ảnh xuất ra không còn điểm ảnh gốc ở vùng che.
  - Hai vùng che có nội dung bên dưới khác nhau cho ra mosaic giống hệt nhau.
  - Lưu đè lên một file lớn hơn không để sót dữ liệu cũ.
- Thử tay:
  - 2 màn hình lệch nhau và khác tỉ lệ phóng.
  - Gõ chữ bằng UniKey và EVKey.
  - Dán và kéo thả vào trình duyệt, Word, app chat và thư mục.
  - Dán ảnh và kéo file ảnh vào cửa sổ sửa.
  - Ảnh gốc và bản đã sửa đều xuất hiện trong `Win+V` (khi Windows đang bật lịch sử clipboard).
  - `PrtScn` khi cửa sổ admin đang được focus.
- Đo các mục tiêu hiệu năng ở mục 5.
- Windows 11 cần máy khác để thử, vì máy hiện tại là Windows 10.

## 9. Để người làm tự quyết

Cách chia module, icon, hiệu ứng, phím tắt cho từng công cụ, kích thước ô mosaic, nơi lưu file cài đặt.
