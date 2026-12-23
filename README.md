# file-explorer

A light, fast file explorer for Windows, written in Rust. Early work in progress: see the [plan](PLAN.md)
and [what changed in each version](CHANGELOG.md).

**It only reads.** It cannot rename, move or delete anything yet. The one thing it writes is its own settings file.

## Try it

Open the newest green build under [Actions](../../actions), download `file-explorer-<version>` at the bottom
of its page, unzip it and run `file-explorer.exe`. Nothing needs installing.
Windows may warn that the publisher is unknown, because the program is not signed.

| Key | Does |
|---|---|
| Arrows, Page Up/Down, Home, End | Move the selection |
| Enter or double-click | Open |
| Backspace or Alt+Up | Parent folder |
| Alt+Home | The Home page |
| Alt+Left, Alt+Right, or the mouse side buttons | Back, forward |
| Any letters | Jump to a name |
| Ctrl+F, or the button with a lens | Search: typing shows only what matches in this folder |
| Enter in the search box, or the button "Subfolders" | Search in all subfolders too |
| Esc | Stop a search; again to close it, with everything as it was |
| Arrow down in the search box | Go to the items found |
| Ctrl+Enter, or a click on the folder of a result | Open the folder that a result is in |
| Ctrl+G, or the button at the top right | Switch between grid and list |
| Ctrl and the mouse wheel, or Ctrl and + or - | Larger or smaller tiles; below the smallest is the list |
| Ctrl+D, or a click on the star of an item | Add to the favourites on the Home page, or take off |
| Alt+1, 2, 3, 4, or a click on a column title | Sort by name, date, type or size; again to reverse |
| Drag the line between two column titles, or double-click it | Change the width of a column, or fit it to its contents |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close tab, open the last closed one again |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 to 9 | Next tab, previous tab, tab by number (9 is the last) |
| Middle click | On a folder, open it in a new tab; on a tab, close it |
| Ctrl+P, or the button with two halves | One or two panes |
| Alt+P, or the button left of the lens | Show or hide the preview of the selected item |
| Alt+Page Up/Down, or the mouse wheel over the preview | Scroll in the preview |
| Space, or the button below it | Play or pause a video or a sound in the preview |
| Ctrl+C | Copy the text marked in the preview |
| Tab or F6 | Go to the other pane |
| Ctrl+L or Alt+D, or a click beside the path | Type or paste a path; Enter goes there, Esc cancels |
| F5 | Refresh; rarely needed, since changes show up by themselves |
| Ctrl+H | Show or hide hidden files |
| Ctrl+I or F12 | Show or hide speed, memory use and version |

A click on a part of the path goes there. A typed path may contain variables such as `%TEMP%`, and
a path to a file shows that file in its folder. The sidebar hides when the window is narrow.
A search looks for parts of names, in any order, and does not care about capitals and accents. `*` and `?` stand for any text and any
one character, and "quotes" keep words together. Hidden files are only searched while they are shown.
In the list, resting the mouse on a name that is cut shows all of it.
Tabs can be dragged into another order, and the line between two panes can be dragged too, and so can the edge of the preview.
The app starts with the Home page, or with the tabs from last time if you choose that at the bottom of that page.
The window, view, sorting, size of the tiles, favourites, tabs and panes are remembered in `%LOCALAPPDATA%\file-explorer\settings.txt`; delete that file to start afresh.

## For development

- `cargo run --release` on Windows. `cargo test` works on any system.
- `file-explorer.exe --bench report.txt C:\some\folder` scrolls through a folder, in the grid and then in the list, and writes down what it measured.
  `--photos` measures thumbnails as well: how fast they appear, and the memory during and after.
  `--find <words>` measures searching for those words instead, in the folder and below it.
  `--preview` measures the preview pane instead, with every file of the folder in turn.
  `--no-icons` leaves out Windows' icons, to see what they cost; `--list` starts in the list.
  With `--settings <file>` it measures the tabs and panes in that file (if it says `start tabs`), which also works without `--bench`, to keep the usual file out of it.
- `src/` holds the logic, which does not depend on Windows. `src/win/` is everything that does.
- Every push is built and tried on real Windows (`scripts/try.ps1`).
