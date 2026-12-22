# file-explorer

A light, fast file explorer for Windows, written in Rust. Early work in progress: see the [plan](PLAN.md).

**It only reads.** It cannot rename, move or delete anything yet.

## Try it

Open the newest green build under [Actions](../../actions), download `file-explorer` at the bottom
of its page, unzip it and run `file-explorer.exe`. Nothing needs installing.
Windows may warn that the publisher is unknown, because the program is not signed.

| Key | Does |
|---|---|
| Arrows, Page Up/Down, Home, End | Move the selection |
| Enter or double-click | Open |
| Backspace or Alt+Up | Parent folder |
| Alt+Left, Alt+Right, or the mouse side buttons | Back, forward |
| Any letters | Jump to a name |
| F5 | Refresh |
| Ctrl+H | Show or hide hidden files |
| F12 | Show speed and memory use |

## For development

- `cargo run --release` on Windows. `cargo test` works on any system.
- `file-explorer.exe --bench report.txt C:\some\folder` scrolls through a folder and writes down what it measured.
- `src/` holds the logic, which does not depend on Windows. `src/win/` is everything that does.
- Every push is built and tried on real Windows (`scripts/try.ps1`).
