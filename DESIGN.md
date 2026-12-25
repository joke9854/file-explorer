---
name: "File explorer"
description: "Windows 11's own look, played straight, with file names that are never cut"
colors:
  behind: "#1c1c1c"
  shell: "#2b2b2b"
  side: "#202020"
  ground: "#191919"
  field: "#1f1f1f"
  menu: "#2c2c2c"
  line: "#353535"
  text: "#ffffff"
  dim: "#c2c2c2"
  accent: "#4cc2ff"
  on-accent: "#00131f"
  selected: "#254250"
  selected-line: "#3982a8"
  bad: "#ff99a4"
typography:
  body:
    fontFamily: "Segoe UI Variable Text, Segoe UI"
    fontSize: "12px"
    fontWeight: 400
    lineHeight: 1.34
  control:
    fontFamily: "Segoe UI Variable Text, Segoe UI"
    fontSize: "13px"
    fontWeight: 400
  heading:
    fontFamily: "Segoe UI Variable Text, Segoe UI"
    fontSize: "14px"
    fontWeight: 600
rounded:
  item: "5px"
  tab: "7px"
  menu: "8px"
components:
  button:
    height: "32px"
    rounded: "{rounded.item}"
    typography: "{typography.control}"
  list-row:
    height: "28px"
  menu-row:
    height: "30px"
---

# Design System: File explorer

The working model is `design/prototype/index.html`: open it in a browser, or open one screen with its name, such as `index.html#rename`.
Where this text and the model differ, the model counts. All sizes are in 1/96 inch, as in the program.

## Overview

Windows 11's own explorer, finished. Every familiar part is where Windows has it; what is ours is that file names are whole. Dark leads, since the
program is mostly used in the evening; light has the same structure and is equally complete. Everything is flat fills, lines, rounded rectangles, text
and one simple shadow, so it costs almost nothing to draw. There is no blur, no see-through window and no gradient.

## Colors

The files lie on the darkest surface, so that pictures stand out. The bars around them are lighter.

| Name | For | Dark | Light |
|---|---|---|---|
| behind | behind the tabs | 1C1C1C | E6E6E6 |
| shell | active tab, path row, toolbar, status line | 2B2B2B | F7F7F7 |
| side | sidebar, title of a pane that is not active | 202020 | F3F3F3 |
| ground | the files | 191919 | FFFFFF |
| pane | preview | 202020 | FAFAFA |
| field, its line | path, search, input | 1F1F1F, 454545 | FFFFFF, C4C4C4 |
| menu, its line | menus, windows in the window, messages, tips | 2C2C2C, 474747 | FBFBFB, D0D0D0 |
| line, line2 | borders; separators and the track of a bar | 353535, 4A4A4A | E2E2E2, CFCFCF |
| text | names, labels | FFFFFF | 1A1A1A |
| dim | second line, facts, column titles | C2C2C2 | 5A5A5A |
| faint | small icons, never text | 8B8B8B | 777777 |
| off | what cannot be used now | 6E6E6E | A4A4A4 |
| hover | on files; on bars | 292929; 393939 | F2F2F2; EAEAEA |
| on, pressed | on bars | 404040, 444444 | E6E6E6, E0E0E0 |
| accent, text on it | selection, focus, links, progress, main button | from Windows; 4CC2FF, 00131F | from Windows; 005FB8, FFFFFF |
| selected, its line | in the active pane | 254250, 3982A8 | D9E7F4, 669FD4 |
| selected elsewhere | in the pane that is not active | 363636 | E5E5E5 |
| place | icons in the sidebar and on Home | 70CEFF | 005FB8 |
| edge | 1 line inside every picture and document icon | white 20 % | black 14 % |
| bad | almost full, wrong name | FF99A4 | C42B1C |

- **The accent is the one set in Windows.** Selected is 24 % accent on the ground in dark and 15 % in light; its line is 62 % and 60 %.
- **Accent means something can be acted on or is chosen.** It is never decoration.
- **Tags:** Work 4F9FD8, Trips E2A33A, Keep 5FB878, To send C77BD0. A dot never stands alone where there is room for the name.

## Typography

Segoe UI in two sizes: 12 for files and facts, 13 for anything pressed or typed in. 14 semibold for the title in the preview and for groups. 18 for
a question in a window, 18 for the title of a page in Settings. Semibold marks rank; there are no capitals for effect. Numbers have equal widths.
"Text size" in Settings adds 1 or 2 to both sizes, and the sidebar grows 16 for each.

## Layout

| Part | Size |
|---|---|
| Title bar with tabs | 36; tab 30 high, 200 wide, shrinking |
| Path row | 42; back, forward, up, path, search 250 |
| Toolbar, always visible | 40; buttons 32 |
| Sidebar | 208; rows 30 |
| Title of a pane, with two panes only | 32 |
| Column titles, list rows | 30, 28; 42 in results, with the folder below the name |
| Preview | 330 |
| Status line | 28 |

- **Toolbar:** New | cut, copy, paste, rename, tags, delete | undo, more ... sort | two panes, preview, settings. Buttons that cannot be used turn grey and stay where they are.
- **Name column first:** in the list the name takes all the room that is left. Below a pane width of 980 the type goes, then tags (640), date (420) and size (300).
- **Narrow windows:** below 1180 the words beside the icons on the right go; below 1000 the preview goes when there are two panes; below 860 it always goes and the
  search becomes a button that opens; below 620 the sidebar goes.

## Elevation & Depth

Depth comes from the surfaces. Only what floats has a shadow: 8 down, 20 soft, black at 45 % (light: 20 %). A question darkens the window behind it by half.
Menus and messages appear in 150 to 200 ms, moving 4; with animations turned off in Windows they appear at once.

