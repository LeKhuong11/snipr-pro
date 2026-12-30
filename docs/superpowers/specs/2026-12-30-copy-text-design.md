# Lấy chữ từ ảnh: thiết kế

Ngày: 2026-12-30. Trạng thái: chờ duyệt. Dự kiến phát hành trong bản 1.4.0.

Ký hiệu: **[Bạn]** là điều bạn đã yêu cầu hoặc đã chọn. **[Đề xuất]** là lựa chọn của tôi, sửa được.

Bản bấm thử: [copy-text.html](../../mockups/copy-text.html). Thiết kế chung của app: [2026-12-25-snipr-pro-design.md](2026-12-25-snipr-pro-design.md).

## 1. Mục đích

Lấy được chữ tiếng Anh, tiếng Việt và tiếng Nhật từ ảnh chụp màn hình để dán đi nơi khác, mà app vẫn nhẹ. **[Bạn]**

**Thành công nghĩa là:** kéo một vùng là có chữ trong clipboard, chữ tiếng Việt đúng dấu, ảnh không rời khỏi máy.

**Coi như thất bại nếu:** app nặng lên với người không dùng tính năng này, clipboard bị ghi đè lúc người dùng không ngờ, hoặc chữ nằm dưới phần đã che vẫn lấy ra được.

## 2. Luồng sử dụng

### 2.1 Khi chụp **[Bạn]**

1. Bấm `Win+Shift+S`, chọn **Lấy chữ** trên thanh công cụ (nằm giữa **Chụp cuộn** và **Lấy màu**) hoặc nhấn `T`.
2. Kéo vùng có chữ. Bấm vào cửa sổ hoặc nhấn `Enter` cũng dùng được như chế độ **Chụp**. **[Đề xuất]**
3. Thẻ ở góc hiện **Đang đọc chữ…**, rồi đổi thành **Đã copy chữ** kèm 3 dòng đầu. **Xem và sửa** mở cửa sổ sửa ảnh với khung chữ mở sẵn.

Chế độ này chỉ copy chữ, không copy ảnh. Ảnh vẫn vào mục **Ảnh gần đây**.

### 2.2 Từ popup của chụp thường **[Bạn]**

Popup có thêm nút **Lấy chữ** cạnh **Lưu** và **Ghim**. Bấm vào thì popup đóng, thẻ ở mục 2.1 hiện ra, và chữ thay cho ảnh trong clipboard. Popup rộng thêm từ 320 lên 362 px để đủ ba nút.

### 2.3 Trong cửa sổ sửa ảnh **[Bạn]**

- Công cụ **Lấy chữ** (phím `O`, vì `T` đã là công cụ gõ chữ) mở khung bên phải và đọc cả ảnh.
- Kéo một vùng thì chỉ đọc vùng đó. Nút **Cả ảnh** quay về đọc hết.
- Chữ trong khung sửa được. Bấm **Copy chữ** mới ghi vào clipboard.
- Khung ghi rõ **Đang đọc: Tiếng Việt, English**, có nút **Thêm ngôn ngữ**, và dòng nhắc **Chữ ra lạ? Có thể ảnh có ngôn ngữ chưa tải.** Cả nút và dòng nhắc ẩn khi đã có đủ ba thứ tiếng.
- Các chỗ đã đọc được tô xanh nhạt trên ảnh. Phần tô chỉ để xem, không vào ảnh xuất ra.
- Bấm **Lấy chữ** lần nữa để đóng khung. Chọn công cụ khác thì khung vẫn mở, để vừa che vừa xem chữ.

### 2.4 Các thẻ ở góc màn hình

