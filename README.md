# file-explorer

A light, fast file explorer for Windows, written in Rust. Early work in progress: see the [plan](PLAN.md)
and [what changed in each version](CHANGELOG.md).

**It only reads.** It cannot rename, move or delete anything yet.

## Try it

Open the newest green build under [Actions](../../actions), download `file-explorer-<version>` at the bottom
of its page, unzip it and run `file-explorer.exe`. Nothing needs installing.
Windows may warn that the publisher is unknown, because the program is not signed.

| Key | Does |
|---|---|
| Arrows, Page Up/Down, Home, End | Move the selection |
| Enter or double-click | Open |
| Backspace or Alt+Up | Parent folder |
| Alt+Left, Alt+Right, or the mouse side buttons | Back, forward |
| Any letters | Jump to a name |
| Ctrl+G, or the button at the top right | Switch between grid and list |
| Alt+1, 2, 3, 4, or a click on a column title | Sort by name, date, type or size; again to reverse |
| Drag the line between two column titles, or double-click it | Change the width of a column, or fit it to its contents |
| Ctrl+L or Alt+D, or a click beside the path | Type or paste a path; Enter goes there, Esc cancels |
| F5 | Refresh; rarely needed, since changes show up by themselves |
| Ctrl+H | Show or hide hidden files |
| Ctrl+I or F12 | Show or hide speed, memory use and version |

A click on a part of the path goes there. A typed path may contain variables such as `%TEMP%`, and
a path to a file shows that file in its folder. The sidebar hides when the window is narrow.
In the list, resting the mouse on a name that is cut shows all of it.

## For development

- `cargo run --release` on Windows. `cargo test` works on any system.
- `file-explorer.exe --bench report.txt C:\some\folder` scrolls through a folder, in the grid and then in the list, and writes down what it measured.
  `--no-icons` leaves out Windows' icons, to see what they cost; `--list` starts in the list.
- `src/` holds the logic, which does not depend on Windows. `src/win/` is everything that does.
- Every push is built and tried on real Windows (`scripts/try.ps1`).
