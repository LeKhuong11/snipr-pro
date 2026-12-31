# Kế hoạch: Lấy chữ từ ảnh

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Lấy chữ Anh, Việt, Nhật từ ảnh ở ba chỗ (khi chụp, trên popup, trong cửa sổ sửa ảnh) bằng Tesseract tải về khi cần.

**Architecture:** Phần thuần logic (chuẩn bị ảnh, ghép chữ) nằm trong `src/ocr/`, không dùng Win32. Tesseract chạy ở tiến trình riêng quyền thấp, nhận ảnh qua stdin và trả TSV qua stdout. Việc chậm chạy ở luồng khác rồi đánh thức cửa sổ, giống `Updater` hiện có.

**Tech Stack:** Rust 1.101.0 (`x86_64-pc-windows-gnu`), crate `windows` 0.101.0, Tesseract 5.5.6, Leptonica 1.87.0, GitHub Actions `windows-2025`, WiX 3.14.

**Spec:** [2026-12-30-copy-text-design.md](../../docs/superpowers/specs/2026-12-30-copy-text-design.md). Bản bấm thử: [copy-text.html](../../docs/mockups/copy-text.html).

## Bối cảnh cho session mới

- **Cách làm:** một session làm lần lượt các task (superpowers:executing-plans), cuối cùng một lượt review độc lập. Dừng ở cuối mỗi giai đoạn. Trả lời người dùng bằng tiếng Việt đơn giản.
- **Điểm xuất phát:** nhánh `develop`, commit `dd443b5`, bản 1.3.0; 124 test chạy, 6 test `#[ignore]`. Spec, kế hoạch này và bản bấm thử có thể chưa commit.
- **Đã chốt, không bàn lại:** Tesseract cho cả ba thứ tiếng, tải khi cần, khung chữ bên phải. Lý do ở spec mục 4.1.
- **Nhánh `origin/ocr-trial`** (nhánh mồ côi) chứa bài đo cũ: ảnh ở `img/`, đáp án `truth.json`, cách chấm trong `measure.py`. Lấy file bằng `git archive origin/ocr-trial img truth.json | tar -x -C tests/ocr`, không merge. Không xoá nhánh này khi chưa hỏi.
- **Máy này không có `gh`, Pillow, Tesseract, WiX, Visual Studio.** `ocr/build.ps1` và `ocr/pack.ps1` chỉ chạy được trên GitHub.
- **Xem kết quả trên GitHub:** gọi API công khai không đăng nhập, giới hạn 60 lần/giờ, nên hỏi mỗi 75 giây trở lên. Log cần đăng nhập mới xem được, vì vậy workflow phải in số đo và lỗi bằng `::notice::` và `::error::` (xem `installer/test.ps1`), rồi đọc qua `check-runs/<job id>/annotations`.
- **Quy tắc mạng:** skill `rust` ghi chỉ `src/update.rs` được dùng mạng. Spec này đã thêm `src/ocr/files.rs`; Task 11 sửa lại skill.

## Global Constraints