| Thẻ | Nội dung và nút | Tự đóng |
|---|---|---|
| **Tải bộ đọc chữ** | "Chỉ tải một lần. Ảnh được đọc ngay trên máy, không gửi đi đâu." Danh sách ngôn ngữ kèm dung lượng, **Để sau**, **Tải 4,3 MB** | Không |
| **Thêm ngôn ngữ** | Như trên, chỉ liệt kê ngôn ngữ chưa có, chọn sẵn hết | Không |
| **Đang tải bộ đọc chữ** | Phần trăm và thanh tiến trình | Không |
| **Chưa tải được bộ đọc chữ** | "Kiểm tra mạng rồi thử lại. Ảnh vừa chụp vẫn còn.", **Thử lại** | Không |
| **Đang đọc chữ…** | Không có nút | Không |
| **Đã copy chữ** | Ngôn ngữ đang dùng, 3 dòng đầu, **Xem và sửa**, **Thêm ngôn ngữ** (nếu còn thiếu) | 12 giây |
| **Không tìm thấy chữ** | "Clipboard được giữ nguyên. Thử chọn vùng rộng hơn." | 12 giây |
| **Ảnh quá lớn để đọc** | "Mở ảnh rồi kéo một vùng nhỏ hơn.", **Mở ảnh** | 12 giây |
| **Không đọc được chữ** | "Clipboard được giữ nguyên.", **Thử lại** | Không |

- Lần đầu chọn sẵn Tiếng Việt và English. Tiếng Nhật thì người dùng tự tích.
- Thẻ **Đã copy chữ** và khung chữ trong cửa sổ sửa thêm dòng **Có số trong chữ Nhật, nên kiểm tra lại.** khi trong chữ có cả chữ Nhật lẫn chữ số, vì đó là chỗ hay sai nhất.
- Mỗi lúc chỉ có một thẻ. Chụp mới thì thẻ cũ đóng. Thẻ báo bản mới nhường chỗ như với popup ảnh.
- **Đóng thẻ là hủy việc đang chờ.** Tải thì vẫn chạy nốt để lần sau có sẵn, nhưng không còn chữ nào tự vào clipboard nữa. **[Đề xuất]**

## 3. Quy tắc quan trọng

- **Phần đã che không bao giờ được đọc.** Bộ đọc chỉ nhận ảnh đã áp các vùng che và đã cắt. Che thêm, undo hoặc cắt ảnh khi khung chữ đang mở thì đọc lại ngay; chữ đã sửa tay trong khung sẽ mất. **[Đề xuất]**
- Chú thích khác (mũi tên, chữ, highlight) không được đưa vào ảnh để đọc, vì chúng đè lên chữ.
- **Chữ lấy từ ảnh chưa che** (mục 2.1, 2.2) vào `Win+V` nhưng không đồng bộ lên cloud, giống ảnh gốc. Chữ copy từ cửa sổ sửa thì không hạn chế, giống ảnh đã sửa.
- **Không đè lên chữ vừa copy.** Cửa sổ sửa đang tự copy ảnh khi mất focus. Sau khi bấm **Copy chữ**, app coi như bản sửa hiện tại đã copy, nên chuyển sang app khác để dán vẫn ra chữ. Sửa thêm vào ảnh thì việc tự copy ảnh hoạt động lại như cũ.
- Không tìm thấy chữ, hoặc có lỗi, thì clipboard giữ nguyên.
- **Mạng chỉ được dùng khi người dùng bấm Tải.** App chỉ kết nối tới GitHub, chỉ tải file về, không gửi gì lên.

## 4. Bộ đọc chữ

### 4.1 Các hướng đã cân nhắc

| Hướng | Kết quả |
|---|---|
| **Tesseract, tải khi cần** **[Bạn]** | Chọn. Trên 27 ảnh mẫu: Anh 100%, Việt 99–100%, Nhật khoảng 97% đoạn văn và 78% ô trong bảng |
| Tesseract kèm sẵn trong MSI | File cài tăng từ 0,9 lên khoảng 7 MB, mà người cập nhật trong app vẫn không có |
| Windows.Media.Ocr | Không có gói tiếng Việt, đo được 75% |
| PaddleOCR | Thiếu phần lớn chữ có dấu của tiếng Việt |
| OneOCR của Snipping Tool | File riêng của Microsoft, không được phép kèm theo |

### 4.2 File và nơi lưu

Thư mục `%LOCALAPPDATA%\snipr-pro\ocr`, không cần quyền admin:

