"""Draws the test pictures with headless Chrome. All content is made up."""
import html, json, subprocess, sys, pathlib, concurrent.futures as cf
here = pathlib.Path(__file__).parent; tmp = pathlib.Path(sys.argv[1]); tmp.mkdir(exist_ok=True)
LINES = {
"eng": ["Your order has been confirmed and will ship tomorrow.", "Please check the payment settings before you continue.", "Total: $1,249.50 (tax included), due 15/01/2027",
        "Contact support@example.com or call 555-0142.", "The file could not be saved because the disk is full.", "Last updated 3 minutes ago by Customer 7", "Error 404: page not found. Try again later.", "Choose which windows, areas and colors to capture."],
"vie": ["Đơn hàng của bạn đã được xác nhận và sẽ giao vào ngày mai.", "Vui lòng kiểm tra lại phần cài đặt thanh toán trước khi tiếp tục.", "Tổng cộng: 2.490.000 đ (đã gồm thuế), hạn 15/01/2027",
        "Không lưu được tệp vì ổ đĩa đã đầy.", "Người dùng chưa nhận được thông báo khi cập nhật ứng dụng.", "Những chữ dễ nhầm dấu: chỗ ở, mỡ, mở, mớ, mợ, nữa, nửa.", "Lỗi 404: không tìm thấy trang. Hãy thử lại sau ít phút.", "Quyền riêng tư: ảnh của bạn luôn nằm trên máy."],
"jpn": ["ご注文を確認しました。明日発送いたします。", "続ける前に、お支払いの設定をご確認ください。", "合計：12,490円（税込）、期限 2027年1月15日",
        "ディスクの空き容量が不足しているため、保存できませんでした。", "アプリの更新後、ユーザーに通知が届いていません。", "お問い合わせは support@example.com までご連絡ください。", "エラー404：ページが見つかりません。", "範囲やウィンドウを選択して、画面を撮影します。"],
"mix": ["注文番号 1002 の支払いエラーを確認してください。", "Đơn 1002 bị lỗi thanh toán, cần kiểm tra lại.", "Order 1002: payment failed, please retry.", "設定画面の「保存」ボタンが動作しません。", "Nút lưu ở màn hình cài đặt không hoạt động."],
}
CELLS = {
"eng": [["Order", "Customer", "Total", "Status"], ["#1001", "Customer 1", "$249.00", "Completed"], ["#1002", "Customer 2", "$1,890.00", "Payment failed"], ["#1003", "Customer 3", "$99.00", "Shipping"]],
"vie": [["Mã đơn", "Khách hàng", "Tổng tiền", "Trạng thái"], ["#1001", "Nguyễn Văn A", "2.490.000 đ", "Hoàn tất"], ["#1002", "Trần Thị B", "18.900.000 đ", "Lỗi thanh toán"], ["#1003", "Lê Văn C", "990.000 đ", "Đang giao"]],
"jpn": [["注文番号", "お客様名", "合計金額", "状態"], ["#1001", "山田太郎", "12,490円", "完了"], ["#1002", "佐藤花子", "8,900円", "支払いエラー"], ["#1003", "鈴木一郎", "990円", "発送中"]],
}
FONT = {"eng": "Segoe UI", "vie": "Segoe UI", "jpn": "Yu Gothic UI", "mix": "Segoe UI,Yu Gothic UI"}
jobs, truth = [], {}
def add(name, lang, kind, size, dark, body, want):
    colors = "background:#1b1d21;color:#eceef1" if dark else "background:#fff;color:#1b1f24"
    (tmp / f"{name}.html").write_text(f"<!doctype html><meta charset=utf-8><style>body{{margin:0;padding:14px;{colors};font:{size}px/1.7 {FONT[lang]}}}div{{white-space:nowrap}}td{{padding:4px 26px 4px 6px;border-bottom:1px solid #8885;white-space:nowrap}}</style>{body}", encoding="utf8")
    rows = len(want) if kind == "text" else 4
    truth[name] = dict(lang=lang, kind=kind, size=size, dark=dark, want=want)
    jobs.append((name, 760, int(28 + rows * (size * 1.7 + (10 if kind == "cells" else 0)) + 6)))
for lang, lines in LINES.items():
    for size in (12, 14, 18) if lang != "mix" else (14,):
        for dark in (False, True) if size != 18 else (False,):
            add(f"{lang}-text-{size}-{'dark' if dark else 'light'}", lang, "text", size, dark, "".join(f"<div>{html.escape(l)}</div>" for l in lines), lines)
for lang, rows in CELLS.items():
    add(f"{lang}-cells-14-light", lang, "cells", 14, False, "<table style='border-collapse:collapse'>" + "".join("<tr>" + "".join(f"<td>{html.escape(c)}</td>" for c in r) + "</tr>" for r in rows) + "</table>", [c for r in rows for c in r])
def shot(j):
    name, w, h = j
    subprocess.run([r"C:\Program Files\Google\Chrome\Application\chrome.exe", "--headless=new", "--disable-gpu", "--hide-scrollbars", f"--user-data-dir={tmp / ('p-' + name)}", f"--window-size={w},{h}", f"--screenshot={here / 'img' / (name + '.png')}", (tmp / f"{name}.html").resolve().as_uri()], check=True, capture_output=True, timeout=50)
with cf.ThreadPoolExecutor(4) as ex: list(ex.map(shot, jobs))
(here / "truth.json").write_text(json.dumps(truth, ensure_ascii=False, indent=1), encoding="utf8"); print(len(jobs), "pictures")
