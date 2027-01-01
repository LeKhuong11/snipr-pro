---
name: qk-rust
description: Conventions, simple patterns, checks, and review points for this project's Rust + Win32 code - the windows crate, unsafe and handle ownership, keyboard hook, screen capture, DPI and multi-monitor coordinates, clipboard, Direct2D, redaction, and tests. Use before writing or reviewing any Rust code in snipr-pro.
user-invocable: true
category: stack
---

# Rust and Win32 (Snipr Pro)

## Detect first

- Read `docs/superpowers/specs/2026-12-25-snipr-pro-design.md`. It is the
  source of truth for behavior; section 4 holds the safety rules. For reading
  text from pictures, read `2026-12-30-copy-text-design.md` in the same folder.
- Read `Cargo.toml` for the `windows` crate version and enabled features. A
  Win32 API needs its namespace feature enabled before it compiles.
- Look at how an existing module wraps the same kind of API before adding a new
  wrapper. Follow the project's structure even when it differs from this guide.
- Before using a Win32 or `windows` crate API that the repo does not use yet,
  look it up (context7 or Microsoft Learn). Do not write signatures from memory.
- Target: `x86_64-pc-windows-gnu`, Windows 10 and 11. No Visual Studio Build Tools.
  If a build fails with "dlltool.exe: program not found", run
  `rustup component add llvm-tools` and copy the toolchain's `llvm-ar.exe` to
  `~/.cargo/bin/dlltool.exe`; the bundled GNU dlltool lacks its assembler.
  Keep `rust-lld` in `.cargo/config.toml`: GNU ld builds a broken import table
  from these libraries and debug builds crash at startup.

## Conventions

- Format with `cargo fmt`. Clippy must pass with `-D warnings`.
- Win32 calls live in a few small platform modules. The rest of the app
  (geometry, annotation model, undo stack, image flattening) is safe Rust with
  no `windows` imports, so it runs under `cargo test`.
- Every `unsafe` block gets a `// SAFETY:` line saying why the call is sound.
  Clippy checks this, and that `unsafe` stays in `src/platform/`.
- No `unwrap()` or `expect()` outside tests: the app runs in the background and
  a crash silently removes the hotkey. Return `Result` and report at the edge.
- Coordinates are physical pixels in `i32`. Never assume the origin is the
  top-left of the primary monitor: a monitor left of or above it is negative.
- Name non-obvious numbers and strings as constants (timeouts, clipboard format
  names, sizes).

## Simple by default

- No GUI framework, no async runtime, no extra crate for something Win32 or the
  standard library already does. Ask before adding a dependency: the goal is a
  release exe under 2 MB.
- One owner type per handle kind, releasing it in `Drop`:
  ```rust
  struct ScreenDc(HDC);

  impl Drop for ScreenDc {
      fn drop(&mut self) {
          // SAFETY: the handle came from GetDC(None) and is released once.
          unsafe { ReleaseDC(None, self.0) };
      }
  }
  ```
- A plain `enum` for annotation kinds and `match` to draw them. No trait
  objects or plugin layers for a closed set of tools.
- Release profile: `opt-level = "z"`, `lto = true`, `codegen-units = 1`,
  `panic = "abort"`, `strip = true`, and `#![windows_subsystem = "windows"]`.

## Win32 rules

- **Callbacks** (`wndproc`, hook proc): a panic must not leave an
  `extern "system"` function. Handle errors inside and return a default.
- **Keyboard hook** (`WH_KEYBOARD_LL`): install on a dedicated thread that runs
  a message loop. The callback only compares keys and posts a message; Windows
  drops a hook that answers too slowly. Never log or store key data.
- **Swallowing Win+Shift+S:** when the combo is swallowed, the Start menu must
  not open on Win key-up. Verify this by hand after any change to the hook.
- **DPI:** call `SetProcessDpiAwarenessContext` (Per-Monitor V2) first in `main`, before any
  window exists. Never mix logical and physical pixels.
- **Capture:** hide the app's own popup and overlay before `BitBlt`. Take the
  virtual-screen bounds from `GetSystemMetrics(SM_*VIRTUALSCREEN)`.
- **Window bounds:** use `DWMWA_EXTENDED_FRAME_BOUNDS`, not `GetWindowRect`,
  which includes the invisible resize border. Skip cloaked, hidden, and
  minimized windows.
- **GDI:** pair every `GetDC`/`ReleaseDC`, `CreateCompatibleDC`/`DeleteDC`,
  bitmap/`DeleteObject`, and restore the object returned by `SelectObject`.
- **Clipboard:** `OpenClipboard` fails while another app holds it; retry a few
  times with a short wait, always `CloseClipboard`. After a successful
  `SetClipboardData` the system owns the memory: do not free it.
- **Direct2D:** when `EndDraw` returns `D2DERR_RECREATE_TARGET`, rebuild the
  device resources and redraw.
- **Popup:** `WS_EX_NOACTIVATE` and `SW_SHOWNOACTIVATE`, so it never takes
  focus from the app the user is about to paste into.
- **Tray:** re-add the icon on the `TaskbarCreated` message, sent when
  Explorer restarts.
- **Text input:** build text from `WM_CHAR` (UTF-16, including surrogate
  pairs), never from `WM_KEYDOWN`, so UniKey and EVKey work.

## Safety rules from the spec

- Exported images (copy, save, pin, drag) are flattened: no layers, no undo
  history, no original pixels under a redaction.
- Redaction is solid fill or a checkerboard of two fixed colors. Colors must not
  be computed from the covered pixels. No plain pixelate, no blur.
- Saving always writes a complete new file; overwriting a larger file must not
  leave old bytes at the end.
- The auto-copied original goes into clipboard history (Win+V) but is excluded
  from cloud sync;
  the edited copy has no restriction.
- Only two files use the network, through `platform::http`, and only to download
  from GitHub. Neither sends user data.
  - `src/update.rs` installs only an exe signed with the author's key.
  - `src/ocr/files.rs` runs only when the user asks for the download, and keeps
    only files whose SHA-256 is the one written in the app.

## Testing and checks

- Write the test first for pure logic: geometry, Shift constraints, undo/redo,
  crop, flattening, redaction.
- Run before claiming a task is done:
  ```
  cargo fmt --check
  cargo clippy --all-targets -- -D warnings
  cargo test
  cargo build --release
  ```
- Behavior that needs a real desktop (hotkeys, two monitors, UniKey, paste and
  drag into other apps) cannot be checked by `cargo test`. List it as "needs a
  manual check" in the report instead of claiming it works.
- Report the release exe size and the hotkey-to-overlay time when a change
  could affect them.

## Review checklist

- Is every new `unsafe` block inside a platform module, with a `// SAFETY:` line?
- Does every handle have an owner that releases it on all paths, including errors?
- Any `unwrap`, `expect`, or possible panic inside a callback?
- Any coordinate math that breaks with a negative origin or mixed DPI?
- Does the export path still flatten, and does the redaction test still pass?
- Did a new dependency or feature change the exe size?

## Common pitfalls

- A leaked GDI handle per capture: the app works for days, then drawing fails.
- A slow hook callback: the hotkey stops working with no error.
- Capturing while the popup is still visible: it ends up in the screenshot.
- `GetWindowRect` on Windows 10: the capture includes a strip of the desktop.
- The hook does not see keys while an elevated (admin) window has focus. This
  is a Windows limit, documented in the spec; do not work around it by
  requiring admin rights.
