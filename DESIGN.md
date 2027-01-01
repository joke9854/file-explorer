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
and one simple shadow, so it costs almost nothing to draw. Two more themes, "Frosted dark" and "Frosted light", take their light from the wallpaper. They can be chosen in Settings;
the plain dark and light ones stay the default, and have no blur, nothing see-through and no gradient.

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

### Frosted dark

The person asked for it on 26 December 2026, with Glint's demo as the example. It is **not** a see-through window: the window is plain carbon, and the wallpaper only gives it light.

| Name | For | Colour |
|---|---|---|
| window | behind everything: tabs, path row, toolbar, sidebar, status line | 111313 |
| light | the wallpaper, blurred until only its colours are left, more saturated, at 36 %. Fullest at the top left, gone at about 60 % of the height | from the wallpaper |
| sheet | the files and the preview, one surface with a line at its top and left and a corner of 10 at the top left | F5F5FF at 4 % |
| field, its line | path, search, input | F5F5FF at 8 %, 9 % |
| hover; on; pressed; active tab | veils, so that the light runs on below them | F5F5FF at 6; 11; 14; 15 % |
| menu, its line | everything that floats; nearly solid | 232427, F5F5FF at 13 % |
| line, line2 | borders; separators | F5F5FF at 8 %, 20 % |
| text, dim, faint, off | as in dark | F7F7F8, B9B9BE, 94949B, 73737A |
| selected, its line | in the active pane | accent at 22 %, 45 % |

Buttons, fields and tabs have corners of 7. Bars, sidebar and tabs have no surface and no line of their own. A view on the sheet has none either: a patch on it would cut the light off.

### Frosted light

The wallpaper lies evenly blurred behind the whole window and only tints it. White veils lie on it: 44 % behind the tabs, 64 to 66 % on the bars, the sidebar and fields, 70 % on the preview,
83 % on the files. The other values are in `style.css` under `.glass`. Agreed with the person on 26 December 2026, after pictures with four wallpapers:

- **The files are always the lightest,** then the sidebar and the bars, then what is behind the tabs, whatever the wallpaper. Between files and sidebar are at least 8 of 255. For this, every wallpaper
  is brought to nearly the same brightness before the veils go on it.
- **The colour stays gentle:** bars and sidebar are never more colourful than with the wallpaper of the model, the files about half as much. A weaker wallpaper is not made stronger.
- **Edges are dark lines,** 1B3A4A at 13 %, beside the sidebar, beside the preview and below the toolbar, so that there is an edge even where the colours are alike.

### Mica: only to look at

"Mica light" and "Mica dark" are in the model since 27 December 2026, because the person wanted to see them, with the numbers Microsoft uses for it. **They are not to be built** unless the person says so.

### Both frosted themes

- **At most two neighbouring colours.** A wallpaper with more is blurred further, and a very strong one is made paler, so that the window has one soft light and not several patches. Dark with the wallpaper of the model needs neither.
- Menus and the settings window are solid: the light is only in the main window.
- **Text must be readable on any wallpaper.** The light is limited by how bright the wallpaper is, worked out from its own colours, not from the one in the model.
- **The picture in the model is only an example** (`wallpaper.webp`, drawn for this). The program takes the wallpaper of Windows. Without one, or with a plain colour, that colour is the light.
- With a contrast theme of Windows neither is used.

## Typography

Segoe UI in two sizes: 12 for files and facts, 13 for anything pressed or typed in. 14 semibold for the title in the preview and for groups. 18 for
a question in a window, 18 for the title of a page in Settings. Semibold marks rank; there are no capitals for effect. Numbers have equal widths.
"Text size" in Settings has seven steps: 11, 12 (normal), 12.5, 13, 13.5, 14 and 15 for files; what is pressed is always 1 larger, and the sidebar grows 16 for each whole step.

## Layout

| Part | Size |
|---|---|
| Title bar with tabs | 36; tab 28 high, 4 above the row below, 4 apart, 200 wide, shrinking |
| Path row | 42; back, forward, up, refresh, path, search 250 |
| Toolbar, always visible | 40; buttons 32 |
| Sidebar | 208; rows 30 |
| Title of a pane, with two panes only | 32 |
| Column titles, list rows | 30, 28; 42 in results, with the folder below the name |
| Preview | 330 |
| Status line | 28 |

