# Lấy chữ từ ảnh: thiết kế

Ngày: 2026-12-30. Trạng thái: đang làm, đã xong phần đọc chữ và cửa sổ sửa. Dự kiến phát hành trong bản 1.4.0.

Ký hiệu: **[Bạn]** là điều bạn đã yêu cầu hoặc đã chọn. **[Đề xuất]** là lựa chọn của tôi, sửa được.

Bản bấm thử: [copy-text.html](../../mockups/copy-text.html) (vẽ trước khi bỏ các thẻ ở góc, nên phần đó đã cũ). Thiết kế chung của app: [2026-12-25-snipr-pro-design.md](2026-12-25-snipr-pro-design.md).

## 1. Mục đích

Lấy được chữ tiếng Anh, tiếng Việt và tiếng Nhật từ ảnh chụp màn hình để dán đi nơi khác, mà app vẫn nhẹ. **[Bạn]**

**Thành công nghĩa là:** kéo một vùng là có chữ trong clipboard, chữ tiếng Việt đúng dấu, ảnh không rời khỏi máy.

**Coi như thất bại nếu:** app nặng lên với người không dùng tính năng này, clipboard bị ghi đè lúc người dùng không ngờ, hoặc chữ nằm dưới phần đã che vẫn lấy ra được.

## 2. Luồng sử dụng

### 2.1 Khi chụp **[Bạn]**

1. Bấm `Win+Shift+S`, chọn **Lấy chữ** trên thanh công cụ (nằm giữa **Chụp cuộn** và **Lấy màu**) hoặc nhấn `T`.
2. Kéo vùng có chữ. Bấm vào cửa sổ hoặc nhấn `Enter` cũng dùng được như chế độ **Chụp**. **[Đề xuất]**
3. Cửa sổ sửa ảnh mở thẳng, với khung chữ ở mục 2.3 mở sẵn. Đọc xong thì chữ tự vào clipboard và nút ghi **Đã copy**.

Chế độ này chỉ copy chữ, không copy ảnh. Đóng cửa sổ thì ảnh vào mục **Ảnh gần đây**.

### 2.2 Từ popup của chụp thường **[Bạn]**

Popup có thêm nút **Lấy chữ** cạnh **Lưu** và **Ghim**. Bấm vào thì popup đóng, cửa sổ sửa mở như ở mục 2.1, và chữ thay cho ảnh trong clipboard. Popup rộng thêm từ 320 lên 362 px để đủ ba nút.

### 2.3 Trong cửa sổ sửa ảnh **[Bạn]**

- Công cụ **Lấy chữ** (phím `O`, vì `T` đã là công cụ gõ chữ) mở khung bên phải và đọc cả ảnh.
- Kéo một vùng thì chỉ đọc vùng đó. Nút **Cả ảnh** quay về đọc hết.
- Chữ trong khung sửa được. Bấm **Copy chữ** mới ghi vào clipboard. Khi đang chọn công cụ này, `Enter` hoặc `Ctrl+C` copy chữ rồi đóng cửa sổ, giống như copy ảnh. **[Đề xuất]**
- Khung ghi rõ **Đang đọc: Tiếng Việt, English**, có nút **Thêm ngôn ngữ**, và dòng nhắc **Chữ ra lạ? Có thể ảnh có ngôn ngữ chưa tải.** Cả nút và dòng nhắc ẩn khi đã có đủ ba thứ tiếng.
- Các chỗ đã đọc được tô xanh nhạt trên ảnh. Phần tô chỉ để xem, không vào ảnh xuất ra.
- Bấm **Lấy chữ** lần nữa để đóng khung. Chọn công cụ khác thì khung vẫn mở, để vừa che vừa xem chữ.

### 2.4 Các trạng thái của khung chữ

Mọi thứ về lấy chữ nằm trong khung này. Không có thẻ nào ở góc màn hình. **[Bạn]**