- Không thêm crate mới. Chỉ thêm feature của crate `windows`: `Win32_Storage_Compression`, `Win32_System_JobObjects`.
- File exe của app dưới 2 MB.
- Theo skill `rust` của dự án: không `unwrap()`/`expect()` ngoài test, mỗi khối `unsafe` có `// SAFETY:`, Win32 chỉ nằm trong `src/platform/`.
- Code, comment, commit bằng tiếng Anh. Chữ trên giao diện bằng tiếng Việt, đúng nguyên văn như spec mục 2.
- **Không commit, push hay tạo tag nếu người dùng chưa đồng ý.** Commit một dòng, không kèm dòng đồng tác giả, dùng danh tính LeKhuong11. Bước "Commit" dưới đây nghĩa là hỏi rồi mới làm.
- Không cài Tesseract, WiX hay công cụ lạ vào máy người dùng. Bộ đọc chỉ chạy trên GitHub cho tới khi `ocr-1` được phát hành.
- Khoá ký `C:\Users\RCVN\.snipr-pro\signing.key` không được đọc, in hay commit trong kế hoạch này.
- Kiểm tra sau mỗi task: `cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, `cargo test`. Trong Bash cần `export PATH="/c/Users/RCVN/.cargo/bin:$PATH"`.
- Dừng cho người dùng thử ở cuối mỗi giai đoạn A, B, C, D.

## Review Focus

1. Người dùng đóng thẻ hoặc chụp tiếp khi đang đọc hay đang tải: chữ cũ không được tự vào clipboard (Task 7).
2. Che thêm trong lúc lần đọc trước chưa xong: kết quả cũ, có chữ vừa bị che, không được hiện ra (Task 9).
3. File bộ đọc bị phần mềm diệt virus xoá hoặc bị hỏng sau khi tải: app mời tải lại, không treo (Task 5).
4. Ảnh rất nhỏ (vài px) hoặc ảnh cuộn rất dài: không chia cho 0, không treo, báo đúng thẻ (Task 1, Task 4).
5. Bộ đọc in rất nhiều ra stdout khi app chưa gửi xong ảnh: không bị kẹt hai chiều (Task 3).

## File Structure

| File | Trách nhiệm |
|---|---|
| `src/ocr/mod.rs` (mới) | `Language`, khai báo module |
| `src/ocr/prepare.rs` (mới) | Ảnh màu → ảnh xám, đảo, phóng to, dạng BMP |
| `src/ocr/reading.rs` (mới) | TSV → dòng, ô, chữ |
| `src/ocr/pieces.rs` (mới) | Tách ảnh thành từng dòng và từng cụm chữ, xếp lại cho dễ đọc |
| `src/ocr/zeros.rs` (mới) | Xoá gạch chéo trong số 0 của font code |
| `src/ocr/engine.rs` (mới) | Gọi bộ đọc cho một ảnh |
| `src/ocr/files.rs` (mới) | Danh sách file, tải, kiểm tra, cài |
| `src/platform/sandbox.rs` (mới) | Chạy một exe với quyền thấp, có giới hạn |
| `src/platform/compression.rs` (mới) | Giải nén LZMS bằng Windows |
| `src/task.rs` (mới) | Việc chạy ở luồng khác, có thể bỏ kết quả |
| `src/ui/card/` (`mod.rs`, `layout.rs`, `window.rs`) | Cách vẽ, sắp chỗ và cửa sổ của thẻ báo bản mới; phần sắp chỗ dùng chung với khung chữ |
| `src/ocr/download.rs` (mới) | Lượt tải mà mọi cửa sổ cùng theo dõi |
| `src/ui/text_panel.rs` (mới) | Khung chữ trong cửa sổ sửa |
| `.github/workflows/ocr.yml`, `ocr/build.ps1`, `ocr/pack.ps1` (mới) | Build, đo, phát hành bộ đọc |
| `tests/ocr/` (mới) | 27 ảnh mẫu và `truth.json`: 20 ảnh chép từ nhánh `ocr-trial`, thêm 7 bảng có chữ Nhật (ảnh bịa) |

---

## Giai đoạn A: bộ đọc

### Task 1: Chuẩn bị ảnh

**Files:** Create `src/ocr/mod.rs`, `src/ocr/prepare.rs`. Modify `src/main.rs` (thêm `mod ocr;`).

**Interfaces — Produces:**
```rust
pub enum Language { English, Vietnamese, Japanese }        // Clone, Copy, Debug, PartialEq, Eq
impl Language {
    pub const ALL: [Self; 3];                              // thứ tự: Vietnamese, English, Japanese (thứ tự hiển thị)
    pub fn name(self) -> &'static str;                     // "Tiếng Việt", "English", "日本語"
    pub fn code(self) -> &'static str;                     // "vie", "eng", "jpn"
}
pub struct Prepared { pub bmp: Vec<u8>, pub zoom: i32 }
pub fn prepare(image: &Image) -> Option<Prepared>;         // None: quá lớn
```

- [x] **Step 1: Viết test trong `prepare.rs`**
  - `the_picture_is_enlarged_as_far_as_the_limits_allow`: hàm `zoom_for(width, height) -> Option<i32>` cho `(100, 100) → Some(3)`, `(3840, 2160) → Some(2)`, `(1000, 20_000) → Some(1)`, `(1000, 32_001) → None`, `(1, 1) → Some(3)`.
  - `dark_pictures_are_inverted`: ảnh 10×10 nền `#1B1D21` có một điểm trắng cho ra góc ảnh sáng (> 200); ảnh nền trắng giữ nguyên góc 255.
  - `the_header_matches_the_data`: ảnh 3×2 cho `bmp` xám 8 bit, 9×6, đầu file 54 byte, mỗi hàng đệm thành 12 byte, phần sau dài đúng 72 byte.
  - `flat_areas_stay_flat`: ảnh một màu xám 128 cho ra mọi điểm bằng 128 (hệ số nội suy cộng lại bằng 1).
- [x] **Step 2:** `cargo test ocr::prepare` → FAIL vì chưa có hàm.
- [x] **Step 3: Viết `prepare`.** Hằng số `MAX_ZOOM = 3`, `MAX_PIXELS = 40_000_000`, `MAX_SIDE = 32_000`. Xám theo hệ số 0.299/0.587/0.114. Nền tối khi trung vị độ sáng < 128. Phóng to bằng nội suy bậc ba (a = −0.5, cùng công thức Pillow đã dùng khi đo), tách hai chiều, hệ số tính sẵn cho từng pha, mẫu ngoài mép lấy điểm mép, kết quả kẹp về 0–255.
- [x] **Step 4:** `cargo test ocr::prepare` → PASS.
- [x] **Step 5: Commit** `feat: prepare pictures for text recognition`

### Task 2: Ghép chữ từ kết quả

**Files:** Create `src/ocr/reading.rs`.

**Interfaces — Produces:**
```rust
pub struct Cell { pub text: String, pub area: Rect }       // area theo điểm ảnh của ảnh gốc
pub struct Reading { pub lines: Vec<Vec<Cell>> }           // Clone, Debug, Default, PartialEq
impl Reading {
    pub fn parse(tsv: &str, zoom: i32, min_confidence: f32) -> Self;
    pub fn text(&self) -> String;                          // ô cách nhau '\t', dòng cách nhau '\n'
    pub fn is_empty(&self) -> bool;
}
pub fn has_doubtful_numbers(text: &str) -> bool;           // có cả chữ Nhật và chữ số
pub fn is_mostly_japanese(text: &str) -> bool;             // có nên đọc lại chỉ bằng tiếng Nhật không
```