- **Toolbar:** New | cut, copy, paste, rename, tags, delete | undo, more ... sort | two panes, preview. Settings are at the end of the "more" menu and on Ctrl+, (the person moved them there). Buttons that cannot be used turn grey and stay where they are.
- **Name column first:** in the list the name takes all the room that is left. Below a pane width of 980 the type goes, then tags (640), date (420) and size (300).
- **Narrow windows:** below 1180 the words beside the icons on the right go; below 1000 the preview goes when there are two panes; below 860 it always goes and the
  search becomes a button that opens; below 620 the sidebar goes.

## Elevation & Depth

Depth comes from the surfaces. What floats has a shadow: 8 down, 20 soft, black at 45 % (light: 20 %). The active tab is raised in all themes: a shadow 3 down, 8 soft, black at 53 %
(light: 12 %), one 1 down, 2 soft (40 %, 14 %), and a light line along its upper edge. A question darkens the window behind it by half.
Menus and messages appear in 150 to 200 ms, moving 4; with animations turned off in Windows they appear at once.

## Movement

The person added this on 27 December 2026. It shows where something comes from and where it goes. 280 ms, quick at first and slow at the end: cubic-bezier(.2, .8, .2, 1). What goes away takes 170 to 180 ms. Folders have times of their own since the person tried it in 0.8.2 and found them good but not as good as Glint's.

**From 0.8.11 Glint's movement, kind "usual", and Glint's loading of pictures are what one gets at first** (chosen by the person on 30 December 2026 after trying both in 0.8.10). What is below is Comet's own, of which the movement stays as a choice; its way of loading is gone from 0.8.12 (decided by the person that day). It holds for both where Glint's is not named. The numbers of Glint's are in `PLAN.md`, "Glint's movement and pictures". With it:

- **Between grid and list** only the pictures fly. To the list, the names and columns stand in their places at once; to the grid, the name comes with its tile. The old view fades.
- **Up to 8 files that come or go:** the others glide to their places in 170 ms, rows up and down, tiles along their row. What leaves a row of tiles at one end comes in at the other end of the next. With groups too.

Comet's own:


- **Another tab:** the raised shape glides to it, and the content comes in from that side, moving 18.
- **A closed tab** fades where it was, getting a little smaller, and the others close the gap.
- **Into a folder:** one small step towards it, 190 ms, cubic-bezier(.2, 0, 0, 1). Both views get larger by the same 6 % around the place where the folder was, as if they were one picture: what was there before from 100 to 106 %,
  what comes from 94.34 (100 / 1.06) to 100 %. The old one is gone by half way, and the new one is as solid as the old one is not: with t from 0 to 1 over the first 95 ms, the old one is (1 - t)² solid. So two texts are never both there to be read.
  Leaving a folder is the same step back. A jump to somewhere else fades in the same way and rises 12, without getting larger. The path and what is in the preview fade in with it.