| Tiêu đề | Nội dung và nút |
|---|---|
| **Tải bộ đọc chữ** | "Chỉ tải một lần. Ảnh được đọc ngay trên máy, không gửi đi đâu." Danh sách ngôn ngữ kèm dung lượng, **Để sau**, **Tải 4,3 MB** |
| **Thêm ngôn ngữ** | Như trên, chỉ liệt kê ngôn ngữ chưa có, chọn sẵn hết |
| **Đang tải bộ đọc chữ** | Phần trăm và thanh tiến trình |
| **Chưa tải được bộ đọc chữ** | "Kiểm tra mạng rồi thử lại. Ảnh vừa chụp vẫn còn.", **Để sau**, **Thử lại** |
| **Đang đọc chữ…** | Không có nút |
| **Lấy chữ** | Ngôn ngữ đang dùng, ô chữ, **Copy chữ**, **Thêm ngôn ngữ** (nếu còn thiếu), **Cả ảnh** (nếu đang đọc một vùng) |
| **Không tìm thấy chữ** | "Clipboard được giữ nguyên. Thử kéo một vùng khác.", **Thêm ngôn ngữ**, **Cả ảnh** |
| **Ảnh quá lớn để đọc** | "Kéo một vùng nhỏ hơn trên ảnh." |
| **Không đọc được chữ** | "Clipboard được giữ nguyên.", **Thử lại** |

- Lần đầu chọn sẵn Tiếng Việt và English. Tiếng Nhật thì người dùng tự tích.
- Khung chữ thêm dòng **Có số trong chữ Nhật, nên kiểm tra lại.** khi trong chữ có cả chữ Nhật lẫn chữ số, vì đó là chỗ hay sai nhất.
- Khi phần lớn chữ Nhật cao dưới 16 px, dòng đó đổi thành **Chữ Nhật hơi nhỏ, dễ đọc sai. Hãy phóng to trang rồi chụp lại.** Đo trên trang giả lập: chữ MS PGothic 12 px đúng 14/38 mục, 24 px đúng 31/38. **[Bạn]**
- Kéo mép trái của khung chữ để đổi bề rộng, từ 290 đến 1200 px và không quá 2/3 cửa sổ. App nhớ bề rộng này cho lần sau. **[Bạn]**
- Vùng đang chọn để đọc có viền xanh kèm viền trắng để nhìn rõ trên cả ảnh tối và sáng; phần ngoài chỉ tối đi 25%. **[Bạn]**
- Con trỏ đang ở ô chữ thì `Ctrl+Z` / `Ctrl+Y` hoàn tác và làm lại phần chữ, mỗi lần khoảng một từ. Con trỏ không ở ô chữ thì hai phím này áp dụng cho ảnh. **[Bạn]**
- **Để sau** quay lại chữ đã đọc, hoặc đóng khung nếu chưa có chữ nào.
- **Đóng khung hoặc đóng cửa sổ là hủy việc đang chờ.** Tải thì vẫn chạy nốt để lần sau có sẵn, nhưng không còn chữ nào tự vào clipboard nữa. Mỗi lúc chỉ có một lượt tải, các cửa sổ dùng chung. **[Đề xuất]**

## 3. Quy tắc quan trọng

