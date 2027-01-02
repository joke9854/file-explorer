# Comet

A light, fast file explorer for Windows, written in Rust. Early work in progress: see the [plan](PLAN.md)
and [what changed in each version](CHANGELOG.md).

**It can change files since version 0.7.0,** and only when you tell it to: copy, move, rename, delete and make a new folder. Delete goes to the
Recycle Bin; deleting permanently always asks. Nothing is replaced without asking. All of it is done by Windows itself, and asked for in one
place in the code only, `src/win/files.rs`. Besides that, the app writes only its own settings file, the entries in the registry
that the page Windows of the settings asks for, and, if you install it, its own program in its own folder. Try it in a folder of copies first.

## Try it

Open the newest green build under [Actions](../../actions), download `comet-<version>` at the bottom
of its page, unzip it and run `comet.exe`. Nothing needs installing.
Or run `comet-setup.exe`, which puts Comet in the Start menu, only for you and without an administrator. It is removed under "Installed apps" in the settings of Windows.
Windows may warn that the publisher is unknown, because the program is not signed.

| Key | Does |
|---|---|
| Arrows, Page Up/Down, Home, End | Move the selection |
| Enter or double-click | Open |
| Backspace or Alt+Up | Parent folder |
| Alt+Home | The Home page |
| Alt+Left, Alt+Right, or the mouse side buttons | Back, forward |
| Any letters | Jump to a name |
| Ctrl+click, Shift+click, Shift and the arrows, Ctrl+A | Select several items |
| Click on the box of a file | Add it to what is selected, or take it out; with Shift up to there |
| Drag from an empty place | Draw a frame around what to select |
| Del, or drop it on the Recycle Bin in the sidebar | Move to the Recycle Bin |
| Shift+Del | Delete permanently, after a question |
| A click on the Recycle Bin in the sidebar | See what is in it, with where it was; Restore puts it back there, Del deletes it permanently, after a question |
| F2 | Rename in place: Enter is done, Esc cancels, F2 again marks the extension too |
| F7 | Put what is selected in a new folder beside it |
| Ctrl+Shift+N | New folder |
| Ctrl+C, Ctrl+X, Ctrl+V | Copy, cut, paste; also from and to File Explorer and other programs. A copied picture or text becomes a file |
| Right mouse button, Shift+F10 or the menu key | A menu for files, an empty place, tabs, the path and the sidebar; its last entry opens that of Windows. Its rows and their order are chosen in the settings |
| Ctrl+Shift+C | Copy the path of what is selected |
| Ctrl+Z, Ctrl+Y | Undo what this window did, do it again |
| Ctrl+F, or the field at the right of the path | Search: typing shows only what matches in this folder |
| Enter in the search box, or the button "Subfolders" | Search in all subfolders too |
| Esc | Stop a search; again to close it, with everything as it was |
| Arrow down in the search box | Go to the items found |
| Ctrl+Enter, or a click on the folder of a result | Open the folder that a result is in |
| Ctrl+G, or the two buttons at the bottom right | Switch between grid and list |
| Ctrl and the mouse wheel, or Ctrl and + or -, or the slider at the bottom right | Larger or smaller pictures, in the grid and in the list |
| The number beside that slider | Type a size, 48 to 512 in the grid and 16 to 96 in the list, for this folder, the folders inside too, or all folders |
| The button beside the one for sorting | Show files in groups by name, date, type or size, or by what is in photos, videos and music; a click on a heading, or Enter on it, folds the group |
| Right mouse button, "Compress to" or "Extract" | ZIP, TAR, and 7z if 7-Zip is installed; Esc cancels it, Ctrl+Z takes it back |
| Alt+Enter | Properties of what is selected, or of the folder when nothing is |
| Ctrl+D, a click on the star of an item, or the menu with three dots | Add to the favourites on the Home page, or take off |
| Alt+1, 2, 3, 4, or the button with two arrows, or a click on a column title | Sort by name, date, type or size; again to reverse |
| Drag the line between two column titles, or double-click it | Change the width of a column, or fit it to its contents |
| Right mouse button on a column title, or "Columns" in the menu with three dots | Choose the columns of this folder: also date created, length, dimensions, date taken, artist, album, title and frame rate |
| Ctrl+T, Ctrl+W, Ctrl+Shift+T | New tab, close tab, open the last closed one again |
| Ctrl+Tab, Ctrl+Shift+Tab, Ctrl+1 to 9 | Next tab, previous tab, tab by number (9 is the last) |
| Middle click | On a folder, open it in a new tab, like Ctrl with a double click; on a tab, close it. On a file or an empty place, scroll by moving the mouse |
| Ctrl+P, or the button with two halves | One or two panes |
| Alt+P, or the button at the right end of the row | Show or hide the preview of the selected item |
| Rest the mouse on a folder, or select it with the preview open | How large it is, counted at that moment; the settings, page "Files", turn it off |
| Alt+Page Up/Down, or the mouse wheel over the preview | Scroll in the preview |
| Space, or the button below it | Play or pause a video or a sound in the preview |
| Ctrl+C while text is marked in the preview | Copy that text |
| Tab or F6 | With two panes, go to the other one |
| Tab, Shift+Tab | With one pane, go on to the next part of the window: tabs, path, buttons, sidebar, files, preview of a folder with more to show, bottom line |
| F10 | To the row of buttons; arrows move along it, Enter presses, Esc goes back to the files |
| Ctrl+L or Alt+D, or a click beside the path | Type or paste a path; Enter goes there, Esc cancels. Folders that begin so are suggested: the arrows choose one, Tab takes it over |
| Click on the view that is on already, at the bottom right | Show all folders inside like this one, after a question |
| Drag in the sidebar, or Alt+Shift+Up and Down | Put places, favourites, drives and sections in another order |
| Drag the edge of the sidebar | Make it wider or narrower; a double click gives the usual width back |
| Ctrl+, (comma), or the last entry of the menu "…" | Settings: arrows choose a page, Tab goes to the next row, Esc closes them |
| F5 | Refresh; rarely needed, since changes show up by themselves |
| Ctrl+H | Show or hide hidden files |
| Right mouse button, "Hide" or "Show again" | Hide files and folders, or no longer; Ctrl+Z takes it back |
| Right mouse button, "Who is using it?" | The programs that keep a file or folder busy, with a way to their window and a button that asks them to close |
| Ctrl+I or F12 | Show or hide speed, memory use and version |