- **The first picture is already on its way:** it shows the folder 16 ms into the movement, not as it was before.
- **A thumbnail that comes** fades in over the icon in 150 ms, from 0.8.7 over its quiet tile (see below; from 0.8.11 with Glint's loading, the only one from 0.8.12), also while the step into a folder still runs. One that is there already when a folder opens, and one that takes the place of another size, is simply there.
- **What the mouse is on, from 0.8.7** (agreed by the person on 28 December 2026): its ground fades in within 70 ms and out within 160 ms, as in Glint, in files, sidebar, bars and menus. The colour of the text changes with it.
  What is selected, pressed or has the focus of the keyboard is there at once, and while the page scrolls nothing fades.
- **The quiet tile, from 0.8.7** (agreed by the person on 28 December 2026): while the picture of a photo or a video is on its way, its place shows a plain grey tile, 333333 in dark and E8E8E8 in light, on a frosted ground white 8 % in dark and 1B3A4A 8 % in light,
  with the corners of thumbnails and no line, 4 wide to 3 high within the room for the picture. The bright icons of other programs, all at once, made the opening of a folder look hard.
  If no picture comes, the icon of the file fades in over it. Files of a type without pictures have their icon from the beginning, and so do folders. In contrast themes the icon stays.
- **The preview** slides in and out at the edge. The files have their final width from the beginning, so that they are laid out only once.
- **A group** that is folded or opened: files and headings go to their new places, the arrow turns.
- **Nobody ever waits for it.** Clicks, keys and the wheel work at once and for what is there now; the next action ends what is still moving. A folder that is not read yet does not move until it is, and then only if that was quick.
- Off with the switch "Movement" on the page Look, and always when animations are turned off in Windows.

## Shapes

5 for buttons, files and fields, 8 for tabs, for what floats and for tiles. Pictures and video frames: 6 in the grid, 8 in the preview, 3 and 4 where they are as small as an icon. In a selected tile
the line around the picture is the text colour at 72 %. Icons are Fluent's regular line icons, 20 and 16, one colour; only those of places have a choice of three styles, see below.
In the program they come from the font Segoe Fluent Icons, which is part of Windows 11.

## Components

- **File in the grid:** picture, then the name on up to three lines. A selected file shows its whole name. A line may end after `_` and `-`, never just
  before the ending of the name. Tags are dots before the name.
- **What is highlighted is what can be dragged, from 0.8.11** (asked for by the person on 30 December 2026; how exactly it fits is still to be confirmed by them): in the grid the highlight is as wide as the tile and only as high as the picture and the lines of the name that are there. The mouse on it, the selection, the click, dragging and what a frame touches
  all mean this same area, and a frame begins outside of it. In the list a selected row can be dragged from anywhere in it, another one by its picture and name; beside them a frame begins. A row ends with the last column (from 0.8.12).
- **Menus** are as wide as their widest row needs, each row with its text, a gap and its key, at least 200. Names of other programs, files and tabs end in "…" where the menu would get wider than 320 (more with larger text); our own words are never cut.
- **Renaming in place:** the field has the size of the name and grows with it. Only the part before the ending is selected. A name that does not work says why at once.
- **Selection:** as in Windows, and a drawn rectangle. The status line gives number and size.
- **Folder sizes, from 0.8.8** in the card and the preview, later in the list: only the number, no bar beside it in the list (the person asked for that). "What takes the most space" shows five lines, and up to 100 with "Show more". While hidden files are off, they are one line without names, and a switch leaves that out (from 0.8.9). Bars there are
  an option in Settings, off by default. Drives keep the bar of their free
  space. While a size is counted: a small ring and "2.56 GB so far", the same in the
  list, the preview and the status line.
- **Details of a file:** after the mouse has rested on a file for 1 second. Whole name, type, dimensions or length, size, date, tags; for a folder also how
  many items it has and how to open it in a new tab. Above the file (below it where there is no room, and in the list), so that the file stays in sight. It
  goes with the first click, key, turn of the wheel, or when the mouse leaves the file, and never comes over a menu or while dragging. In the program it must
  only show what is already known or comes from a worker: it may never wait for the disk or open an online file.
- **Pictures in folders:** always there, not only under the mouse (the person decided this on 27 December 2026, after 0.8.3). They are the newest pictures, videos and PDFs directly in the
  folder, in the grid in tiles of 60 or larger, in the list from the second size on, and in the preview. Hidden files are not shown there. A folder without any, and every folder in tabs, menus, tiles of 48 and the smallest list, is
  drawn shut. The folder is our own drawing in parts: a back, the pictures, a front with a line of light along its upper edge. Folders with an icon of their own keep it, but only if it is another one than the usual folder of Windows (from 0.8.9).
- **Icons beside folders, from 0.8.9** (asked for by the person on 29 December 2026): in the grid an icon of a program, a document or a folder with its own icon is drawn at 79 % of the size, so that it is at most as wide as our folder, and stands on the same line.
  What counts is what can be seen of it, not the empty edge some have. Thumbnails, and the quiet tile in their place, keep the full size. The list and Home stay as they are.
  Under the mouse the pictures come up by 1.6 of 40, those behind by 2.4, in 160 ms; not with movement turned off.
  "Folders" on the page Look in Settings has four choices, shown as small pictures. The exact shapes are in `design/prototype/art.js`:
  - **Pictures on top** (the one to begin with): up to two, with a white edge, standing above the folder.
  - **Pictures fanned out:** up to three, turned by 11 degrees to the left and right; two are turned by 8 and 6.
  - **Inside, as in Windows:** one, behind a low front with a wave.
  - **Without pictures:** always shut, and no folder is looked into.
- **Pictures in the list** (asked for by the person on 27 December 2026; the program showed only icons there until 0.8.4): thumbnails of files, and pictures in folders. The slider at the bottom
  right and Ctrl with the wheel give the list five sizes of its own, kept apart from those of the grid: pictures 16, 24, 32, 44 and 60 high in rows of 28, 34, 42, 54 and 70. It begins with
  24. The room for the picture is 1.35 times as wide as high, so that all names begin at the same place. No length of videos on them.
- **What pictures in folders may cost:** nothing the person waits for. The pictures of the open folder itself come first. Folders on the screen are looked into afterwards by a worker, one at a
  time, only on the drives of this PC, never through links or into online folders, and that stops as soon as another folder is opened. What is found is kept like other thumbnails.
- **In place of Windows Explorer:** the page Windows in Settings (asked for by the person on 27 December 2026 after Glint's), everything off to begin with: one switch for all; the entry in the
  right-click menu; opening folders; Win+E; "Open" and "Save as" (after 1.0, decided by the person on 27 December 2026; until then the row is not shown and no text names it); keep running when the window is closed; start with Windows. A switch that needs
  another turns it on too, and off with it. Below Win+E, "Catch Win+E while waiting beside the clock" ("Add it but optional", the person on 31 December 2026): off to begin with, not turned on by any
  other switch, and grey until Win+E and keeping running are on. Switching off leaves Windows exactly as it was before.
- **Icons of places** in the sidebar, on Home and in tabs: "Icons of places" on the page Look has "One colour" (as before), "Lines in colour" (Lucide's, with a fill of 20 %; darker on
  light) and "Full colour" (the one to begin with). Home, Documents, Pictures and Videos in full colour are Microsoft's Fluent colour icons; Desktop, Downloads, Music and the drives are
  drawn for this program in the same manner. All are in `design/prototype/icons.js`. Selecting a place never changes the colours of its icon.
  In the sidebar they are 20 large, in tabs and titles of panes 16. A tab in one of the usual folders has the icon of that place, and the Recycle Bin is full or empty everywhere alike.
- **Sidebar** (added by the person to the model on 27 December 2026): its edge can be dragged, from 150 to 480 and at most 40 % of the window; a double click gives the usual width back; with the
  keyboard the arrow keys move it by 16, Home and End go to the ends. Its sections (places, favourites, tags, This PC) and what is in each can be put in another order by dragging; a line
  shows where it will go, Esc leaves everything as it was. The same is in the right-click menu ("Move up", "Move down", "Move section up", "Move section down", "Reset sidebar width", "Reset
  sidebar order") and on Alt+Shift+Up and Down. The places have a heading only when they are not at the top. What moves slides to its new place in 280 ms. With undo.
  Width and order are kept with the settings.
- **Boxes for selecting, from 0.8.14** (the person saw them as a picture and said that they look right, 31 December 2026): 18 by 18 with corners of 5, at the top left of a tile, in the list before the
  icon, where there is always room for it so that nothing moves. Empty and only under the mouse: the ground at 90 %, a line of 1.5 in the text colour at 70 %. On what is selected, also without the mouse:
  the accent with a tick in the colour of text on it, grey in the pane that is not active. A click adds the file to what is selected or takes it out, with Shift it selects up to there; two quick clicks open
  nothing, dragging does not begin on it, and no details come while the mouse is on it. There at once, without fading. Smaller in tiles that are too small for it. A switch in the settings, on to begin with.
- **Folders that open while dragging:** a panel with only the subfolders, 8 beside the folder (4 between panels), like a menu. The folder that gets the files has the
  accent; the words at the mouse name it. Panels stay where they opened and never cover the name they belong to.
- **Settings:** a window of its own, 740 by 520, with six pages: Look, Files, Order and view, Start and Home, Right-click menu, Mouse and preview. A page or a row is only there once what it is about works. It stays in front of the main window, which
  goes on working. Changes show at once; there is no OK button. Only one can be open; Esc closes it. In the program it is a real window of Windows that can
  also be moved outside the main one.
- **Counts at the bottom left:** a folder with its number, a sheet with its number, then what is selected and its size. Hidden files and folders are not counted, nor hinted at,
  unless they are shown (the person asked for that); the same goes for "Contains". Only a kind chosen in a search gives "2/3": 2 of the 3 found. The tip says
  it in words.
- **Order and view:** the page in Settings has what applies to every folder: grid or list, order, direction, groups, and folders first, mixed or last. A folder where the
  person changes the order, the groups, the columns or their widths keeps its own; grid or list and the size of the icons stay with the pane. "Use the standard view" in the menu of
  the titles and of an empty place gives that up for one folder, "Reset all" in Settings for all, with undo. "Use these columns in all folders" in the menu of the titles makes the
  columns and widths of the open folder the standard, also with undo; folders with their own keep them.
  A search looks like the folder it searches.
- **The view for all folders inside:** choosing the view that is on already asks "Show the subfolders as a grid too?", tells how many folders it changes, and does it at every level below.
  Order and groups of those folders stay. With undo. If there is nothing to change, a message says so.
- **Groups:** a heading over the files that belong together, by name, date, type, size or tag, with their number. A click folds a group; the menu of the button "Group" folds or opens all.
- **Hidden files,** while they are shown: picture at 50 %, name in the dim colour, so that they are never taken for ordinary ones.
- **Sizes of the grid:** 48, 60, 72, 84, 96, 112, 128, 152, 176, 216 and 256.
- **Space between items, from 0.8.7** (asked for by the person on 28 December 2026; not in the model yet): Settings, "Order and view", with three choices for all folders. "Compact" is the one to begin with (chosen by the person on 28 December 2026).
  In Compact a short name should not lose its last letter to a second line: look at names like `TEST_0.8.5.md` in the real font, and make the narrowest tile up to 4 wider if that helps.

  | | Wide, as until 0.8.6 | Normal | Compact |
  |---|---|---|---|
  | Narrowest tile | 104 | 94 | 84 |
  | Tile for a size | 1.4 x size + 14 | 1.34 x size + 10 | 1.34 x size + 4 |
  | At the sides, above, picture to name, below | 8, 12, 7, 9 | 5, 7, 5, 5 | 2, 4, 4, 2 |
  | What is left of a row | spread over all tiles | tiles up to 6 % wider, the rest stays at the right | as Normal |
  | Lines kept free for names | as many as chosen | as many as the longest name of the folder needs, at most those chosen | as Normal |
  | Rows of the list | as they are | 2 lower | 6 lower |

- **Size of folders and pictures, from 0.8.7** (asked for by the person on 28 December 2026; not in the model yet): any whole number, in the grid from 48 to 512 and in the list from 16 to 96.
  - The slider goes to every number. Beside it stands the size. A click on it opens a small menu with a field to type the number, and where it applies.
  - **Where it applies** works like the view. Changing the size changes this folder, which then keeps its own. The menu has "Use for the folders inside too", which asks first and tells how many it changes,
    "Use for all folders", and "Use the size from settings". All with undo. Grid and list each have their own size.
  - Settings, "Order and view", has the size for all folders, for grid and list, as a slider with a field.
  - Ctrl with the wheel, a pinch, and Ctrl with + and - go in steps as before (the sizes above, then 320, 384, 448 and 512; in the list 16, 24, 32, 44, 60, 76 and 96), since single numbers would take too long.
- **Results and tagged files:** grid or list, with the folder below the name. A click on it, or "Show in its folder", goes there with the file selected.
- **Two panes:** the active one has a line of accent above its title, which is semibold on the lighter bar, and its selection has the accent; the other one's is grey.
- **Recent files,** when Windows keeps no list of them: the row in Settings says so, and where in Windows that can be turned on. It is never just empty.
- **Name and icon:** the program is called Comet. Its icon is a folder in orange to red that leans forward, with two lines of speed cut into its left side (`design/icon/`). It is only the icon of the program: folders in it keep their own looks.
- **Menus:** icon, words, key at the right, also in the menus of the toolbar. Our own entries first, then "From other programs".
- **Right-click menu:** cut, copy, rename, share and delete as icons at the top. "Compress to" has ZIP, 7z and TAR, and "More options" with name and strength; on an archive it is "Extract",
  here, to a folder of its own, or elsewhere. "Share with" has what Windows offers. The page in Settings says which programs are shown directly and in which order; the others are under "More programs".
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
| Milestone 8 | This look in dark, light and frosted: colours, toolbar, status line, menus of our own buttons, states, Settings with order and view for each folder, groups, recent files, details under the mouse, pictures in folders and in the list, our own right-click menu with compressing, extracting, sharing and the choice of programs |
| Later | Command search; renaming many files; folder sizes in the list; tags; our own question for files that are already there; our own progress with a list of what is being done; much later a photo timeline |

Different from 0.6.0: a second row for the toolbar and a status line (together 62 more in height), Windows' greys and accent instead of the present blue greys, the
sidebar 8 wider, the preview 10 wider. Scrolling, the order of search results and what Home shows stay as they are.