TSV của Tesseract có 12 cột: `level page_num block_num par_num line_num word_num left top width height conf text`. Chỉ lấy `level == 5`. Dòng mới khi `(block, par, line)` đổi.

- [x] **Step 1: Viết test**, dùng hàm phụ `row(line, left, width, conf, text)` cao 30, `zoom` 3:
  - `words_far_apart_become_cells`: `#1001` tại 0–90, `Hoàn` tại 300–360, `tất` tại 372–420 → `"#1001\tHoàn tất"`, ô thứ hai có `area == Rect::new(100, 0, 140, 10)`.
  - `japanese_words_have_no_spaces_between_them`: `注文`, `番号`, `1002`, `の` sát nhau → `"注文番号 1002 の"`.
  - `uncertain_and_empty_words_are_dropped`: `conf` 29.9 và chữ `" "` bị bỏ; ảnh chỉ có chúng cho `is_empty() == true`.
  - `damaged_rows_are_skipped`: dòng thiếu cột, số không hợp lệ, chuỗi rỗng → không panic, các dòng đúng vẫn còn.
  - `japanese_with_digits_is_doubtful`: `"合計 12,490円"` true; `"合計"`, `"Total 12"`, `"Tổng 12"` false.
- [x] **Step 2:** `cargo test ocr::reading` → FAIL.
- [x] **Step 3: Viết.** `CELL_GAP = 1.5` lần chiều cao từ cao nhất trong dòng. Chữ Nhật: U+3000–30FF, U+3400–9FFF, U+FF00–FFEF. Hai từ cùng là chữ Nhật ở chỗ tiếp giáp thì nối liền, còn lại cách một dấu cách. Toạ độ chia `zoom`: mép trái/trên làm tròn xuống, mép phải/dưới làm tròn lên.
- [x] **Step 4:** `cargo test ocr::reading` → PASS.
- [x] **Step 5: Commit** `feat: turn recognized words into lines and cells`

### Task 3: Chạy chương trình với quyền thấp

**Files:** Create `src/platform/sandbox.rs`. Modify `src/platform/mod.rs`, `Cargo.toml`.

**Interfaces — Produces:**
```rust
/// Runs `exe` with `arguments`, feeds it `input` and returns what it prints.
pub fn run(exe: &Path, arguments: &[&OsStr], input: Vec<u8>, timeout: Duration) -> Result<Vec<u8>>;
```
Lỗi khi: không chạy được, quá giờ (tiến trình bị tắt), mã thoát khác 0, hoặc in quá `MAX_OUTPUT = 32 MiB`.

- [x] **Step 1: Viết test** với chương trình có sẵn trong `System32`:
  - `the_program_runs_with_low_rights`: `whoami.exe /groups` in ra `S-1-16-4096`.
  - `large_input_and_output_do_not_block_each_other`: `findstr.exe x` nhận 4 MiB gồm các dòng `"x…\n"` dài 64 byte, trả lại đủ số dòng.
  - `a_program_that_takes_too_long_is_ended`: `ping.exe -n 30 127.0.0.1`, giờ hạn 300 ms → `Err`, tổng thời gian dưới 3 giây.
  - `a_failure_is_reported`: `findstr.exe x` với đầu vào không có `x` → `Err`.
  - `it_cannot_start_other_programs`: `cmd.exe /c whoami` → `Err`.
- [x] **Step 2:** `cargo test platform::sandbox` → FAIL.
- [x] **Step 3: Viết.** Token của tiến trình hiện tại → `CreateRestrictedToken(DISABLE_MAX_PRIVILEGE)` → mức toàn vẹn Low (`S-1-16-4096`) → `CreateProcessAsUserW` với `CREATE_SUSPENDED | DETACHED_PROCESS | EXTENDED_STARTUPINFO_PRESENT` (không có console, để `conhost` không tính vào giới hạn một tiến trình), chỉ kế thừa đúng ba handle qua `PROC_THREAD_ATTRIBUTE_HANDLE_LIST`; stderr vào `NUL`. Gán vào job `KILL_ON_JOB_CLOSE`, `ACTIVE_PROCESS` = 1, `PROCESS_MEMORY` = 2 GiB rồi mới `ResumeThread`. Tham số nối theo quy tắc trích dẫn của `CommandLineToArgvW`. Ghi stdin ở luồng riêng, đọc stdout ở luồng riêng, luồng gọi chờ tiến trình tới hạn; quá hạn thì đóng job để hai luồng kia thoát. Mỗi handle có một chủ và đóng trong `Drop`.
- [x] **Step 4:** `cargo test platform::sandbox` → PASS.
- [x] **Step 5: Commit** `feat: run helper programs with low rights and limits`

### Task 4: Gọi bộ đọc, build và đo trên GitHub

**Files:** Create `src/ocr/engine.rs`, `.github/workflows/ocr.yml`, `ocr/build.ps1`, `ocr/pack.ps1`, `ocr/LICENSES.txt`, `tests/ocr/*`. Modify `scripts/publish.ps1`.

**Interfaces — Consumes:** `prepare`, `Reading::parse`, `sandbox::run`. **Produces:**
```rust
pub enum Failure { TooLarge, Engine }                      // Clone, Copy, Debug, PartialEq
pub fn read(folder: &Path, image: &Image, languages: &[Language]) -> Result<Reading, Failure>;
```