| File | Tải về | Trên ổ đĩa |
|---|---|---|
| `tesseract.exe` (luôn cần) | 1,9 MB | 4,6 MB |
| `eng.traineddata` | 2,0 MB | 4,1 MB |
| `vie.traineddata` | 0,4 MB | 0,5 MB |
| `jpn.traineddata` | 1,5 MB | 2,5 MB |

Đây là số đo từ bản build thử. Số hiện trong app lấy từ bản thật sẽ phát hành.

### 4.3 Nguồn và cách tin được

- GitHub build Tesseract **5.5.6** và Leptonica **1.87.0** từ mã nguồn, khoá theo mã commit. Tắt bộ đọc đời cũ, mạng, file nén, và mọi định dạng ảnh có thư viện riêng (PNG, JPEG, TIFF…). App tự đưa ảnh vào ở dạng thô, nên phần dễ có lỗi nhất không nằm trong file chạy.
- `tesseract.exe` được gắn khai báo dùng UTF-8, để chạy được khi tên người dùng Windows có dấu.
- Dữ liệu ngôn ngữ lấy từ `tessdata_fast`, khoá theo mã commit.
- Các file nằm ở bản phát hành riêng, tag `ocr-1`, trên repo của bạn. **Bản này không được đánh dấu "Latest"**: app tìm bản cập nhật và README tìm file MSI ở bản Latest, nên nếu nó chiếm chỗ thì cả hai sẽ hỏng.
- **Mã SHA-256 của từng file nằm sẵn trong app.** App đã được ký bằng khóa của bạn, nên không cần ký thêm từng file. File nào không khớp mã thì bị bỏ, kể cả khi có người chiếm được tài khoản GitHub.
- App kiểm tra mã ngay khi tải và trước mỗi lần đọc. Bản app mới đổi mã của file nào thì chỉ tải lại file đó, và chọn sẵn những ngôn ngữ đang có.

### 4.4 Cách chạy

- Tesseract chạy ở tiến trình riêng, mỗi lần đọc một lần chạy, xong thì tắt. App không nạp nó vào bộ nhớ của mình.
- Tiến trình đó chạy với quyền thấp: không ghi được vào file của người dùng, không mở được chương trình khác, bộ nhớ tối đa 2 GB, quá 30 giây thì bị tắt, và tắt theo app. Quyền này không chặn được mạng; bù lại, bản build không có phần mạng.
- Ảnh đi qua ống dẫn trong bộ nhớ dưới dạng BMP xám, không ghi ra file tạm. Không dùng PGM, vì trên Windows bộ đọc ghi PGM ra file tạm trước khi đọc.
- Chuẩn bị ảnh: chuyển sang xám, đảo màu nếu nền tối, phóng to 3 lần. Ảnh lớn thì giảm xuống 2 hoặc 1 lần để không quá 40 triệu điểm ảnh và 32.000 px mỗi chiều. Vẫn quá thì báo **Ảnh quá lớn để đọc**.
- Dùng mọi ngôn ngữ đã tải cùng lúc. Lần đo trước cho thấy độ chính xác giảm rất ít (Việt 99,1%, Nhật 97,4%). Người dùng không phải chọn ngôn ngữ cho từng ảnh.
- Nếu chữ Nhật nhiều hơn chữ Latin và không có chữ Latin có dấu, app đọc lại lần hai chỉ bằng tiếng Nhật, vì khi đọc chung các ô chữ Nhật ngắn hay bị nhầm thành chữ Latin. Đo được: bảng Nhật từ 70,8% lên 78,1%, đoạn văn Nhật từ 96,1% lên 97,6%. Lần hai lỗi thì dùng kết quả lần đầu. **[Bạn]**
- Bộ đọc trả về từng từ kèm vị trí. App ghép lại thành dòng, bỏ khoảng trắng thừa giữa các chữ Nhật, và đặt phím Tab ở chỗ khoảng cách rộng hơn 1,5 lần chiều cao dòng, để dán bảng vào Excel ra đúng ô. Đây là phần đoán nên có thể sai với bảng dày cột. **[Đề xuất]**
- Từ có độ chắc chắn dưới 30% bị bỏ (20% khi chỉ đọc tiếng Nhật), để ảnh không có chữ ít ra ký tự rác.