The buttons for new folder, cut, copy, paste, rename, delete and undo do the same as the keys. Colours follow Windows: dark or light, its accent, and its contrast themes. So does the language, English or Italian. The settings have other choices.
A click on a part of the path goes there. A typed path may contain variables such as `%TEMP%`, and
a path to a file shows that file in its folder. The sidebar hides when the window is narrow.
A search looks for parts of names, in any order, and does not care about capitals and accents. `*` and `?` stand for any text and any
one character, and "quotes" keep words together. Hidden files are only searched while they are shown.
Folders on the drives of this PC show their newest pictures; how, or whether at all, is chosen in the settings. Resting the mouse on a file for a second shows its whole name, its size and its date; resting it on a button says what that does.
Tabs can be dragged into another order, and the line between two panes can be dragged too, and so can the edge of the preview.
The page Windows of the settings lets Windows open folders with this program, all off to begin with. Switch it off there before you delete the program. While it waits beside the clock, its file is in use: quit it there before you replace it.

The app starts with the Home page, or with the tabs from last time if you choose that in the settings. All folders are shown and sorted as chosen there; a folder where you change that keeps its own columns, order, groups or view. "Use the standard view" lets it forget them.
The window, view, sorting, size of the pictures, sidebar, favourites, tabs and panes are remembered in `%LOCALAPPDATA%\Comet\settings.txt`; delete that file to start afresh.

## For development

- `cargo run --release` on Windows. `cargo test` works on any system.
- `comet.exe --bench report.txt C:\some\folder` scrolls through a folder, in the grid and then in the list, and writes down what it measured.
  `--photos` measures thumbnails as well: how fast they appear, and the memory during and after.
  `--find <words>` measures searching for those words instead, in the folder and below it.
  `--preview` measures the preview pane instead, with every file of the folder in turn. `--weigh` only counts the folder and says how long that took.
  `--no-icons` leaves out Windows' icons, to see what they cost; `--list` starts in the list.
  `--moves` measures as well how tabs, a folder inside this one and the preview move when they are opened and closed.
  With `--settings <file>` it measures the tabs and panes in that file (if it says `start tabs`), which also works without `--bench`, to keep the usual file out of it.
- `src/` holds the logic, which does not depend on Windows. `src/win/` is everything that does.
- Every push is built and tried on real Windows (`scripts/try.ps1`). `scripts/files.ps1` tests everything that changes files there, in new temporary folders.
