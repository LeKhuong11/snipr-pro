# Snipr Pro

A light screenshot app for Windows 10 and 11: Rust and Win32, one exe, no GUI framework.
These rules are for every session. Before writing or reviewing Rust code, also load the
`rust` skill (`.claude/skills/rust/SKILL.md`): it has the Win32 details and pitfalls.

## Where things are

| Path | What belongs there |
|---|---|
| `src/platform/` | Everything that talks to Windows. The only place for `unsafe` and `windows` imports |
| `src/ui/` | What the user sees. Uses Windows only through `platform` |
| `src/ocr/` | Reading text from pictures. Tesseract runs as a separate program with low rights |
| `src/config/` | Colors, sizes at 100% scaling, timings and limits |
| `src/*.rs` | The app itself and its plain logic: geometry, document, redaction, stitching |
| `docs/superpowers/specs/` | Agreed behavior. Read the matching spec before changing a feature |
| `plans/` | Plans and review reports. Continue an open plan instead of starting another |

## Code

- Look for an existing helper first, and write new code the way its neighbors are written.
- New colors, sizes, timings and limits go in `src/config/`. Values that Windows or a file
  format dictates stay next to the code that uses them. Some older values are still inline
  in `src/ui/`; do not add more.
- Multiply sizes by the scale of the monitor (`ui::scaled`). Screen coordinates are
  physical pixels and can be negative.
- Slow work (network, reading text, hashing large files) runs off the UI thread; see
  `src/task.rs`.
- No `unwrap()` or `expect()` outside tests, and nothing else that can panic: a crash
  closes the whole app, along with pinned and recent images.
- No new crate without asking. The release exe stays under 2 MB.
- Text the user sees is Vietnamese. Code, comments and commit messages are English.
- Comments are short and say why, not what.

## Safety and privacy

- Exported images are flat. Nothing under a redaction may be exported, read as text or
  guessed: redactions never use the covered pixels.
- Only `src/update.rs` and `src/ocr/files.rs` use the network, and only to download from
  GitHub. Never send user data. Check the signature or SHA-256 before using a download.
- Never log or store keys the user presses.
- Never read, print, replace or commit the signing key, which is kept outside the repo.
- Ask before downloading or installing anything on this computer.

## Before saying it is done

```
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

- Clippy also enforces the rules on `unsafe`, `// SAFETY:`, `unwrap` and `expect` (`[lints]`
  in `Cargo.toml`). Fix the code instead of adding `#[allow]`.
- Write a test for new logic, and for every bug that is fixed.
- Some tests are `#[ignore]`d because they need a real desktop, the network or the text
  recognition files. Say which of them matter for the change and were not run.
- List what only a person can check: hotkeys, mixed scaling, UniKey, pasting into other apps.

## Git and docs

- Work on `develop`. Commit, push or tag only when asked.
- Commit messages are one line, like `fix: keep fixed sidebars from repeating`, without a
  co-author line.
- When behavior changes, update its spec. `README.md` and `README.vi.md` say the same.
- Releases follow the steps at the top of `scripts/release.ps1`.