- **Phần đã che không bao giờ được đọc.** Bộ đọc chỉ nhận ảnh đã áp các vùng che và đã cắt. Che thêm hoặc cắt ảnh khi khung chữ đang mở thì đọc lại ngay. **[Đề xuất]**
- **Phần đã đọc rồi thì không đọc lại.** Mỗi ảnh nhớ chữ của 10 phần đọc gần nhất, kèm chữ đã sửa tay. Đóng rồi mở lại khung, undo vùng che, chọn lại vùng cũ hoặc mở lại ảnh gần đây thì chữ hiện ngay. Chỉ dùng lại khi vùng đọc, các vùng che và ngôn ngữ đã tải đều giống hệt; lần đọc lỗi không được nhớ. Chỉ nằm trong bộ nhớ, mất khi thoát app. **[Bạn]**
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
- **Tách ảnh thành từng dòng chữ trước khi đọc.** App tìm các dòng theo nét đậm nhạt, bỏ ảnh chụp, đường kẻ, khung viền và vạch thụt lề của trình soạn code, rồi xếp chúng lên nền trắng, dòng này dưới dòng kia. Nhờ vậy bảng có kẻ ô đọc được. Nhiều chữ thì chia thành nhiều tờ để vẫn phóng được 3 lần, đọc hai tờ cùng lúc. Không tìm ra chữ theo cách này thì đọc cả ảnh. **[Bạn]**
- Dùng mọi ngôn ngữ đã tải cùng lúc. Lần đo trước cho thấy độ chính xác giảm rất ít (Việt 99,1%, Nhật 97,4%). Người dùng không phải chọn ngôn ngữ cho từng ảnh.
- **Chữ Nhật được đọc lại theo từng cụm nhỏ**, để các cột ít dính nhau. Đọc lại khi dòng có chữ Nhật, khi dòng chắc chắn dưới 80%, hoặc khi trong ảnh có dòng nào là chữ Nhật. Lần đọc lại chạy hai lượt cùng lúc: mọi ngôn ngữ, và chỉ tiếng Nhật; mỗi cụm lấy kết quả chắc chắn hơn (chữ Latin không dấu chắc chắn dưới 90% phải hơn bản tiếng Nhật 10 điểm). Chỉ dùng kết quả đọc lại khi hơn 1/4 số chữ là chữ Nhật.
- Không cắt nhỏ tiếng Anh và tiếng Việt: các mẩu ngắn như `-f` đọc riêng thì bị nhận nhầm thành chữ Nhật. Đo trên 9 ảnh mã lệnh: đọc cả dòng đúng 96,0%, cắt từng từ 90,1%, đọc cả ảnh 95,3%.
- **Dòng ngắn** như `fi` hay `'') ;;` đứng riêng thì bị nhận nhầm thành `Fi`, `33`. Khi dòng như vậy chắc chắn dưới 95% (dưới 85% nếu chủ yếu là số hoặc ký hiệu) và ảnh không có chữ Nhật, app đọc lại nó cạnh dòng dài phía trên và phía dưới, rồi lấy bản chắc chắn nhất trong các lần đọc. **[Bạn]**
- **Số 0 có gạch chéo** của font code như Consolas bị nhận nhầm thành 9, 8 hoặc @. App xoá gạch chéo trước khi đọc. Điều kiện nhận ra số 0 được đo trên khoảng 600 chữ, 12 font, 12 cỡ, gồm cả tiếng Việt và tiếng Nhật. **[Bạn]**
- Đo được so với đọc cả ảnh: bảng Nhật từ 78,1% lên 79,9%, bảng lẫn nhiều tiếng từ 81,9% lên 86,9%, đoạn văn Nhật 97,6% còn 97,5%. Màn hình 4K kín chữ: Anh, Việt khoảng 8 giây, có tiếng Nhật khoảng 12 đến 15 giây. Bảng tính 1008 ô số: khoảng 7 giây, đúng 964 ô, so với 878 ô khi không đọc lại.
- Bộ đọc trả về từng từ kèm vị trí. App ghép lại thành dòng, bỏ khoảng trắng thừa giữa các chữ Nhật, và đặt phím Tab ở chỗ khoảng cách rộng hơn 1,5 lần chiều cao dòng, để dán bảng vào Excel ra đúng ô. Đây là phần đoán nên có thể sai với bảng dày cột. **[Đề xuất]**
- Cụm chữ có độ chắc chắn dưới 10% bị bỏ. Khi phải đọc cả ảnh, từ dưới 30% bị bỏ (20% khi chỉ đọc tiếng Nhật), để ảnh không có chữ ít ra ký tự rác.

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
- Bảng tiếng Nhật và số trong chữ Nhật còn sai nhiều. Các ô gần nhau vẫn có thể dính làm một, và số có thể mất dấu chấm.
- Chữ Nhật cao khoảng 11 px (cỡ chữ 12 px) thường sai. Đã thử dữ liệu `tessdata_best` ngày 2026-12-31: chậm hơn 2–3 lần mà không đọc chữ nhỏ tốt hơn rõ rệt, nên không dùng.
- Chữ nằm trên ảnh chụp bị bỏ qua nếu trong vùng còn chữ khác.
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
