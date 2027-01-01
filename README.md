<div align="center">

<img src="docs/images/logo.svg" width="96" alt="Snipr Pro logo">

# Snipr Pro

**A tiny screenshot tool for Windows. Capture, then paste right away with `Ctrl+V`.**

**English** · [Tiếng Việt](README.vi.md)

[![Build](https://github.com/LeKhuong11/snipr-pro/actions/workflows/build.yml/badge.svg?branch=main)](https://github.com/LeKhuong11/snipr-pro/actions/workflows/build.yml)
![Windows 10 | 11](https://img.shields.io/badge/Windows-10%20%7C%2011-2F6FED)
[![MIT](https://img.shields.io/badge/License-MIT-FB8C00)](LICENSE)
[![Images stay on your computer](https://img.shields.io/badge/Images-stay_on_your_computer-8E24AA)](#-privacy)

[![Download snipr-pro.msi](https://img.shields.io/badge/%E2%AC%87_Download-snipr--pro.msi-2F6FED?style=for-the-badge)](https://github.com/LeKhuong11/snipr-pro/releases/latest/download/snipr-pro.msi)

<img src="docs/images/demo.svg" width="820" alt="Animated illustration: capture an area, hide phone numbers, mark a problem, then paste the image into a chat, and extract text from a screenshot with OCR">

</div>

## 🚀 Get started

1. Download **snipr-pro.msi** with the button above and open it. It installs for your account only, without administrator rights.
2. Press **`Win+Shift+S`** and select an area.
3. Paste it anywhere, or click the small preview in the corner to edit it first.

Snipr Pro runs in the background, with an icon next to the clock. You can remove it in Windows **Settings > Apps**. To start it with Windows, turn on **Khởi động cùng Windows** in the menu of the icon, or keep the box ticked in the installer.

> The app's menus are in Vietnamese for now. The installer is in English.

**Windows may show a warning** when you open the installer, because it is not code-signed yet. Download it only from this page. To check the file, run `Get-FileHash snipr-pro.msi` in PowerShell and compare the result with the SHA-256 on the [release page](https://github.com/LeKhuong11/snipr-pro/releases/latest).

## ✨ Features

Read text in Vietnamese, English and Japanese. Choose **Lấy chữ** while capturing or in the editor. OCR uses Tesseract and Leptonica. See the [third-party licenses](ocr/LICENSES.txt).

<img src="docs/images/popup.png" align="right" width="320" alt="The preview shown after a capture">

- 📸 Capture an area, a window or the whole screen
- 📜 Scroll while capturing to get one long image
- 🎨 Pick a color from the screen and copy its HEX code
- ✏️ Add arrows, shapes, highlights, text and numbered steps, or crop
- 🖼️ Add a gradient background, padding and rounded corners
- 🔒 Hide details so that nobody can recover them from the edited image
- 📌 Pin an image on top of other windows
- 🖱️ Drag an image from the preview into another app
- 📋 Choose **Sửa ảnh từ clipboard** in the tray menu to edit an image from the clipboard or a file you drop into the editor
- 🕘 Reopen up to 5 recent images from the tray icon
- 🔄 Turn on **Báo khi có bản mới** in the tray menu to hear about new versions and update with one click

After editing, switch to another app and paste. The edited image is already copied.

**Scrolling capture:** choose **Chụp cuộn** in the capture toolbar, select an area at least **50%** as tall as the screen, and scroll down. **70%** or more works better when you scroll fast. If the app warns that it lost its place, scroll back a little and continue more slowly. Click **Hoàn tất** to finish.

## ⌨️ Shortcuts

| Key | Action |
|---|---|
| `Win+Shift+S` / `PrtScn` | Capture |
| `Enter` / `Esc` while selecting | Whole screen / cancel |
| `C` while selecting | Switch between capturing and picking a color |
| `Ctrl+Z` / `Ctrl+Y` | Undo / redo |
| `Ctrl+C` in the editor | Copy the edited image |
| `Ctrl+S` | Save as PNG |
| `Ctrl` + mouse wheel in the editor | Zoom |
| Mouse wheel on a pinned image | Resize it |
| `Ctrl` + mouse wheel on a pinned image | Change its opacity |

> When a window running as administrator is active, use `PrtScn` instead of `Win+Shift+S`.

## 🔐 Privacy

- **Your images are never uploaded.** There is no account, no ads and no usage tracking.
- The app contacts GitHub for optional updates and when you choose to download the OCR engine or languages. GitHub sees your IP address. Recognition runs locally. The MSI removes the downloaded files on uninstall. If using the standalone exe, delete `%LOCALAPPDATA%\snipr-pro\ocr` manually.
- **Your typing is never recorded.** Windows reserves `Win+Shift+S`, so the app needs a keyboard hook, which lets it see key presses, to use that shortcut. It only checks for this shortcut and does not store or send any keys. You can read [the code](src/platform/hotkey.rs).
- **Captures go to the clipboard.** If Windows clipboard history (`Win+V`) is on, the original capture stays there even after you hide details in the edited image. The app asks Windows not to sync originals to your other devices. Edited images may sync if you turned that on in Windows.
- **Little is kept on disk.** Recent images are held in memory until you quit. Images you drag out of the preview are written to a temporary folder, which is cleared when the app quits and starts. Your settings are in `%APPDATA%\snipr-pro` and stay there after you uninstall.

## 🛡️ Security

- The app installs an update only if it is signed with the author's key, which is not stored on GitHub.
- GitHub builds and tests every release from the code in this repository. It publishes only if its exe is identical to the one the author signed.

Found a security problem? Please [report it privately](SECURITY.md). For anything else, [open an issue](https://github.com/LeKhuong11/snipr-pro/issues).

## 🔧 Build from source

You need [Rust](https://rustup.rs). In PowerShell:

```powershell
rustup toolchain install 1.101.0-x86_64-pc-windows-gnu --profile minimal --component llvm-tools
$env:RUSTUP_TOOLCHAIN = '1.101.0-x86_64-pc-windows-gnu'
powershell -ExecutionPolicy Bypass -File scripts\release.ps1 -BuildOnly
```

The exe is written to `target\release\snipr-pro.exe`.

[Changelog](CHANGELOG.md) · [MIT license](LICENSE)