## 5. Gỡ cài đặt

- Gỡ bằng Windows Settings thì xoá cả `%LOCALAPPDATA%\snipr-pro`.
- **Nâng cấp bằng MSI thì giữ lại**, để không phải tải lần nữa. MSI nâng cấp bằng cách gỡ bản cũ trước, nên phần xoá phải phân biệt hai trường hợp.
- Ai chỉ dùng file exe thì tự xoá thư mục này. README ghi rõ chỗ.

## 6. Giấy phép và tài liệu

- Tesseract và dữ liệu ngôn ngữ: Apache-2.0. Leptonica: BSD 2 điều khoản. Cả ba cho phép phát hành lại, kèm giấy phép.
- Bản phát hành `ocr-1` có file `LICENSES.txt`. Hai README ghi nguồn.
- Phần Privacy của hai README sửa câu "The internet is used only for updates", thêm việc tải bộ đọc chữ.
- Khi Tesseract có bản vá bảo mật, bạn phát hành `ocr-2` rồi ra bản app mới có mã mới. **[Bạn cần làm lâu dài]**

## 7. Giới hạn đã biết

- Độ chính xác đo trên ảnh mẫu rõ nét. Ảnh mờ, chữ nghệ thuật, chữ viết tay chưa đo.
- Chữ Nhật viết dọc chưa hỗ trợ.
- Bảng tiếng Nhật và số trong chữ Nhật còn sai nhiều. Có bảng bị mất cả một hàng, và các ô gần nhau có thể dính làm một.
- Ảnh không có chữ nhưng nhiều hạt hoặc vân sóng vẫn có thể ra vài chữ rác.
- Windows 10 trước bản 1903 không đọc được chữ nếu tên người dùng có ký tự ngoài bảng mã của máy.
- Phần mềm diệt virus có thể chặn `tesseract.exe` vì file chưa có chứng chỉ số. Khi đó app báo không đọc được.
- Mạng công ty chặn GitHub thì không tải được.

## 8. Phạm vi

- **Không làm ở bản đầu:** bôi đen chữ ngay trên ảnh, dịch, đọc chữ Nhật dọc, ngôn ngữ khác, chọn ngôn ngữ cho từng ảnh, gỡ từng ngôn ngữ trong app, chạy ở chế độ chụp cuộn (ảnh cuộn mở sẵn cửa sổ sửa, bấm **Lấy chữ** ở đó).

## 9. Tiêu chí hoàn thành

- File exe của app vẫn dưới 2 MB. Khi không lấy chữ, app không có tiến trình phụ nào.
- Đo bằng chính bộ đọc sẽ phát hành và code của app, trên 27 ảnh mẫu, với cả hai tổ hợp Anh + Việt và cả ba thứ tiếng:

| Ảnh | Tối thiểu |
|---|---|
| Đoạn văn Anh, Việt | 99% (cả ba thứ tiếng: Việt 98%) |
| Ô trong bảng Anh, Việt | 95% |
| Đoạn văn Nhật (cả ba thứ tiếng) | 96% |
| Ô trong bảng Nhật (cả ba thứ tiếng) | 70% |
| Ảnh không có chữ (trắng, dải màu, 3×3) | Không ra ký tự nào |

- Test tự động: phần đã che không lọt vào ảnh đưa cho bộ đọc; file sai mã bị từ chối; tiến trình đọc chạy với quyền thấp và bị tắt khi quá giờ; copy chữ rồi chuyển app không bị ảnh đè.
- Test bộ cài trên GitHub: nâng cấp giữ bộ đọc, gỡ thì xoá.
- Thử tay: ba luồng ở mục 2 trên máy thật, tải lần đầu, rút mạng giữa chừng, màn hình phóng 150%, gõ sửa bằng UniKey trong khung chữ, dán bảng vào Google Sheets.

## 10. Để người làm tự quyết

Hình icon, vị trí chính xác trong thẻ và khung, cách chia hàm bên trong từng file.