- [x] **Step 1: Viết test**
  - `a_picture_that_is_too_large_is_refused`: ảnh 1×32.001 → `Err(Failure::TooLarge)` mà không cần có bộ đọc.
  - `a_missing_engine_is_an_error`: thư mục rỗng → `Err(Failure::Engine)`.
  - `#[ignore] accuracy_of_the_released_engine`: đọc thư mục từ biến môi trường `SNIPR_OCR_DIR`; chạy 27 ảnh trong `tests/ocr/` qua `read` với `[English, Vietnamese]` và cả ba; so ngưỡng ở spec mục 9; in điểm và thời gian từng nhóm. Thêm ảnh trắng, ảnh dải màu chuyển và ảnh 3×3: đều phải `is_empty()`. Thêm ảnh 3840×2160 ghép từ các ảnh mẫu: xong trong 30 giây; in thời gian. Cách chấm chép từ `measure.py` của nhánh `ocr-trial` (khoảng cách sửa chữ, chuẩn hoá khoảng trắng; không chuẩn hoá NFC).
- [x] **Step 2:** `cargo test ocr::engine` → FAIL.
- [x] **Step 3: Viết `read`.** Tham số: `stdin stdout --tessdata-dir . -l <mã nối bằng +, theo thứ tự eng, vie, jpn> --psm 6 -c tessedit_create_tsv=1`, chạy ngay trong `<folder>` vì Tesseract không nhận đường dẫn có chữ ngoài bảng mã. `TIMEOUT = 30 s`. `MIN_CONFIDENCE = 30.0`, chỉ tiếng Nhật thì 20.0. Đọc lần hai chỉ bằng tiếng Nhật khi `is_mostly_japanese`.
- [x] **Step 4:** `cargo test ocr::engine` → PASS (test đo bị bỏ qua trên máy này).
- [x] **Step 5: Viết `ocr/build.ps1`.** Lấy mã nguồn đúng commit và dừng nếu `git rev-parse HEAD` khác:
  - Leptonica `13275a278eb55b5746e33f95fbf5a2c8f604b3ab`: `BUILD_SHARED_LIBS=OFF`, `SW_BUILD=OFF`, và `OFF` cho `ENABLE_ZLIB`, `ENABLE_PNG`, `ENABLE_GIF`, `ENABLE_JPEG`, `ENABLE_TIFF`, `ENABLE_WEBP`, `ENABLE_OPENJPEG`.
  - Tesseract `fd17c671c51d6f752f5497345b8cd789297042a6`: `BUILD_SHARED_LIBS=OFF`, `SW_BUILD=OFF`, `BUILD_TRAINING_TOOLS=OFF`, `DISABLED_LEGACY_ENGINE=ON`, `GRAPHICS_DISABLED=ON`, `DISABLE_TIFF=ON`, `DISABLE_ARCHIVE=ON`, `DISABLE_CURL=ON`, `OPENMP_BUILD=OFF`, `ENABLE_CCACHE=OFF`.
  - Cả hai: Release, `CMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded`.
  - Gắn `ocr/utf8.manifest` vào `tesseract.exe` bằng `mt.exe`, rồi thử nạp cả ba ngôn ngữ trong thư mục có tên `Đọc chữ 文字`.
  - Dữ liệu ngôn ngữ từ `tessdata_fast` commit `87416418657359cb625c412a48b6e1d6d41c29bd`.
  - Dừng nếu `dumpbin /dependents tesseract.exe` có DLL ngoài `KERNEL32`, `USER32`, `ADVAPI32`, `WS2_32`, `bcrypt`. Có `WS2_32` thì ghi rõ hàm nào kéo theo và báo người dùng, vì spec nói bản build không có phần mạng.
- [x] **Step 6: Viết `ocr/pack.ps1`.** Nén từng file bằng `Compress` của `cabinet.dll` (LZMS, số hiệu 5) thành `<tên>.lzms`; in bảng Rust `File { name, packed_size, size, packed_hash, hash }` ra thông báo của lần chạy, để chép vào `files.rs`. Mỗi lần build ra một exe khác nhau, nên chỉ chép bảng của lần chạy theo tag `ocr-1`.
- [x] **Step 7: Viết `ocr.yml`.** Chạy khi push nhánh `ocr-build` hoặc tag `ocr-*`. Một job: build → `cargo test --release -- --ignored accuracy_of_the_released_engine` với `SNIPR_OCR_DIR` → pack → tải lên artifact. Job `publish` chỉ chạy với tag, quyền `contents: write`, dùng đúng artifact đã đo: `gh release create $tag … --verify-tag --latest=false`, kèm `LICENSES.txt`. Các action khoá theo mã commit như `build.yml`.
- [x] **Step 8:** Trong `scripts/publish.ps1`, thêm `--latest` vào `gh release create`, để bản app luôn là bản Latest.
- [x] **Step 9: Hỏi người dùng** rồi push nhánh `ocr-build`. Kết quả cần: test đo PASS. Không đạt ngưỡng thì dừng và báo số đo, không hạ ngưỡng.
- [x] **Step 10: Commit** `feat: build and measure the text recognition engine`

**Dừng: báo người dùng độ chính xác, dung lượng, thời gian. Xin đồng ý phát hành tag `ocr-1`.** Sau khi phát hành, kiểm tra `releases/latest/download/update.txt` và `snipr-pro.msi` vẫn trỏ về bản app.

---