## Shapes

5 for buttons, files and fields, 7 for the top corners of tabs, 8 for what floats and for tiles. Pictures and video frames: 6 in the grid, 8 in the preview, 3 and 4 where they are as small as an icon. In a selected tile
the line around the picture is the text colour at 72 %. Icons are Fluent's regular line icons, 20 and 16, one colour.
In the program they come from the font Segoe Fluent Icons, which is part of Windows 11.

## Components

- **File in the grid:** picture, then the name on up to three lines. A selected file shows its whole name. A line may end after `_` and `-`, never just
  before the ending of the name. Tags are dots before the name.
- **Renaming in place:** the field has the size of the name and grows with it. Only the part before the ending is selected. A name that does not work says why at once.
- **Selection:** as in Windows, and a drawn rectangle. The status line gives number and size.
- **Folder sizes:** only the number, no bar beside it in the list (the person asked for that). Bars under "What takes the most space" in the preview are
  an option in Settings, off by default. Drives keep the bar of their free
  space. While a size is counted: a small ring and "2.56 GB so far", the same in the
  list, the preview and the status line.
- **Details of a file:** after the mouse has rested on a file for 1 second. Whole name, type, dimensions or length, size, date, tags; for a folder also how
  many items it has and how to open it in a new tab. Above the file (below it where there is no room, and in the list), so that the file stays in sight. It
  goes with the first click, key, turn of the wheel, or when the mouse leaves the file, and never comes over a menu or while dragging. In the program it must
  only show what is already known or comes from a worker: it may never wait for the disk or open an online file.
- **Pictures looking out of a folder:** in the grid from medium tiles on, up to three small pictures rise behind the front of the folder after the mouse has rested on it for
  0.15 seconds, and go when it leaves. The folder is a picture of our own in two parts; folders with an icon of their own keep it. Can be turned off on the page
  Files. With animations turned off in Windows they appear at once.
- **Folders that open while dragging:** a panel with only the subfolders, 8 beside the folder (4 between panels), like a menu. The folder that gets the files has the
  accent; the words at the mouse name it. Panels stay where they opened and never cover the name they belong to.
- **Settings:** a window of its own, 740 by 520, with four pages: Look, Files, Start and Home, Mouse and preview. It stays in front of the main window, which
  goes on working. Changes show at once; there is no OK button. Only one can be open; Esc closes it. In the program it is a real window of Windows that can
  also be moved outside the main one.
- **Counts at the bottom left:** a folder with its number, a sheet with its number, then what is selected and its size. Hidden files and folders are not counted, nor hinted at,
  unless they are shown (the person asked for that); the same goes for "Contains". Only a kind chosen in a search gives "2/3": 2 of the 3 found. The tip says
  it in words.
- **Results and tagged files:** grid or list, with the folder below the name. A click on it, or "Show in its folder", goes there with the file selected.
- **Two panes:** the active one has a line of accent above its title, which is semibold on the lighter bar, and its selection has the accent; the other one's is grey.
- **Menus:** icon, words, key at the right. Our own entries first, then "From other programs".
- **Command search (Ctrl+Shift+P):** every command with its key, and folders. What cannot be used now stays in the list and says why.
- **Renaming many files:** rules at the left, "Now" and "Afterwards" at the right, the changed part marked. The button gives the number, and is off as long as
  one name does not work. One undo takes all of it back.
- **A file that is already there:** both side by side, with what is newer or larger in semibold. "Keep both" is the main button; with equal size and date it is "Skip".
- **A folder that is already there:** "Merge" is the main button, as in Windows, and never replaces a file without asking. A folder is never replaced as a
  whole. Cancel, also halfway, leaves everything as it was.
- **When some files could not be copied:** one window at the end with each whole name and the reason in plain words; "Try again" and "Skip these".
- **Messages:** bottom right, saying what happened, with Undo where there is one; gone after 8 seconds.
- **Empty, not found, not allowed, not connected:** what is the case, why, and one button that helps.
- **Keyboard:** the current file has a line in the text colour, also when it is not selected, from the first arrow key until the next click. Ctrl with the
  arrows moves only that line, Ctrl+Space selects or releases the file. The files are one stop of Tab; on a button the arrows leave the files alone. Buttons
  have a line of 2, inside the edge.

## Do's and Don'ts

- Do say what will happen before it happens, and offer undo afterwards. Do name the number of files on the button.
- Do ask before deleting for good, with Cancel as the main button.
- Do leave room for Italian: words on buttons may be 40 % longer.
- Don't cut a name where there is room below it. Don't use an icon without a tip that names it and its key.
- Don't move or hide buttons depending on what is selected.
- Don't use colour as the only sign, or a coloured line at one side of a box.

## When each part is built

| Step | Parts |
|---|---|
| Milestone 7 | Behaviour only: selection, renaming, deleting, undo, dragging, folders that open while dragging. Windows shows its own questions, progress and right-click menu for now |
| Milestone 8 | This look in dark and light: colours, toolbar, status line, menus of our own buttons, states, Settings, recent files, details under the mouse, pictures looking out of folders |
| After that | Command search; renaming many files; folder sizes and tags; our own question for files that are already there; our own progress with a list of what is being done; our own right-click menu; much later a photo timeline |

Different from 0.6.0: a second row for the toolbar and a status line (together 62 more in height), Windows' greys and accent instead of the present blue greys, the
sidebar 8 wider, the preview 10 wider. Scrolling, the order of search results and what Home shows stay as they are.