## Giai đoạn B: tải và lấy chữ khi chụp

### Task 5: Tải và kiểm tra file

**Files:** Create `src/ocr/files.rs`, `src/platform/compression.rs`. Modify `src/platform/mod.rs`, `src/update.rs` (`from_hex` thành `pub(crate)`), `Cargo.toml`.

**Interfaces — Consumes:** bảng `File` của Task 4, `http::get`, `crypto::sha256`. **Produces:**
```rust
// platform/compression.rs
pub fn decompress(packed: &[u8], size: usize) -> Result<Vec<u8>>;     // Err nếu không ra đúng `size` byte
// ocr/files.rs
pub fn folder() -> Option<PathBuf>;                                    // %LOCALAPPDATA%\snipr-pro\ocr
pub fn installed(folder: &Path) -> Vec<Language>;                      // rỗng nếu thiếu hoặc sai tesseract.exe
pub fn present(folder: &Path) -> Vec<Language>;                        // file ngôn ngữ đúng mã, kể cả khi exe thiếu
pub fn download_size(folder: &Path, languages: &[Language]) -> usize;  // chỉ tính file còn thiếu
pub fn install(folder: &Path, languages: &[Language], progress: &AtomicU32) -> Result<()>;
pub fn megabytes(bytes: usize) -> String;                              // "4,9 MB"
```

- [x] **Step 1: Viết test**, với `install_with(folder, files, get, progress)` nhận bảng file và hàm tải giả:
  - `only_missing_files_are_downloaded`: file đã đúng mã thì `get` không được gọi cho nó.
  - `a_file_with_the_wrong_hash_is_never_kept`: sai `packed_hash` → `Err`, `decompress` không được gọi, thư mục không có file mới.
  - `a_failed_download_keeps_what_is_done`: file thứ hai lỗi → file thứ nhất còn; gọi lại chỉ tải phần thiếu.
  - `a_damaged_or_deleted_engine_counts_as_missing`: đổi một byte hoặc xoá `tesseract.exe` → `installed` rỗng, `present` vẫn còn ngôn ngữ.
  - `progress_covers_all_files`: tiến độ tăng dần và kết thúc ở 100.
  - `sizes_are_shown_the_vietnamese_way`: `4_900_000 → "4,9 MB"`.
  - `decompress` với dữ liệu mẫu nén sẵn trong test; dữ liệu cụt hoặc sai `size` → `Err`.
  - `#[ignore] the_released_files_install`: tải thật `ocr-1` vào thư mục tạm rồi `installed` ra đủ ba thứ tiếng.
- [x] **Step 2:** `cargo test ocr::files platform::compression` → FAIL.
- [x] **Step 3: Viết.** Đường dẫn `/LeKhuong11/snipr-pro/releases/download/ocr-1/<tên>.lzms`. Kiểm tra `packed_hash` trước khi giải nén, `hash` sau khi giải nén; ghi `<tên>.new` rồi đổi tên. Giới hạn của `http::get` là `packed_size`.
- [x] **Step 4:** Test thường → PASS. `cargo test -- --ignored the_released_files_install` → PASS (cần mạng, chỉ đụng thư mục tạm).
- [x] **Step 5: Commit** `feat: download and verify the text recognition files`

### Task 6: Các thẻ

> **Đã thay ngày 2026-12-31:** người dùng muốn mở thẳng cửa sổ sửa, không có thẻ nhỏ. `text_card.rs` đã bỏ, nội dung chuyển vào `text_panel.rs` ở Task 9.

**Files:** Create `src/ui/text_card.rs`. Modify `src/ui/mod.rs`, `src/config/layout.rs`, `src/config/behavior.rs`, `src/ui/update_card.rs`.

**Interfaces — Produces:**
```rust
pub enum Content {
    /// Languages with their size and whether they start out ticked.
    Languages { is_first: bool, engine_size: usize, choices: Vec<(Language, usize, bool)> },
    Downloading(Arc<AtomicU32>),
    /// Kèm ngôn ngữ đã chọn, để **Thử lại** trả về `Choice::Download`.
    DownloadFailed(Vec<Language>),
    Reading,
    Copied { text: String, languages: Vec<Language> },
    NothingFound,
    TooLarge,
    ReadFailed,
}
pub enum Choice { Close, Download(Vec<Language>), Retry, Edit, AddLanguages }   // Clone, Debug, PartialEq
pub struct TextCard;
impl TextCard {
    pub fn show(graphics: Rc<Graphics>, owner: WindowRef, content: Content, monitor: &Monitor) -> Result<Self>;
    pub fn choice(&self) -> Option<Choice>;                // None khi thẻ còn mở
    pub fn is(&self, window: WindowRef) -> bool;
}
```

- [x] **Step 1: Viết test**, theo mẫu của `update_card.rs`:
  - `everything_fits_on_the_card_at_common_scales` cho mọi `Content` ở tỉ lệ 1.0, 1.25, 1.5, 2.0.
  - `buttons_answer_where_they_are_drawn`.
  - `the_download_button_shows_the_ticked_total`: bỏ tích và tích lại thì chữ trên nút đổi; không tích gì thì nút không bấm được.
  - `japanese_numbers_add_a_warning`: `Copied` có `has_doubtful_numbers` thì thẻ có dòng nhắc, không thì không.
  - `the_excerpt_has_whole_lines`: 10 dòng dài, có `\t` → đúng 3 dòng, không dòng nào rộng hơn thẻ.
  - `#[ignore] pictures_of_text_cards`: xuất ảnh sáng và tối để xem.
- [x] **Step 2:** `cargo test ui::text_card` → FAIL.
- [x] **Step 3: Viết.** Tiêu đề, câu chữ và nút theo bảng ở spec mục 2.4. Dùng `card::draw_back`, `draw_button`, `draw_close`. `TEXT_CARD_VISIBLE_MS = 12_000` cho các thẻ tự đóng; rê chuột vào thì dừng đếm. Popup ảnh sẽ rộng ra ở Task 8, nên `update_card` cần hằng `CARD_WIDTH = 320` riêng trong `layout::update_card` để không đổi theo; thẻ chữ dùng `layout::text_card::CARD_WIDTH = 362`.
- [x] **Step 4:** Test → PASS. Xem ảnh xuất ra, so với bản bấm thử.
- [x] **Step 5: Commit** `feat: add cards for reading text`

### Task 7: Chế độ Lấy chữ khi chụp

> **Đã thay ngày 2026-12-31:** `Outcome::Text` mở `Editor` với `Start::ReadingText`. `text_reader.rs` đã bỏ, việc đọc nằm trong `src/ui/editor/reading.rs` (`editor.rs` đã tách thành thư mục `src/ui/editor/`).

**Files:** Create `src/task.rs`. Modify `src/selection.rs`, `src/ui/overlay.rs`, `src/ui/icons.rs`, `src/platform/window.rs`, `src/platform/clipboard.rs`, `src/update.rs`, `src/app.rs`, `src/main.rs`, `src/config/behavior.rs`.

**Interfaces — Consumes:** Task 4, 5, 6. **Produces:**
```rust
// platform/window.rs: đổi tên UpdateSender → Waker, WindowRef::update_sender → waker, Event::UpdateChanged → Event::Woken
// task.rs
pub struct Task<T>;                                        // bỏ (drop) Task là bỏ luôn kết quả
impl<T: Send + 'static> Task<T> {
    pub fn start(waker: Waker, work: impl FnOnce() -> T + Send + 'static) -> Self;
    pub fn take(&self) -> Option<T>;                       // Some đúng một lần
}
// selection.rs: Mode::Text, Outcome::Text(Rect)
// platform/clipboard.rs
pub fn write_captured_text(owner: WindowRef, text: &str) -> Result<()>;   // như write_text, chặn cloud
```

- [x] **Step 1: Viết test**
  - `selection.rs`: `text_mode_selects_like_a_capture`: kéo, bấm cửa sổ, `WholeMonitor` đều cho `Outcome::Text` với cùng vùng như `Mode::Capture`.
  - `overlay.rs`: `toolbar_buttons_fit_the_opening_monitor` thêm kiểm tra thứ tự Capture, Scroll, Text, Color, Close, và thanh vừa màn hình 1366 px ở tỉ lệ 1.25.
  - `task.rs`: `a_result_is_taken_once`; `a_dropped_task_does_not_deliver`.
  - `app.rs`: tách phần quyết định thành hàm thuần `fn after_reading(result: Result<Reading, Failure>) -> (Option<String>, Content)`; test `only_found_text_reaches_the_clipboard` cho bốn trường hợp: có chữ → `Some`; rỗng, `TooLarge`, `Engine` → `None`.
- [x] **Step 2:** `cargo test` → các test mới FAIL.
- [x] **Step 3: Viết.**
  - Bỏ `#[allow(dead_code)]` trước `mod ocr;` trong `src/main.rs`.
  - Thanh chụp: mục **Lấy chữ** rộng 100, icon `Icon::ReadText` mới; phím `T` bật/tắt như `C`. Gợi ý: `Kéo chọn vùng có chữ  ·  Bấm chọn cửa sổ  ·  Enter cả màn hình  ·  Esc hủy`.
  - `src/text_reader.rs`: `TextReader` giữ một `Job` (ảnh, thẻ, lượt đọc) và một `Download`. Bỏ `Job` là đóng thẻ và bỏ luôn kết quả; `App` chỉ giữ `text_reader`.
  - `TextReader::read(picture)`: chưa có ngôn ngữ → thẻ `Languages`; có rồi → thẻ `Reading` và `Task` gọi `engine::read`. Trong `Task`, kiểm tra `files::installed` ngay trước khi đọc; rỗng → quay về thẻ `Languages`.
  - `Event::Woken` xử lý cả bản cập nhật lẫn hai `Task`.
  - Đóng thẻ hoặc bắt đầu chụp mới: bỏ `Job`. `Download` vẫn chạy; xong mà không còn thẻ đang chờ nó thì không đọc gì.
  - Chọn sẵn ngôn ngữ: `files::present`, nếu rỗng thì Tiếng Việt và English.
  - `Outcome::Text`: thêm ảnh vào `recent`, không ghi ảnh vào clipboard. **Xem và sửa** và **Mở ảnh** lấy lại document bằng `recent.take_image` như `Next::Edit`.
  - `try_capture` gọi `text_reader.cancel()` giống như đóng `popup`; `arrange_card` nhường khi có một trong hai.
- [x] **Step 4:** `cargo test`, `fmt`, `clippy` → PASS. `cargo test --release -- --ignored --nocapture overlay_opens_fast` → vẫn dưới 100 ms (test này chớp màn hình, báo người dùng trước).
- [x] **Step 5: Commit** `feat: copy text straight from the screen`

**Dừng: người dùng thử** tải lần đầu, để sau, rút mạng giữa chừng, đóng thẻ khi đang tải, ba thứ tiếng, vùng không có chữ.

---

## Giai đoạn C: popup và cửa sổ sửa

### Task 8: Nút Lấy chữ trên popup

**Files:** Modify `src/ui/popup.rs`, `src/config/layout.rs`, `src/app.rs`.

**Interfaces — Consumes:** `Start::ReadingText`. **Produces:** `Next::ReadText`.

- [ ] **Step 1: Viết test** `three_buttons_fit_beside_the_thumbnail`: ở tỉ lệ 1.0, 1.25, 1.5, ba nút không chồng nhau, nằm trong thẻ, và `hit` ở giữa mỗi nút trả đúng `Target::Save`, `Pin`, `ReadText`.
- [ ] **Step 2:** `cargo test ui::popup` → FAIL.
- [ ] **Step 3: Viết.** `popup::CARD_WIDTH = 362`; nút **Lấy chữ** bên phải **Ghim**. `PopupClosed` với `Next::ReadText` mở cửa sổ sửa như `Next::Edit`, nhưng với `Start::ReadingText`. Khi chữ đã được nhớ từ lần trước, `show_text_again` phải ghi chữ vào clipboard nếu `copies_result`.
- [ ] **Step 4:** `cargo test` → PASS.
- [ ] **Step 5: Commit** `feat: read text from the preview card`

### Task 9: Khung chữ trong cửa sổ sửa

> **Làm trước Task 8, khác bản dưới ở chỗ:** chọn ngôn ngữ, tải và báo lỗi nằm luôn trong khung, nên không có `Request::AddLanguages` và `languages_changed`; `Shared` giữ lượt tải chung. `toolbar::MIN_WIDTH = 1046`, `editor::MIN_HEIGHT = 400`.

**Files:** Create `src/ui/text_panel.rs`. Modify `src/ui/editor.rs`, `src/ui/toolbar.rs`, `src/ui/render.rs`, `src/ui/shared.rs`, `src/ui/mod.rs`, `src/config/layout.rs`, `src/app.rs`.

**Interfaces — Consumes:** `Task`, `engine::read`, `files::installed`, `TextEdit`, `Graphics::wrapped_text`. **Produces:**
```rust
// toolbar.rs: Tool::Read (phím 'O', tên "Lấy chữ", gợi ý "Kéo một vùng để chỉ lấy chữ ở đó")
// render.rs
pub fn readable(document: &Document, area: Rect) -> Option<Image>;   // ảnh gốc + vùng che, cắt theo crop ∩ area
// shared.rs: Request::AddLanguages
// editor.rs
impl Editor { pub fn languages_changed(&self); }                     // đánh thức cửa sổ để đọc lại
// text_panel.rs
pub enum Button { Copy, WholeImage, AddLanguages }
pub struct TextPanel { pub edit: TextEdit, pub reading: Reading, … }
```

- [x] **Step 1: Viết test**
  - `render.rs`: `covered_text_is_never_readable`: hai document khác nhau điểm ảnh dưới vùng che cho `readable` giống hệt nhau, với cả `Mosaic` và `Solid`; mũi tên và highlight không làm đổi ảnh; phần ngoài `crop` không có trong ảnh.
  - `editor.rs`: `copied_text_survives_leaving_the_window`: có một chú thích chưa copy, copy chữ, rồi `copy_changes` trả `None`; thêm một chú thích nữa thì `copy_changes` lại copy ảnh. Tách phần ghi clipboard ra để test không đụng clipboard thật.
  - `editor.rs`: `redacting_makes_older_results_invalid`: thêm vùng che, undo hoặc đổi crop khi khung mở thì `reading` cũ và `Task` cũ bị bỏ; thêm mũi tên thì không.
  - `toolbar.rs`: hai test sẵn có vẫn đúng (`every_button_fits_the_smallest_window_and_is_clickable`, `tool_shortcuts_are_unique`).
  - `text_panel.rs`: `long_text_scrolls_and_keeps_the_cursor_visible`; `buttons_do_not_overlap` ở tỉ lệ 1.0, 1.5.
- [x] **Step 2:** `cargo test` → các test mới FAIL.
- [x] **Step 3: Viết.**
  - `toolbar::MIN_WIDTH = 1020`. Khung rộng 360 (tỉ lệ 1.0), lấy từ bên phải của `Layout::middle`; `room()` tính theo phần còn lại.
  - Đọc lại khi bộ ba (các vùng che, `crop`, vùng đang chọn) khác lần đọc gần nhất, kiểm tra ở cuối `on`, khi không có thao tác kéo. Trong lúc đọc, khung ghi **Đang đọc chữ…** và ô chữ trống, để chữ vừa bị che biến mất ngay.
  - Phím khi ô chữ có con trỏ: dùng lại `key_while_typing` cho `TextEdit` (Ctrl+A/C/X/V, mũi tên, `Enter` xuống dòng); `Esc` bỏ con trỏ, không đóng cửa sổ. `Ctrl+C` khi không chọn gì trong ô thì không làm gì, không copy ảnh.
  - **Copy chữ**: `clipboard::write_text`, rồi `self.copied = Some(document.edits().clone())`, không gọi `mark_exported`; nút đổi thành **Đã copy** tới khi chữ thay đổi.
  - Dòng **Có số trong chữ Nhật, nên kiểm tra lại.** hiện trong khung khi `has_doubtful_numbers` đúng. Khi `Reading::has_small_japanese` đúng thì thay bằng lời nhắc phóng to trang rồi chụp lại.
  - Vùng tô: vẽ `reading` lên canvas, màu `accent`, độ đậm 0.17; không đi qua `render::flatten`.
  - **Xem và sửa** trên thẻ mở cửa sổ sửa với khung chữ mở sẵn: `Editor::open` thêm tham số `tool: Tool`; mọi chỗ gọi khác truyền `Tool::Select`.
  - Mỗi lần đọc kiểm tra `files::installed` trong `Task` như Task 7.
  - Các trạng thái khác trong khung: chưa có ngôn ngữ → nút **Tải bộ đọc chữ** gửi `Request::AddLanguages`; rỗng → **Không tìm thấy chữ**; lỗi và quá lớn dùng câu chữ của spec mục 2.4.
  - `App` nhận `Request::AddLanguages` → mở thẻ `Languages`, `text_image` để trống; tải xong gọi `languages_changed` cho mọi cửa sổ sửa.
- [x] **Step 4:** `cargo test`, `fmt`, `clippy` → PASS.
- [ ] **Step 5: Commit** `feat: read and correct text in the editor`

**Dừng: người dùng thử** mục 2.2 và 2.3 của spec, gõ sửa bằng UniKey, che rồi đọc, dán bảng vào Google Sheets, màn hình phóng 150%.

---

## Giai đoạn D: gỡ cài đặt, tài liệu, phát hành

### Task 10: Bộ cài

**Files:** Modify `installer/snipr-pro.wxs`, `installer/test.ps1`.

- [ ] **Step 1: Thêm test** vào `test.ps1`: tạo `%LOCALAPPDATA%\snipr-pro\ocr\tesseract.exe` giả trước lần nâng cấp 99.0.0; `Assert` file còn sau nâng cấp (`'an upgrade keeps the text recognition files'`) và thư mục mất sau khi gỡ (`'removing it leaves no text recognition files'`).
- [ ] **Step 2: Sửa `snipr-pro.wxs`.** Sau `RemoveAutostart`: một `CustomAction` đặt `WixQuietExec64CmdLine` thành `"[System64Folder]cmd.exe" /c rd /s /q "[LocalAppDataFolder]snipr-pro"`, rồi một `CustomAction` nữa chạy `WixQuietExec64` với `Return="ignore"`. Cả hai cùng điều kiện `REMOVE = "ALL" AND NOT UPGRADINGPRODUCTCODE`. Không dùng `RemoveFile`, vì nó cũng chạy khi nâng cấp.
- [ ] **Step 3:** Hỏi người dùng, push `develop`, xem job `package` trên GitHub → PASS.
- [ ] **Step 4: Commit** `feat: remove the text recognition files on uninstall`

### Task 11: Tài liệu và phát hành 1.4.0

**Files:** Modify `README.md`, `README.vi.md`, `CHANGELOG.md`, `docs/whats-new.txt`, `docs/superpowers/specs/2026-12-25-snipr-pro-design.md`, `.claude/skills/rust/SKILL.md`, `Cargo.toml`, `Cargo.lock`.

- [ ] **Step 1:** Hai README cùng nội dung: tính năng Lấy chữ; Privacy ghi app cũng dùng mạng khi bấm **Tải** bộ đọc chữ, ảnh được đọc trên máy; bộ đọc nằm ở `%LOCALAPPDATA%\snipr-pro`, dùng exe rời thì tự xoá; ghi nguồn Tesseract, Leptonica và giấy phép.
- [ ] **Step 2:** Thiết kế chung: sửa mục 3.1, 3.2, 3.3, "Riêng tư" ở mục 4 và bỏ dòng "Chưa làm: copy chữ trong ảnh" ở mục 7, trỏ sang spec này. Skill `rust`: câu "The only network access is the update check in `src/update.rs`" thêm `src/ocr/files.rs`.
- [ ] **Step 3:** `grep -rniE "only for updates|chỉ .*cập nhật|UpdateSender|UpdateChanged|update_sender" --include=*.md --include=*.rs .` → không còn câu hay tên cũ nào sai (bỏ qua `plans/` và `CHANGELOG.md`).
- [ ] **Step 4:** Đo lại: exe dưới 2 MB; thời gian mở lớp chọn vùng dưới 100 ms; không còn tiến trình `tesseract.exe` sau khi đọc xong và sau khi thoát app giữa lúc đọc.
- [ ] **Step 5:** Nâng phiên bản 1.4.0, viết CHANGELOG và `docs/whats-new.txt`. Theo quy trình phát hành sẵn có, xin đồng ý trước khi ký, push và tạo tag `v1.4.0`.

## Quay lui

- Trước khi phát hành 1.4.0: bỏ các commit trên `develop`; bản `ocr-1` để đó không ảnh hưởng ai, vì app cũ không biết tới nó.
- Sau khi phát hành: ra bản vá. Không xoá bản `ocr-1` chừng nào còn bản app dùng nó, nếu không người dùng mới sẽ không tải được.
