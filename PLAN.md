# File explorer: development plan

A light, fast Windows file explorer in Rust. Working title only; it needs its own name and look.

**Must-haves:** multiline file names, tabs, dual pane, preview pane, thumbnails, search.
**Goal:** feel as fast as File Pilot and use a similar amount of memory.

## Decisions

| Topic | Decision |
|---|---|
| Test PC | Windows 11, Lenovo IdeaPad 5 14ALC05, 8 GB RAM, external 24-inch Philips monitor |
| Grid names | Up to 3 lines, full name when selected; confirmed after trying it |
| Dual pane | Two panes side by side first, free splitting maybe later |
| Search | Current folder and subfolders first, whole drive maybe later |
| Previews | Images and text, then PDF and video; Office later |
| Drawing | Our own, not GPUI. See below |

**GPUI was measured on 24 December 2026** (branch `gpui-test`, GPUI 0.3.0, a window with names only) and we keep our own drawing. On GitHub's machine: 17.6 MB
against 13.7 with 50,000 files, 9.1 against 6.3 with none; start without files about 86 to 100 ms against 39. On the person's PC: GPUI 40.1 MB, 48.1 MB for
graphics and a start of 375 ms, against 14.4, 15.5 and 123 for 0.7.2; the windows did not show the same there, so that is only a rough comparison.
That branch is left alone.

What the PC changes:

- **Memory comes first.** 8 GB is shared by Windows, every app and the built-in graphics, so images held by the graphics chip count towards our limits too.
- **Two screens may use different scaling.** Text must stay sharp when the window moves between them, so this is built into milestone 1 rather than added at the end.

## What is already proven

A throwaway test app was built on Linux and run under Wine (a Windows compatibility layer):

| Question | Result |
|---|---|
| Can Windows builds be made in the cloud session? | Yes, in about 27 seconds from scratch |
| Can the window be run and screenshotted there? | Yes |
| Do names wrap over several lines? | Yes, when they contain spaces |
| Names with no spaces (`IMG_2026_edited_final.jpg`)? | **No.** They ran over their neighbours, so we need our own line breaking |
| Program size | About 0.3 MB for the test |

Not proven: real speed and memory use. Wine draws in software, so its numbers mean nothing for a real PC.

## Design

| Part | Choice | Why |
|---|---|---|
| Drawing | Direct2D and DirectWrite, no UI framework | Avoids the per-item overhead that makes Files heavy |
| Windows access | Microsoft's `windows` crate, kept in one module | Confines `unsafe` code to one place |
| Copy, move, delete | Windows' own engine (`IFileOperation`) | Recycle Bin, progress and conflict dialogs come with it |
| Right-click menu, other apps' previews | Separate helper process, started on demand | A faulty add-on cannot crash the explorer, and its memory is freed afterwards |
| Slow work (disk, thumbnails, search) | Background threads, cancelled when you leave the folder | The window never freezes, even on a dead network drive |
| Other libraries | As few as possible | Smaller, faster, fewer surprises |

### Memory rules

1. Prepare icons, text and thumbnails only for items on or near the screen.
2. Give the thumbnail cache a fixed limit and drop the oldest first.
3. Background tabs keep their path and scroll position, not their images.
4. Load previews only while the preview pane is open.

### Provisional targets

To be replaced after measuring File Pilot on the same PC in milestone 1.

| Measure | Target |
|---|---|
| Window visible after launch | under 0.3 s |
| Folder with 50,000 files usable | under 0.5 s |
| Scrolling | matches the screen's refresh rate |
| Memory, one tab, no thumbnails | under 60 MB |
| Memory, large photo folder | under 200 MB, and does not keep growing |

## Milestones

Each one ends with an `.exe` to try. The next starts only when the current one feels right.

| # | You get | Done when |
|---|---|---|
| 1 | **Browse:** grid with multiline names, folder navigation, mouse and keyboard, smooth scrolling, sharp on both screens | Long names are readable with and without spaces; speed and memory measured against File Pilot |
| 2 | **Everyday view:** list view with columns, sorting, real icons, path bar, sidebar with drives, live updates | You can browse with it all day |
| 3 | **Tabs and dual pane** | Tabs and panes work by mouse and keyboard and are restored on restart, with view, sorting and column widths |
| 4 | **Thumbnails**, and favourites on the Home page | Large photo folders scroll smoothly and memory stays capped |
| 5 | **Search:** instant filter in the folder, background search in subfolders | Results appear while you type and never block the window |
| 6 | **Preview pane:** images and text first, then PDF and video through Windows | Switching files quickly never stutters |
| 7 | **File operations:** copy, move, rename, delete, new folder, undo, drag and drop, right-click menu | Every safety test below passes |
| 8 | **Finish:** settings, including icon size, text size and the distance per click of the wheel, recent files on the Home page as an option, themes, the language of Windows (Italian on the test PC, English when there is no translation), installer | It can replace your current explorer |

Status: milestones 1 to 7 are done and in `main` (0.7.4). All were tried on the test PC. Milestone 8 is being built, in the parts listed under "Milestone 8 in detail".

Version 0.5.0 on the test PC:

- The first results of a search in subfolders come quickly, right after starting the PC, in a big folder and on all of D:.
- Results in the order in which they are found, and sorted only when untouched: "its fine", not messy. Thumbnails and scrolling in results
  are good, and with two panes it is clear which one is searched. So all of this stays.
- "file pilot seems to have a more sharp or better quality thumbnails". The same screenshots in both had 40 to 50% more fine detail there.

Version 0.4.1 on the test PC, in a folder of 254 screenshots, with the mouse wheel:

| | Laptop screen | Philips monitor |
|---|---|---|
| Refreshes a second | 60.0 | 75.0 |
| Missed while gliding, and the longest | 7 of 315, 27 ms | 2 of 302, 40 ms |
| Drawing a frame | 2.71 ms | 2.46 ms |
| Memory, and for graphics | 17.6 and 30.4 MB | 23.4 and 34.0 MB |

- Start 214 ms, reading 0.8 ms. Windows tells there what was really shown, so these are no guesses, and the rate of the second
  screen is found. The panel mixed both screens after the window moved (27 ms is two refreshes of the other one); fixed in 0.5.0.
- Smoothness: "better than before, but i think the problem was also the wheel of my mouse that sometimes skips a scroll", since
  the touchpad was better. The distance of a click is fine, and Home is as wanted. So the curve, the distance and Home stay.

Milestone 4 (0.4.0) on the test PC:

- In a photo folder: start 195 ms, reading 0.7 ms, a frame 2.48 ms, memory 21.9 MB, memory for graphics 31.3 MB, 180 thumbnails kept
  (3.3 MB). In a recording later: 254 thumbnails (4.6 MB), 16.3 MB and 32.5 MB.
- Thumbnails appear quickly, are sharp on both screens, and pinching changes their size. Videos have them; PDFs do not, which is fine
  until the preview pane shows them.
- "Safely remove" works, but everything was always loaded before it could be clicked. Removing while loading stays untested.
- Scrolling was not smooth enough: "i think there is something wrong with it but i can't put a pin on it."
- Home is what the person had in mind, but "maybe remove the user folder and the SSds from the page."

Milestone 3 (0.3.0) on the test PC:

- Start to first picture 116 ms, drawing a frame 2.07 ms, memory 11.6 MB after going around with three panels open.
- The snap menu appears. Moving between laptop and monitor keeps a sensible size and sharp text.
- Everything came back after a restart. The person wants that as an option: normally the app should open a Home page,
  as File Explorer does. That is 0.3.1.
- After "Safely remove" of a real USB stick, its pane goes to This PC.
- Not tried: touch, because the laptop has no touch screen, and a taskbar that hides itself.

Milestone 2 (0.2.2) on the test PC, with its real graphics driver:

- Start to first picture 205 ms, drawing a frame 1.1 to 2.1 ms.
- **Memory 8.6 to 10.6 MB, with real icons; File Pilot is still at about 60 MB.**
- Normal use, live updates, sharp text on both screens and "Safely remove" with the stick's folder open all work.
- OneDrive cannot be checked there, because the person does not use it.
- The touchpad is recognised (the panel showed step 4) and feels better at 60% speed, so that is settled.

Milestone 1 on the test PC:

- **Memory in the user folder: 8 to 10 MB, against 60 to 62 MB for File Pilot.** Milestone 1 had no real icons yet and File Pilot does much more, so this must be repeated later.
- Text stays sharp when the window moves between the two screens.
- Three lines per name and the icon and text sizes are fine for now; options for the sizes come in milestone 8.
- The mouse wheel feels right; the touchpad was too fast, so it now scrolls at 60% of that speed (`TOUCHPAD_SPEED` in `wheel.rs`). Confirmed on the test PC.

Measured with 50,000 files on GitHub's Windows machines, which have no graphics card. Their speed differs from run to run by a factor of two or more, so versions were compared by taking turns on the same machine:

| | Milestone 1 | Milestone 2 |
|---|---|---|
| First picture | 98 to 186 ms | 93 to 218 ms |
| Reading and sorting the folder | 74 to 122 ms | 67 to 123 ms |
| Drawing a frame, grid / list | about 1.1 ms | 1.2 / 1.3 ms |
| Memory, grid / list | 12.4 MB | 12.8 / 13.6 MB |
| The same without Windows' icons | | 11.3 / 12.0 MB |
| Memory in a folder with hundreds of programs (System32) | | 9.4 / 11.0 MB |

Memory will differ on a PC with a graphics driver.

**The app is read-only until milestone 7.** Until then it cannot damage files.

### Milestone 2 in detail

- **List view** with columns for name, date modified, type and size, next to the grid; one key or button switches.
- **Sorting** by any column, both ways, in both views. Folders stay first.
- **Real Windows icons.** One per file type, shared; own icons only for programs, shortcuts and folders that have one. Loaded in the background, with a capped cache.
- **Path bar:** click a part to go there, or click beside it (Ctrl+L) to type or paste a path.
- **Sidebar** with drives (name and free space) and the usual folders such as Desktop, Documents and Downloads. A slow or missing drive must not hold anything up.
- **Live updates:** files that appear, disappear or change show up by themselves, keeping selection and scroll position.
- **Folder shortcuts** open inside the app.

How it was built:

- **Live updates read the folder again** instead of patching the list, because that cannot get out of step. Changes are gathered for 0.15 s, and a folder that takes long to read is read less often.
- **Icons load in two lanes.** Icons of types only need the registry. Icons of single items need their drive, so a dead drive holds up only those. The cache is capped at 6 MB; what scrolled away is never loaded.
- **Each drive is asked for its name and free space on its own thread.** Drive icons are Windows' standard ones, so showing them asks the drive nothing.
- **An open folder would block "Safely remove" for its USB stick**, so the app lets go when Windows asks. Works with a real stick.
- **When the drive of the open folder is gone, the app goes to This PC** and forgets the visits to that drive. A folder deleted from a drive that is still there shows a message instead.
- **Names in the list stay on one line**, also when selected, with the full name in a tooltip: the person chose File Explorer's behaviour. The grid keeps three lines, and all of them when selected.
- **Columns fit the window**; there is no sideways scrolling. Widths can be dragged. Fitting to the contents measures only the rows on screen and the 60 names with the most characters, so it takes no longer in a big folder, but it can miss by a little.
- Sort order, grid or list and column widths are not remembered after closing; that comes with milestone 3.

### Milestone 3 in detail

- **Tabs in the title bar**, which saves height on a laptop screen. Minimise, maximise, close, dragging the window and Windows 11's snap menu must keep working as in other programs.
- **Using tabs:** Ctrl+T new, Ctrl+W close, Ctrl+Tab and Ctrl+Shift+Tab switch, Ctrl+Shift+T reopens the last closed one. A middle click on a folder opens it in a new tab, on a tab closes it. Tabs can be dragged into another order. Closing the last tab closes the window.
- **Dual pane:** a button and a key show two folders side by side, with a line between them to drag. Each tab has its own one or two panes. It is always clear which pane is active; a click or F6 changes it, and the path bar, sidebar and keys act on it.
- **Every pane is independent:** its own folder, history, selection, scroll position, view, sorting and column widths.
- **Remembered on restart:** window size and place, tabs, panes, and the view, sorting and column widths of each pane. A place that is gone, slow or on a screen that is no longer there must not delay or break the start.
- **Memory:** a tab in the background keeps where it was, not its list, texts or icons, and does not watch its folder. It is read again when shown.
- **The settings file** is the first thing the app writes. It lies in the user's local application data, is replaced in one step so that it can never be half written, and a missing or damaged one means the defaults.

How it was built (0.3.0):

- **A tab in the background holds only places and settings.** Showing it reads its folder again. The last
  picture stays for up to 0.06 s meanwhile, so a fast folder appears at once instead of after an empty one.
- **Every request for a folder has a number no other request ever gets.** Results look for the pane with
  their number, so those for a tab that was switched or closed find nobody and are dropped.
- **A drive that is gone sends each visible pane to This PC.** A background tab goes there only when shown,
  so putting the stick back in time loses nothing.
- **The title bar is ours, the rest of the frame is Windows'.** Windows is told where the maximise button and
  the part for dragging are; that is what makes the snap menu, double click, window menu and touch work.
- **With two panes each shows the name of its folder**, bright in the active one, since the path bar is about
  that one only. A selected item in the other pane is grey.
- **Keys:** Ctrl+P for two panes, and Tab besides F6, because F keys need Fn on many laptops. Ctrl+1 to 9 as
  in browsers. Alt+P stays free for the preview pane, as in File Explorer.
- **A new tab starts in the user's folder** (since 0.3.1 on the Home page) with the view, sorting and columns of the active pane. A middle
  click opens the tab without going there.
- **The second pane comes back as it was** when it is closed and opened again, until the app closes.
- **The settings are read before the window exists**, because its place is in them. They are written on a
  worker 3 seconds after a change, and once more when the window has closed. The history, the selection and
  the scroll position are not kept.
- Two windows at once share the file: the one closed last is remembered.

Measured on one GitHub machine by taking turns, middle of 12, one folder of 50,000 files:

| | 0.2.3 | 0.2.3 again | 0.3.0 |
|---|---|---|---|
| Start to first picture | 228 ms | 232 ms | 227 ms |
| Drawing a frame, grid / list | 1.28 / 1.41 ms | 1.28 / 1.40 ms | 1.37 / 1.51 ms |
| Memory, grid / list | 12.7 / 13.7 MB | 12.8 / 13.7 MB | 13.3 / 14.3 MB |

So the start is as fast as before; tabs and panes cost about 0.6 MB and 0.1 ms a frame. On another GitHub
machine, 20 tabs of 50,000 files used 13.6 / 14.5 MB, and showing another tab took 111 ms because its folder
is read again. Two panes of 50,000 files used 18.1 / 19.7 MB.

The Home page (0.3.1):

- **Normally the app starts with one tab showing Home**; the tabs come back only when chosen. The choice stands at
  the bottom of the Home page and **moves to the settings in milestone 8**. The tabs are always written down, so
  the choice works at the next start. The new tab looks like the pane used last.
- **Home is a place like This PC**, with history, keys, middle click and panes, and shows what the sidebar knows:
  usual folders and favourites (since 0.4.1 without the own folder and the drives). Opening it reads nothing, so there is nothing to wait for.
- **The names of the usual folders are in the settings file too.** Windows needs a moment to tell them, and Home
  would otherwise start empty and then jump. Windows is still asked at every start, and its answer goes first.
- Nothing on Home or This PC can be sorted. The switch can only be used with the mouse; keys come with the settings.
- **Home costs no time.** Middle of 12 turns against 0.3.0, each measured twice: a normal start takes 42 and 43 ms
  (0.3.0, with the user's folder: 43 and 43 ms), with 6.3 instead of 7.0 MB in the grid.
- Reading 50,000 files took 155 to 166 ms instead of 133 to 137, and starting there 247 to 251 instead of 237 to 243.
  That code is unchanged, also after compiling; only its place in the program moved. So a difference of that size
  between two versions says little.
- **More groups can follow:** which items start on a new row is decided in three small functions of `grid.rs`.

### Milestone 4 in detail

Asked about recent and favourite files on the Home page, the person said: "Favorite sure, but recent should be an option."

- **Favourites come first:** files and folders can be pinned, and form a group of their own on the Home page. Pinning needs a key and
  something visible to click. They are kept in the settings file. One that is gone or on a missing drive never delays Home, and can always
  be taken off again. Pinning changes nothing about the file itself.
- **Recent files are not part of this.** They come in milestone 8 as an option, off by default.
- **Thumbnails** for whatever Windows can make them for: pictures and videos first of all. They take the place of the icon in the grid, keep
  their proportions, and appear one by one while the type's icon is already there.
- **Tiles need a larger size**, because a thumbnail as small as an icon shows little. Ctrl and the mouse wheel changes it, as in File Explorer,
  and it is remembered per pane. File names keep their three lines. The size of the text stays for milestone 8.
- **Nothing is downloaded:** files that exist only online show their icon, unless Windows already has the thumbnail.
- **Memory has a fixed limit** for thumbnails, whatever the folder and the size of the pictures. What scrolled away is not loaded.
- **Nothing holds on to files:** taking out a USB stick must still work while its thumbnails are being made, and damaged pictures or a slow
  drive must hold up neither the window nor the other thumbnails.

How it was built (0.4.0):

- **Pinning is a star and Ctrl+D.** The star shows on the item under the mouse and on selected ones, and stays, in gold, on
  favourites. In File Explorer Ctrl+D deletes; here it stands for "favourite", as in browsers, and deleting (milestone 7) uses Del.
- **Favourites are a place in the settings file, nothing more.** Home does not look whether they are still there, so a missing
  drive cannot delay it; opening one that is gone says so beside it. Two windows open at once keep each other's favourites.
- **Six tile sizes** (48 to 256), with Ctrl and the wheel, a pinch, or Ctrl and + or -. Smaller than the smallest is the list.
- **Thumbnails come from Windows' own store** (`IThumbnailCache`), which other programs share: one that File Explorer made before is
  there at once, and new ones are made in a helper process of Windows, so a damaged file cannot bring this program down.
  That process (`dllhost.exe`) has memory of its own, not counted in ours. Windows adds new ones to its store, as with File Explorer.
- **Windows is asked once per type** whether it has thumbnails. Folders show no preview of what is in them.
- **Each drive has a queue of its own**, with 3 workers for thumbnails and 1 for icons, so a slow drive holds up only itself.
  They end after 20 s without work, and let go of a drive at once when it is to be removed.
- **What is loaded:** the screen first, then one row before and after it. At most 24 MB of thumbnails are kept. A
  thumbnail of a file that changed, or of another tile size, stays until the new one is there, so nothing flickers.
- **Online-only files** are asked for with "only if you have it already". Microsoft does not say in so many words that this never
  downloads; it follows from not making anything. The Windows build only has a file marked as offline, not a real one.
- **Memory goes down after leaving a photo folder.** Windows holds on to dropped pictures for 3 to 4 seconds and then lets go by
  itself, down to 12 to 14 MB. One second after leaving, the app also asks for the rest, which takes 1 ms and makes it 8 to 10 MB.

Measured on a GitHub machine without a graphics card, so all pictures are in ordinary memory: 4,000 photos in tiles of 128.

| | First time | Again | Two panes |
|---|---|---|---|
| A new screen filled in, typical / worst | 158 / 174 ms | 81 / 111 ms | 94 / 112 ms |
| Slow scrolling: frames lacking a thumbnail | 0 of 400 | 0 of 400 | 0 of 400 |
| Memory at most / some seconds after leaving | 33 / 10 MB | 33 / 10 MB | 39 / 9 MB |

By turns against 0.3.1, each measured twice, middle of 12: a normal start takes 32 and 34 ms (0.3.1: 33 and 33), and memory is the
same: 6.4 MB on Home, 13.4 MB with 50,000 files. Drawing a frame takes 1.15 instead of 1.02 to 1.06 ms.

Still to be seen on the test PC: speed and memory with a real graphics card, real videos and documents, sharpness above 100% scaling,
the pinch on the touchpad, and "Safely remove" of a real stick while its thumbnails are being made.

Smooth scrolling (0.4.1), all in `motion.rs`:

- **What was wrong.** The highlight stayed on the old tile while the page moved. A movement took twice as long as in File Pilot and crept at the end.
  Its clock started again at every click of the wheel. And every click, and every thumbnail that arrived, drew the page once more at the
  place where it was, which cost a refresh of the screen each time.
- **The curve is that of File Pilot**, which the person knows and likes. The hub measured both from recordings on the test PC: one
  click there moves 60, 22, 9, 3, 1 and 1 pixels, 26.7 ms apart, so of what is left 0.41 remain each time. In 0.4.0 it was 0.62, and
  then several frames of one pixel. A slow start, as in browsers, was tried in between and dropped for this.
- One click moves 90 units instead of 108 (File Pilot: 77): "maybe reduce it a bit, then later we could add options for that."
  That is `LINE` in `wheel.rs`, times the lines set in Windows. The touchpad keeps its own.
- **The clock counts refreshes of the screen**, not the moments at which the program happened to run. Their length comes from what
  Windows says about frames really shown, and until then from the settings of the screen the window is on.
- **While the page moves only the movement draws.** Whatever else changed is in its next frame. Measured on a GitHub machine with 60
  clicks of the wheel: 20 of 275 refreshes without movement, and 64 of 259 when every click draws as before; in a folder of
  photos 12 of 161 and 39 of 148. That machine does not say what was really shown, so these are taken from the time between frames.
- **No item is highlighted while the page moves**, as in File Pilot. 0.2 s after the last movement, or as soon as the mouse moves, the
  one under the mouse is, however the page was moved.
- **The touchpad is as before:** its small steps are shown directly, at the same speed.
- The panel counts missed refreshes from what was really shown. The touchpad is left out, since its pauses look the same.

The Home page (0.4.1): the usual folders without the person's own one, then the favourites. The own folder can be made a favourite.
Where the sidebar has no room, an item for This PC takes its place as the way to the drives.

### Milestone 5 in detail

Written by the hub as sensible defaults, apart from the decision "current folder and subfolders first". A better way is welcome, with the reason.

- **One search box per pane**, opened with Ctrl+F or by clicking it. Typing a letter without the box still jumps to a name, as now.
- **Filter:** what is typed narrows the folder at once, from the list already in memory. Esc brings back everything, with the selection and
  the place on the page as they were. Opening another folder clears it.
- **Search in subfolders:** an easy second step from the same box, for the same words. Results appear while it runs, with a sign that it
  is still busy and a way to stop. It ends by itself when the words, the folder or the tab make it pointless.
- **What matches:** parts of names, several words in any order, upper and lower case alike, and letters with and without accents alike
  ("perche" finds "perché"), as the test PC is Italian. `*` and `?` work as in Windows. Only names, not what is in the files.
- **Results are a normal page:** grid with three-line names and list, sorting, thumbnails, icons, favourites, opening, and which folder each
  one is in. One key or click opens that folder with the item selected. Going back from there returns to the results.
- **New results never move what someone is about to click** without need: the selection and the item under the mouse stay in place as far as possible.
- **Nothing blocks and nothing goes round in circles:** links to other folders are not followed. Folders that may not be read are left out
  and counted in one quiet line. A dead network drive holds up only its own search, and a USB stick can still be removed during one.
- **Nothing is downloaded:** searching reads the lists of folders, never files. Folders that exist only online are not opened for it.
- **Memory has a limit** also with a million matches: past it the search stops and says so.
- **Nothing is written:** no index on the disk. What was searched for is not kept in the settings file.
- On Home and This PC the box only filters what is shown. Searching a whole drive is possible from its root; an index for that is for later, if at all.
- Finding text inside files, and by size or date, is not part of this.

How it was built (0.5.0):

- **The logic is apart from Windows:** `query.rs` decides what matches, `walk.rs` goes through the folders, and `win/search.rs` only
  reads the list of one folder. Comparing letters is done here and not by Windows, whose function for it is documented as
  unpredictable with accents written as separate characters.
- **The box is a strip above the items of its pane**, so with two panes it is clear which one is searched. It takes no room until opened.
- **Esc first stops a running search and only then closes it.** Closing the filter brings back the selection and the place, unless another
  item was picked meanwhile: that one was looked for, so it stays selected.
- **A folder of up to 2,000 items is filtered at once**, a larger one by a worker. Every letter ends the work for the one before.
- **Results are added at the end in the order in which they are found**, so nothing moves. When the search is over they are sorted, but only
  if nobody has selected, scrolled or moved the mouse since it began. Otherwise a click on a column title sorts them.
- **More words in finished results pick from what is there;** other words search again 0.2 s after the last letter.
- **Results are a place in the history**, so back and forward lead to them. The last ones are kept, with more than 4 MB only until
  the next step; after that, or in a tab that was left, going back searches again.
- **Four workers of low priority** read near folders before deep ones. The first results are looked for after 60 ms, later ones come every
  150 ms. Past 16 MB of results the search stops and says so.
- **Links are recognised by the mark Windows gives them** ("name surrogate"), which folders of OneDrive do not have. Hidden folders are searched
  only while hidden files are shown.

Measured on a GitHub machine, with files that Windows had just made and so still had in memory. On a disk that was not read yet it takes longer.

| | |
|---|---|
| Picking from 50,000 files, for every letter | 5 ms on the worker, seen after 2 to 3 refreshes of the screen (48 ms) |
| 100,000 files in 2,211 folders, 2,000 match: first / all ready | 69 / 110 ms |
| The same, all 102,210 match | 176 ms |
| Stopping halfway | 1 ms; 28 ms while many results are being sorted |
| Memory with 102,210 results, at most / 6 s after leaving | 27 / 5.5 MB |
| Window busy with taking results, at most | 2 to 4 ms |

By turns against 0.4.1, each measured twice, middle of 12: a normal start takes 37 and 36 ms (0.4.1: 35 and 36), memory is the same (6.2 and 13.4 MB),
and drawing a frame takes 1.11 to 1.15 ms on Home (1.04 to 1.11) and 1.27 ms with 50,000 files (1.25).

Tried there as well: a folder that leads back to the one above it, one that may not be opened, one marked as offline, a path of 386
characters, a name that is not valid text, and a drive that disappears.

Still to be seen on the test PC: the first search of a disk that was not read yet, a slow USB stick and "Safely remove" during a search, and a
dead network drive. Real OneDrive folders cannot be checked there. Files with a path of more than 260 characters are found, but Windows
may refuse to open them or to give a thumbnail.

Sharper thumbnails (0.5.1):

- **The cause:** Windows keeps thumbnails of 48, 96, 256 and 768 pixels (measured; its documentation does not say) and gives the next larger
  one. Tiles of 72 at 125% need 90, so they got 96, already made small once, and going from 96 to 90 mostly blurs.
- **Now at least the one of 256 is asked for.** Making it takes hardly longer than one of 96 (43 instead of 41 ms for a photo of 12 megapixels),
  since reading the photo is most of the work. Having it already, it takes 0.6 instead of 0.2 ms. From 768 the tiles of 128 and 176
  look nearly the same, so that is only used above 256, as before.
- **It is reduced in one step with Lanczos, and sharpened by 40%** (radius 0.6). For 90 pixels this gives 1.35 to 1.6 times the detail of 0.5.0,
  measured on pictures from Windows itself. 80% looks grainy. Beside a dark shape on grey a faint line one pixel wide remains; avoiding it
  altogether costs a third of the gain. What needs no reducing is left as it is.
- **See-through pictures** come from Windows with colours that are not multiplied by alpha yet, which went unnoticed: soft edges
  of an orange ring were yellow. Now that is done first, and sharpening keeps the colours too.
- **At 48 pixels**, the size at the start, photos gain about a quarter, but small text is about the same as before.
- Photos of which Windows only has a smaller one have to be read once more. Files that are only online show what Windows has.

By turns against 0.5.0, each measured twice, middle of 3, in new folders of 800 detailed photos (500 for tiles of 128, on another machine):

| | 0.5.0 | 0.5.1 |
|---|---|---|
| Tiles of 72: a new screen filled in, first time | 251 and 238 ms | 268 and 285 ms |
| The same, again | 96 and 81 ms | 112 and 104 ms |
| Tiles of 48: first time | 253 and 239 ms | 300 and 301 ms |
| The same, again | 110 and 95 ms | 110 and 110 ms |
| Slow scrolling: frames lacking a thumbnail | 0 of 400 | 0 of 400 |
| Tiles of 128: first time | 127 and 127 ms | 127 and 127 ms |
| The same, again | 64 and 95 ms | 80 and 64 ms |
| Memory with tiles of 72, at most / after leaving | 21 / 10 MB | 23 / 10 MB |

This is one to three refreshes of the screen for a whole page of new photos, so there is no second, quicker thumbnail to show in the meantime.

### Milestone 6 in detail

Written by the hub as sensible defaults, apart from two decisions of the person: images and text first, then PDF and video, which matter most
after those; Office files later. A better way is welcome, with the reason.

- **One preview pane at the right of the window**, for the item selected in the active pane. Alt+P opens and closes it, as in File Explorer, and so
  does a button. It is closed at first. Whether it is open, and its width, are remembered; the width can be dragged.
- **The full name stands above or below the preview**, on as many lines as it needs, with type, size, date, and the dimensions of pictures or the length of videos.
- **Images** fill the pane sharply without being enlarged beyond their real size, turned the way the camera held them. What can be shown at once
  (the thumbnail) is there until the real one is ready.
- **Text** shows the start of the file, also of a huge one, with the usual encodings recognised. It can be scrolled, and selected if that is cheap to add.
  Files that are not text are never shown as gibberish.
- **PDF** pages come from Windows itself. The first page appears first, the others while scrolling.
- **Video** shows a still picture and starts only when someone clicks play, with pause, a bar to move in it, and the volume. Sound files too, if that comes for free.
  Nothing ever plays by itself.
- **Everything else** shows its icon and the facts about it. Folders too, without counting what is in them.
- **Switching quickly never stutters:** only the item someone stays on is loaded, old work is cancelled, and the window waits for nothing.
- **Memory:** nothing is loaded while the pane is closed, only one item is kept while it is open, pictures are read no larger than needed, and
  everything is given back after closing. What the parts of Windows for PDF and video need is measured and loaded only at the first use.
- **Damaged or hostile files must not bring the window down.** Where Windows' own readers run inside a program, weigh a helper process of our own,
  as "Design" plans it for other programs' previews, against its cost in memory and time.
- **Nothing holds on to a file longer than needed:** a previewed file can be renamed, deleted or replaced by other programs, and a USB stick can be removed.
- **Nothing is downloaded:** files that exist only online show the icon, or the thumbnail that Windows already has.
- **The app still only reads.** Nothing in the preview can change the file, and links in it do not open by themselves.

**How it was built**

- **A helper process opens the files.** It is the same program, started without a window when the first picture, PDF, video or sound is shown, and spoken to
  through two pipes; paths never stand on its command line. Text is read by the window's own worker, because recognising it is our own code.
  The helper ends when the pane closes, after 20 seconds without work, and with the window however that ends (a job object sees to it).
  It may use 1 GB at most. If it does not begin with a file within 1.5 seconds it is replaced, and after 20 seconds the pane says that the file cannot be shown.
- **The helper gives up its rights when it starts:** with the "low" level of Windows it can read, but not change the person's files.
- **Loading:** the first item after a pause is loaded at once. While others follow within a quarter of a second, only one that stays selected for 0.12 seconds is.
- **Pictures** are read in strips and made as small as shown; of a JPEG, Windows reads a half, a quarter or an eighth when that is enough.
  Colour profiles are not used, as in the thumbnails.
- **Files are read through a stream of our own,** which lets others rename, replace and delete, closes the file after 0.8 seconds of rest, and opens it
  again only if it is still the same.
- **Video** is decoded by the graphics card where possible. Frames come to the window one at a time, already as small as shown.
- **PDF and video parts of Windows** are loaded by the helper only, at the first use.
- **If a video fails with the graphics card,** it is tried once more without. The machines of GitHub have no such card, so there that way runs on Windows' software one.

- **Left for later:** "Safely remove" is announced to the window for the folders its panes show. A video on a stick that plays from a favourite on
  the Home page keeps that stick busy until it is paused or left. Windows then says that the stick is in use; nothing is lost.

**Measured on a GitHub machine** (no graphics card, no sound device)

| What | Result |
|---|---|
| With the pane closed, against 0.5.1 | The same start, drawing and memory, within chance |
| A detailed photo of 12 megapixels, a simple one | 111 ms, 33 to 51 ms |
| First page of a PDF, also the time to load that part of Windows | 167 to 175 ms |
| A text of 0.5 MB | 38 to 49 ms |
| A video plays after the click | 0.07 to 0.2 s without sound; 2.2 to 2.5 s with sound, perhaps because Windows looks for a sound device in vain |
| Drawing a frame while an arrow key is held | 1.6 ms at most |
| Memory of the window | 7 to 8 MB before, 15 to 16 MB at most, 10 MB after closing the pane |
| Memory of the helper | 9 to 13 MB for pictures and PDF, up to 32 MB while a video plays, nothing after closing |

Version 0.6.0 on the test PC: photos, PDF, sound, holding an arrow key and moving between the two screens are all good. Memory while a screen recording of
60 frames per second played: window 14.9 MB, helper 82.9 MB, graphics of the window 27.5 MB; after closing the pane 14.2, 0 and 24.7 MB. The start took 130 ms.
The graphics memory of the helper is not measured yet.

**Not known to be tried yet:** photos of phones in HEIC format, and taking out a real USB stick during a video.

### Milestone 8 in detail

Written by the hub. The person agreed to this order on 25 December 2026. How everything looks and behaves is in `DESIGN.md`, and `design/prototype/index.html` is the working
model that the person approved. Where the two differ, the model counts.

| Version | What the person gets |
|---|---|
| **0.8.0: the new look** | The colours, sizes and shapes of `DESIGN.md` in dark and light, following Windows; the toolbar that is always visible; the status line with the numbers of folders and files; softer corners of pictures; details after 1 second; messages at the bottom right |
| **0.8.1: settings, frosted themes, faster thumbnails** | The settings window; size of icons and text, distance of the wheel, recent files on Home, hidden files, restoring tabs, the theme with "Frosted dark" and "Frosted light", bars under "What takes the most space"; "Order and view" for all folders and for each; thumbnails, see below |
| **0.8.2: tabs, movement, fixes** | What the person found in 0.8.1; raised tabs; movement; one view for all folders inside; see below |
| **0.8.3: no waiting** | Thumbnails that stay, videos without a pause, the movement into folders; see below |
| **0.8.4: language and extras** | Italian, following Windows; files in groups; pictures that look out of a folder; the next picture ready in the preview. Agreed for 0.8.3 at first; moved when its first part was given to the person by itself |
| **0.8.5: folders, sidebar, name and icon** | Folders in three looks that always show their pictures; icons of places in three styles; a sidebar that can be made wider and put in another order; Settings in the "more" menu; thumbnails and sizes in the list. See `DESIGN.md`; asked for by the person on 27 December 2026 |
| **0.8.6: our own right-click menu, and in place of Windows Explorer** | Our own right-click menu with compressing, extracting, sharing and the choice of programs (moved here by the person on 27 December 2026, see below). The page Windows in the settings; see below. Asked for by the person on 27 December 2026, before the installer |
| **0.8.7: any size, less space** | The size of folders and pictures can be any number in a range, for one folder, for the folders inside too, or for all; see below. Less space between items, with a choice of three. Also what the recordings with the media test show: the whole step into a folder, pictures that are made faster, what the mouse is on fades, a quiet tile while a picture is on its way. Asked for by the person on 28 December 2026 |
| **0.8.8: folder sizes** | The size of a folder in its card and in the preview, and "What takes the most space" in the preview; see below. Moved forward from after 1.0 by the person on 28 December 2026 |
| **0.8.9: after the trial of 0.8.8** | One look for all folders, smaller icons of programs, counting that goes on by itself, more lines under "What takes the most space", an option for the line of hidden files; see below. And what the person finds in 0.8.7 |
| **0.8.10: Glint's movement and pictures, to compare** | A choice in Settings between our movement and Glint's, with Glint's four kinds, and between our way of loading pictures and Glint's; see below. Asked for by the person on 29 December 2026 |
| **0.8.11: after the trial of 0.8.10** | Glint's movement and loading are what one gets at first, ours stay as options; the grey tile also with Glint's loading; what is highlighted is what can be dragged; narrower menus; see below. Asked for by the person on 30 December 2026 |
| **0.8.12: installer** | Installing and removing like other programs. Removing also takes back everything 0.8.6 set |

Two more versions come before 1.0.0, agreed by the person on 1 January 2027: 0.8.18, six repairs and seven small additions, and 0.8.19, small files faster; see "For 0.8.18" and "For 0.8.19" below. On 2 January 2027 0.8.20 and 0.8.21 came on top, see "For 0.8.20" and "For 0.8.21".
It becomes 1.0.0 when nothing is left to fix after those and the person agrees.

**Any size, in 0.8.7.** Asked for by the person on 28 December 2026: more steps, best a range from which any number can be chosen, and the size "applied like the view": to one folder, to the folders inside too, or everywhere.
How it looks and behaves is in `DESIGN.md` ("Size of folders and pictures"). For the building:

- A size is a whole number, no longer a level: `ICONS` and `LIST_SIZES` remain only as the stops for Ctrl with the wheel, a pinch and the keys. The rows of the list are worked out from the size, so that the five of today stay as they are.
- What a folder has of its own (order, view) gets the size as well, one for the grid and one for the list, in the same place with the same limit. Settings files of 0.8.6 are read: the sizes in them become those for all folders.
- **While the slider is pulled** the pictures there are get scaled, and new ones are asked for only when it rests. The item that was at the top, or under the mouse, stays where it is. This must stay within a frame in a folder of 50,000 files.
- **Above 256** Windows has to give its next larger thumbnail (768), which costs memory. The fixed limit for thumbnails stays; measure memory and time at the largest size, on a screen at 125 %, and say so if the upper end has to be lower.
  Read in the code of 0.8.6, not measured: thumbnails are made as small as their room before they are kept, so memory follows the area of the window, not the size chosen. Icons of files and programs
  are asked for with at most 256 pixels (`find_icon`), so at 512 and 125 % they are enlarged 2.5 times and look soft. The first look at a folder above 256 can be slow, because Windows has to make the larger thumbnails.

How it was measured (GitHub machine, 28 December 2026): while the slider is pulled from end to end, a picture of the window takes 1.8 ms typically and 5.1 ms at most with 50,000 files, and 2.0 ms and 32 ms (once) with 4,000 photos.
At 512, all photos on the screen were there within 0.4 s; the window took 41 MB, 16 of them for thumbnails. At 125 %, where that is 640 pixels, 46 and 17 MB. So the upper end can stay at 512. The windows there are small, and thumbnails follow the
area of the window, so on a large monitor it will be more, up to the limit there has always been. Icons of files and programs were made for 256 pixels at most and look softer above that.

What the compact space costs, in turns on one machine: going into a folder with new pictures, 88 and 90 of about 315 refreshes were missed, against 71 and 55 of about 297 with the wide one, because more pictures come at once. No clear difference
in other folders. The list takes about 2 MB more than in 0.8.6, the same with 4,700 and with 50,000 files; why was not found out.

**The process that ends late.** Three times, always the first time that a GitHub machine had counted the folders in `C:\Windows`, the process ended some seconds after its window was gone (9 seconds the last time). With the memory of Windows for files emptied before
each of 14 tries it ended within 0.1 seconds. Reading the same folders without Comet, single calls of Windows took up to 1.3 seconds the very first time and 0.15 later. So most likely Windows waits for one such call, which nothing can stop, on the disk of a rented machine that
fetches what was never read. Not proven, since it did not happen again while looking. Counting itself stops after 0.3 seconds, and only the one folder being read is held until then. `[look close]` runs that trial.

**After the trial of 0.8.8, in 0.8.9.** The person tried folder sizes on 29 December 2026; all ten steps work. What they asked for, and what the hub found:

- **Folders that look different** (Camera Roll, Saved Pictures, Screenshots, Program Files, Users): `has_own_icon` takes every folder that is read-only or of the system for one with an icon of its own. Windows sets these also for a `desktop.ini` that only has
  a translated name. So Windows' plain yellow folder is drawn, larger and higher than ours, and without pictures. Only a folder whose icon really differs from the usual one of Windows may keep it. The preview has the same fault.
- **Icons of programs are too large beside folders.** Measured in a screenshot of the person at size 70: our folder 55 x 44, Windows' folder 62 x 49, documents 50 x 68, WinRAR 68 x 57, Edge 70 x 70. In the grid they become as wide as the folder at most, see DESIGN.md.
- **Counting starts from the beginning again** after another tab was looked at. In the recording 1.43 GB became 277 MB. What was selected or opened for the preview is counted to its end by itself, one after the other, what is looked at first. What the mouse only
  rested on may stop, but goes on from where it was when it is looked at again within a few minutes. The rules for low priority, copying, ejecting and a minimised window stay.
- **More than five lines:** "Show more" under the list opens up to 100, "Show less" closes them. It stays as chosen while Comet runs. Files are in the list already; with only five lines the smaller ones were left out.
- **The line "Hidden files"** gets a switch in Settings, on to begin with. Off: the line is not there, the size stays the same.

From the trial of 0.8.7 (29 December 2026; all else works), also in 0.8.9:

- **Ctrl+Z does not bring the size back.** The old state is only in `works.kept`, which goes with the message on screen (8 seconds, or the next message). So Ctrl+Z after that does nothing, or takes back an older operation with files. A change of
  size, order, view or sidebar goes into the history of Ctrl+Z like everything else and keeps its place in it, also after the message is gone and after going into another folder. Undoing a size for the folders inside brings back all of them and the
  outer folder too. Ctrl+Y does it again. Nothing of it is kept after Comet is closed.
- **"Show in folder" opens Comet, but the file is not selected.** The cause was another one than thought here; see "How 0.8.9 is built". What stood out at first: both scripts call `SHOpenFolderAndSelectItems` only with the file itself and a count of 0. The person used Edge. Chromium, on which it is built (`chrome/browser/platform_util_win.cc`), gives the folder, a count of 1 and the
  whole ID list of the file, from the desktop on; if Windows answers "file not found", it only opens the folder with `ShellExecute`. Then `SelectItem` may be given a whole list instead of the last part, and `file_in` puts the folder in front of it a second time. First show it on GitHub's Windows: folder and 1 file with a whole list, with only the last part,
  and several files; each with a new window, an open one, and with the process beside the clock. Then repair it. Also try a file that is only a moment old, and one that has another name shortly before, as downloads do: if it is not in the list yet, select
  it when it comes, within a few seconds, unless the person did something meanwhile.

How 0.8.9 is built:

- **Folders:** `icon_of` says "our folder" for all of them, and one with settings of its own is asked for in the background. `of_folder` in `icons.rs` answers only if the icon has another number in the list of Windows than a plain folder, and also other pixels, because
  some folders name the usual icon as their own. Until the answer is there, and without one, it is our folder with its pictures.
- **Icons:** `small_icon` in `grid.rs` is 0.79 of the size, for everything that is neither a thumbnail nor our folder, drives too. `empty_below` finds the lowest row that can be seen, without faint shadows. Windows is asked for just that size. The area for clicks and the mark of shortcuts follow.
- **Counting:** `Queue` in `weigh.rs` decides what is counted and in which order, with tests. What the preview was about goes on, what only the mouse was on rests for up to 3 minutes. At most 8 wait; those that rest go first, then the oldest. Without a preview pane everything rests.
- **Ctrl+Z:** `What` in `works.rs` is a step with files or a change of how things look. Both have numbers from the same count, and the latest goes first. `Change` in `choices.rs` holds only the folders that were changed, not all settings. Pulling the slider once is one step, and so are changes of the
  size within a second. What is chosen for the folders inside, or for all, joins the change of the outer folder's size if that was the step before. A view for the folders inside does not take the outer folder along, as before. Each has a new number, so anything new still ends what can be done again.
- **"Show in folder":** the cause, shown on GitHub's Windows with Edge and Chrome 159 themselves (`scripts/shown.ps1`, `[look shown]`): inside of Windows, Downloads, Documents, the desktop and the like have two names, "the Downloads folder" and the way through the drives. `SHParseDisplayName` gives the first,
  the `ParseDisplayName` of the desktop, which browsers use, the second. Windows waits for a window with the name it was given and does not see that both mean the same. Our window was entered only under the first, so the browser waited for 25 seconds, got "Operation aborted" (0x80004004), and nobody ever asked us to select anything.
  Now the window is entered once for each name (`Entries` in `shown.rs`); most folders have only one. The form of the file did not matter: Windows gives `SelectItem` only the last part, whether it got a whole list or not. All our tests used the first name, and folders with only one. Two real faults beside it: of several files only the
  first was selected, and a file that is not in the list yet was not waited for. Both work now, the latter for 4 seconds and only until the person does something. Programs that list the windows with folders see such a window twice.
- **100 lines** cost at most about 1.2 MB with 64 kept folders, if each has 100 seen and 100 hidden things (about 100 bytes for each). Reckoned, not measured; most folders have far fewer.
  The preview of a folder scrolls as a whole. The keys have one more stop there, the button.
- **The person's own folder** (`C:\Users\<name>`) also has two names, and what lies in it is written differently in each: the last part of one does not fit the other. So `file_in` tries it with every name and takes what lies in the folder on screen. Found by the test of the full run.
- **A minimised window** has no room for a preview, and that is how counting knows that it should rest. For Home, which has no preview either, only that it is Home must not count (`sync_weights`).
- **Measured on GitHub** (commit 9345ab7, run 52600613537, all jobs green), against 0.8.8 by turns, middle of 8: start with 50000 files 183 and 185 ms, a normal start 40 or 41 ms in both, drawing a frame 1.7 ms in both, memory in the grid 16.4 MB in both.
  The list needs 1.6 to 2 MB more in folders, and one more frame there is slow to draw, once. **The cause is the size of the icons in the grid**, 38 instead of 48 pixels: commit 1d8d223, which differs from 0.8.9 only in that, needs 18.2 MB where 0.8.9 needs 19.8
  and 0.8.10 needs 19.9 (13.5 against 15.5 with four tabs, 18.5 against 20.1 and 20.3), and has the one slow frame less. Probably what draws there prepares one more way of scaling for it; that step itself was not looked at. It does not grow with the number of files, and nothing changed on a normal start. It stays,
  because the size was chosen by the person. While counting C:\Windows 344 ms of processor time per second, minimised 0, afterwards 0.
- **Once, Esc did not close the question** whether to delete copies permanently (run 52591779855). Nothing was deleted, and Enter on "Cancel" closed it. The code is that of 0.8.8, and it happened in none of the runs before and after. The cause is not known; the test now writes down which window had the keys.

**After the trial of 0.8.10, in 0.8.11.** What the person wrote on 30 December 2026, with what four recordings of theirs show (75 Hz, 12 processors, Comet and Glint side by side). Everything not named here worked.

1. **Glint's movement (kind: usual) and Glint's loading are the default.** Comet's stay as options. Whoever chose something keeps it; whoever never chose gets the new default.
2. **The grey tile also with Glint's loading.** The person finds Glint's way faster but likes our grey tile better than the icons of the programs, which fill the page in white until the pictures come. So Glint's order and numbers, and our tile in place of the icon. If a picture cannot be made, the icon comes, as now.
3. **Glint's loading is about twice as fast on this PC,** the other way round than on GitHub (about 110 new small photos a second against 55, counted in the recordings; other sizes of pictures, so only roughly). Find out why, since Comet's stays as an option: it makes 8 at once and 4 while moving, Glint's 6 always, on 6 real cores. While scrolling Comet's shows whole pages without a picture.
4. **What is highlighted is what can be dragged.** Now a press beside the name, but inside the highlighted tile, begins a selection frame (`on_contents` in `render.rs`, used in `choose.rs`). In the grid the highlighted area becomes only as high as the picture and the lines of the name really there, as wide as now, and a press anywhere in it selects and drags. A frame begins outside of it. The same area for the mouse on it, the selection, the click, the drag and what a frame touches. In the list a row that is selected can be dragged everywhere; one that is not, by its picture and name, and beside them a frame begins, since there is no other room for it.
5. **Between grid and list.** In Glint only the pictures fly; the names and columns stand in their places at once and the old view fades. Ours flies whole rows, so to the list the names are drawn much too large and over each other at first. The names of tiles come with their tile, as in Glint.
6. **With groups** this and folding is not as smooth as without. Compare with Glint's and measure the missed refreshes with groups.
7. **Files that come and go.** In the list a new folder just appears and a deleted one just disappears. To look at first: `rows_before` gives up while a name is being written, which is always so after "New folder", while anything else moves, such as the menu that fades or the message that comes, and with groups. All of these are the usual case. In Glint the tiles of the grid glide too: along their row, and what leaves a row at one end comes in at the other end of the next. Ours should do both.
8. **Menus are too wide:** 370 pixels at 100 %. The widest text and the widest key are added up although they are in different rows (`menu_widths`). Each row by itself counts: its text, the least gap, its key. Then a limit; a longer name ends in "…". Compare with the model. The submenu "New" is as bad.
9. **"Show in folder" after a new Windows Explorer** still opened a window of its own on the person's PC. They want to leave it like that. Only write down that it is so.

The row of tags in the menu of the model waits for the tags themselves. They stay after 1.0: the person decided this on 30 December 2026.

**How the nine points were built.** *1:* the words in the settings file are new (`comet`, `own`). Every version until 0.8.10 wrote `movement yes` and `loading comet` for whoever never chose, so nobody can tell those from a choice; both now mean Glint's. *4:* `Grid::fitted` gives the height, `on_marked` in `choose.rs` asks for it.
*6:* folding drew every file again for each frame. With Glint's movement it now moves one picture of before and one of after, as the other movements do; the headings are drawn live, so the arrow turns, and the heading of the next group covers the files. The measurement of movements has "a group" and "list and grid with groups" now.
On GitHub a picture of folding takes 0.92 ms instead of 1.20, but in two runs 36 of 336 and 39 of 339 refreshes were missed, as with Comet's (25 to 36): there it is not smoother. Between list and grid it was 18 and 38 with groups, 23 and 36 without, so groups themselves cost nothing there. Whether folding is smooth on a PC with a graphics card, only the person can tell.
*7:* the cause was another one than guessed. After every change that the program itself makes, it reads the folder again from the beginning instead of taking the change in, and that ended the movement before its first picture, or never began one. The tests had changed files only from outside. `scripts/files-menu.ps1` now does it as a person does: menu and keys, grid and list, with and without groups.
It moves with groups too; only while a view already flies between grid and list does a new file just appear. *8:* 200 to 320 wide. Since the commit after 0.8.11, not yet built on Windows, the limit counts only for names of other programs, files and tabs, and grows with the text (`room_for` in `popup.rs`): with the largest text in Italian our own "Copia come percorso" had reached it. *9:* seen on the person's PC on 30 December 2026 with 0.8.10: after Windows Explorer has started again, "Show in folder" can still open a window of its own. They want it left like that.
*3:* only half explained. While scrolling Comet's made at most 4 at a time and Glint's 6 on 12 processors; that limit is now half of the processors, so 6 there (at most 8, and as before with up to 9 processors). Why Glint's is faster while the page stands still, with 6 against 8 makers, was not found: GitHub's machines have 4 processors and show the opposite: 757 and 934 ms with Glint's in two runs, 684 and 843 with Comet's, until the first screen of new photos is there in 0.8.11.
The box with figures (F12) on the person's PC tells the time until all pictures were there, for both.

**The trial of 0.8.13.** The person tried it on 31 December 2026; all twelve steps work. On their PC (build 26300) Win+E opens Windows Explorer although the entry is right, and with "Catch Win+E while waiting beside the clock" it opens Comet: with a window open, with none, and after a restart of the PC. Typing and other keys are as before, and no antivirus or game has complained so far. Removing and installing again work, and everything is back afterwards. Nothing to repair came out of it.

**For 0.8.14.** Begun while the person tries 0.8.13. What the trial shows goes in as well, before it is delivered.

1. **A box to select several files without Ctrl.** Asked for by the person on 31 December 2026, "like it happens on windows explorer", but in the design of Comet. Under the mouse a file shows an empty box at the top left of its tile; in the list it stands before the icon. A click on it adds the file to what is selected or takes it out, and leaves everything else selected. Selected files show the box with a tick, also without the mouse. A click anywhere else on the file does what it does now.
   - *Look, shown to the person as a picture, who said that it looks right (31 December 2026):* 18 by 18 with corners of 5. Empty: the ground at 90 %, a line of 1.5 in the text colour at 70 %, so that it can be seen on any picture. Ticked: the accent with a tick in the colour of text on it; grey in the pane that is not active. In the list there is room for it before every icon, so that nothing moves under the mouse.
   - *Behaviour:* two quick clicks on it are two clicks and open nothing. Dragging does not begin on it. With Shift it selects up to there. No details card while the mouse is on it. In tiles too small for it, it gets smaller and never covers the name. It is there at once, without fading.
   - *Switch* "Boxes for selecting" in the settings, page "Mouse and preview", on to begin with. Off, the room in the list goes as well.
   - *Tests:* selecting with it and then with Ctrl, Shift and the frame; both panes; 100 and 125 %; the time of a frame with many selected files.
2. **The Recycle Bin in the sidebar.** Asked for by the person on 31 December 2026. Below the usual folders, after Videos, so that it is in sight without scrolling; it can be moved like them. Its icon shows whether there is something in it, in both looks of the sidebar icons.
   - *Dropping files on it* deletes them like the key Del, with the same questions and the same undo. The words at the mouse say so.
   - *Its right-click menu:* open, and empty it, which asks first and says how many things of which size go for good. Emptying is a line in `src/win/files.rs` like every other change to files. Undo steps that lead to the Recycle Bin then say that nothing is left there.
   - *A click opens the window of Windows* (decided by the person on 31 December 2026). Since then moved forward: our own page comes in 0.8.16, see below.
   - The icon follows what other programs do, without looking again and again.
3. **Windows that open from Comet are dark when Comet is.** The person on 31 December 2026: "Right now one of those opens it uses the light ones". Three kinds, each to be solved in its own way:
   - *Our own questions* (`MessageBoxW` in `works.rs`, `in_place.rs` and `mod.rs`): Windows draws them light whatever is set. They become a small window of our own in the look of Comet, like the settings, with the same words, keys (Enter, Esc, Tab) and the safe answer first. Only the message that Comet cannot start stays with Windows.
   - *Questions and progress of Windows* while copying, moving and deleting (`IFileOperation`): newer builds have dark ones, switched on step by step by Microsoft. Our process never says that it wants them; only the one for menus does (`maker.rs`, by the number of a function in `uxtheme.dll`). Do the same in every process that shows windows, following the theme of Comet and not only that of Windows. To be tried on Windows, with pictures before and after: whether the questions, the progress and Properties then come dark. If the function is missing, they stay light.
   - *Not ours to change:* the question for the permission of an administrator, and the window of the Recycle Bin, which belongs to Windows Explorer and follows the colour set in Windows.
   - The boxes of the installer: look whether the same helps. If not, they stay as they are for now, and we say so.
4. **The two small points from the review of 0.8.13:** an E let go of unseen (done in 604629c), and the words below "Use as the main file explorer", once the person has said yes to them (shown to them on 31 December 2026, nothing against it; built in).

*How it was built.* *1:* the cards on Home have no boxes, the drives in "This PC" do. *2:* the program is told of changes in the Recycle Bin by Windows (`bin.rs`), and looks on its own only when that is not to be had, each time the window comes to the front. Right before emptying it looks again: if the number or the size is not what the question said, nothing is deleted. Files from other programs dropped on it go into it only if that program lets them be moved. What lies in a Recycle Bin already cannot be deleted into it.
*3, tried on Windows build 26100.34034 on 31 December 2026 (commit bae4003, `[look dark]`), brightness from 0 to 100:* only the menu of Windows comes dark (17), now by the theme of Comet, also when Windows is light, and light (98) when Comet is light. The question about a name that is taken, comparing, a file in use, the progress (each 100), Properties (98) and the box of the installer (100) stay light, whether Comet asks for dark ones or not. Comet goes on asking, because newer builds may have them: on the person's PC (build 26300) the box of Windows Explorer for a name that is taken is dark. What decides about it is not written down anywhere. So Comet does what Windows Explorer is known to do: it asks before its first window is made, asks for "allowed" where Windows is dark too, marks each window, and names Windows 10 and 11 in its manifest. Whether ours come dark there is to be seen in the trial. *Measured (4b84604), 50,000 files:* a frame takes 2.33 ms with everything selected and 1.60 with nothing, in the list 2.05 and 1.50; selecting all takes 0.2 ms. The questions of our own are in `question.rs`; Cancel is chosen at first in all of them, which is new for the one of the page "Windows".

**The trial of 0.8.14.** The person tried it on 31 December 2026; everything works: boxes in grid and list, whose look they like, the Recycle Bin with dropping, Ctrl+Z and emptying the real one, our own questions, and the new words. Nothing feels slower. For the windows of Windows for a name that is taken and for progress they wrote "Works" where the question was dark or light, which most likely means dark on their build 26300, unlike build 26100. "Properties" is light there, in Windows Explorer too, so nothing can be done about it.

**For 0.8.15: columns of one's choice.** The person on 31 December 2026, with pictures of Windows Explorer and Glint: a right click on the title of a column does nothing in Comet, and "Order by" and "Group by" offer less than Windows Explorer, which goes by what is in the folder. Begun when 0.8.14 is done.

*Added on 31 December 2026, agreed by the person:* the menu of the titles has "Use these columns in all folders" ("Usa queste colonne in tutte le cartelle"). The columns and widths of this folder become the standard, folders with columns of their own keep them, and Ctrl+Z takes it back.

1. **A menu on the titles of the columns:** fit this column, fit all, then the columns with a tick at those that are shown. The name cannot be switched off.
2. **Free to have,** because the listing of the folder says it already: changed (as now), created, type, size.
3. **To be read from each file:** length, dimensions, taken on, artist, album, title, frame rate. Read in the background, in the process with few rights that reads for the preview, first for the rows in sight, and kept in memory for as long as the folder is open. Nothing is read when no such column, order or group is chosen, so a folder opens as fast as now. Files that are only in the cloud are not fetched for it. On the network and on slow drives one at a time.
4. **"Order by" and "Group by"** offer the four of now and "created" everywhere, and those of 3 only when the folder has files they fit: pictures, videos, music. To sort by one of them all files have to be read; until then the order stays, a line says how far it is, and it is sorted once. Files without the value come last, both ways.
5. **Not the whole list of Windows** with its hundreds of details; what is missing in daily use can be added one by one.
6. **Each folder remembers its own columns, their widths, order and groups** (decided by the person on 31 December 2026), as in Windows Explorer and Glint. Only a folder in which one of them was changed is remembered; all others have the standard view, which begins as what the pane has now. Grid or list and the size of the icons stay as they are, with the pane. "Use the standard view" in the menu of the titles and of an empty place forgets the folder; the settings say how many are remembered and can forget all of them. The settings file keeps the last 1,000 of them. A renamed or moved folder begins anew, unless Comet itself did it. Results of a search have their own, as now.
7. *Measure:* opening a folder with 10,000 files and scrolling with and without such columns, and the memory for the values.

*How it was built.* `details.rs` keeps what files say, in 64 bytes for each file that was read and every text once; `win/gathering.rs` asks a helper of its own (`for-columns`, seen in the list of processes) for up to 16 files at a time, three of which it reads at once. It ends after 15 seconds without work, and before Comet or Windows changes files. If it hangs for 5 seconds or crashes, the files it had are tried one by one, and the one that does it again counts as saying nothing.
"Date taken" is the time as the camera wrote it. Windows moves it by the time zone of the PC. Results of a search begin with the columns and order of their folder, but never with an order that would have all files read; a click on the title does that. What is changed there is not kept.
"Use these columns in all folders" (asked for by the person on 31 December 2026): the columns and widths of the open folder become the standard, the folder itself follows that from then on, folders with their own keep them, and undo puts both back.
On This PC only name, type, size and date can be chosen. A column that was chosen but has no room says so in the menu. Without a choice the columns still come and go with the width of the window.

*Measured on GitHub's machine, twice, with 10,000 photos in the list, without such columns, with dimensions and date taken, and in order by date taken:* first picture after 34 to 36 ms in all cases, reading the folder 8 to 9 ms, a frame 1.7, 1.7 and 2.5 ms, memory 19 to 20, 20.5 and 21 to 22 MB. Scrolling through them read 174 files. The order reads all 10,000 in 12 seconds, and what they say takes 0.89 MB.
*Found by the first full run:* with one row more, the menu of an empty place reached over the title in a small window, and Windows took clicks there for clicks on the title.
*Second full run (97f3a81), on a slower machine:* the same picture, first picture 42 to 44 ms in all cases, a frame 1.9 to 2.1, 2.1 and 3.4 ms. Against 0.8.14 in the same run nothing differs by more than chance; memory with 50,000 files is about 0.3 MB higher. All jobs passed but the one of the module that changes files, where the test of a copy that is stopped had stopped it before Windows had copied anything. The program said "Nothing was done", which was right; the test had taken for granted that something is there. It now checks this case too and tries again, stopping later.

**For 0.8.16: the Recycle Bin as a page of Comet.** Moved here from after 1.0 by the person on 31 December 2026: until now a click in the sidebar opens the window of Windows, while Glint shows it itself. Begun when 0.8.15 is done.

1. **A place like a folder,** in a tab or a pane, with the deleted files of all drives together, under the names they had. A click on "Recycle Bin" in the sidebar opens it here; its right-click menu can still open the window of Windows. Back, forward, tabs and the last session know it.
2. **What Windows notes about each file** (`$I` beside `$R`: name, folder, time, size) is read by us and only read. Only the person's own part of each drive's bin. A note that is missing or broken must not stop the rest: such a file is shown under the name it has there, and without a known place it cannot be restored here. Look at Glint's `recycle.rs` (MIT, credit).
3. **Columns:** name, where it was, deleted on, size, type. The latest first. Order, groups, boxes, grid and list, and search by name as everywhere; the columns build on those of 0.8.15.
4. **Thumbnails, preview and the details card** work, with the name and type the file had, through the same helpers with few rights as elsewhere. Folders in it can be looked at in the preview only.
5. **Restore** ("Ripristina"): the button, the right-click menu, and Enter or a double click do not open a file, but say that it has to be restored first. Each goes back to where it was; a missing folder is made again; a name that is taken is asked about, and nothing is overwritten without that. Ctrl+Z takes it back into the bin. Dragging or cutting out of it to another folder restores to there.
6. **Delete permanently** for chosen files, and **empty** as in 0.8.14: both always ask, with number and size, Cancel chosen at first, and check that nothing changed before they do it. No undo, and it says so. The key Del here means this, with the same question.
7. *Not here:* opening, renaming, new files, pasting, and the menu entries of other programs.
8. *Safety:* all changes are lines in `src/win/files.rs` and go through Windows (`IFileOperation`, `SHEmptyRecycleBinW`); no file in a bin is changed by hand. Tests only with the bin of the small drive (`FILE_EXPLORER_TEST_BIN`).
9. *Measure:* opening it with 10,000 deleted files, and that starting Comet and the memory stay as they are when the page is not open.

How it is being built, since 31 December 2026. `src/bin.rs` reads a note and knows the paths (adapted from Glint's `recycle.rs`, MIT, credit there); `src/win/bin.rs` reads the person's part of every fixed drive with four threads, and when something changes only what is new. The page is `Location::Bin`: each item has its old name and folder, while its path is the real one. A note without its file is what Windows leaves after restoring; it is left out and not cleaned up, and Windows does not count it either (`SHQueryRecycleBinW`, seen on build 26100).
*Changing:* `Task::Restore` and `Task::Purge` in `files.rs`. Every other task refuses paths in a bin, as what is changed and as where to, also through a link (`leaves_bin_alone`). Before both, every file is looked at again by its number, and the notes are read again. Of several with the same name the one deleted last gets it, and the others a number. A folder comes before what was deleted out of it earlier. When a name is taken, Comet asks itself whether the file may come back beside the other one, with a number, and replaces nothing: the question of Windows names the file `$R5ELP5L.txt` and has "Replace" chosen at first (seen on build 26100). Something with a link in it does not go to another drive, as with moving.
*Agreed with the hub:* nothing can be dragged out of it to other programs, since they would get the `$R…` names; after undoing a restore, "deleted on" is the time of the undoing.
*In a narrow list* the names come first: "Where it was" gets narrower, then type and size are left out.
*Measured on GitHub's machines on 1 January 2027:* starting with the page open and 10,000 deleted files in it, in three runs: first picture after 201 to 335 ms, of which 165 to 303 ms for reading all notes; a frame 1.5 to 1.9 ms; 16 MB of memory. The notes had just been written there, so on a PC that reads them from the disk for the first time it takes longer. With the page closed, compared by turns with 0.8.15 (commit 81d9025, run 53076366333): start, drawing and memory are the same (186 and 184 ms against 185 and 183; 15.9 and 16 MB for both).

**The trial of 0.8.16, and 0.8.17.** Tried by the person on 1 January 2027 with their real Recycle Bin: it opens fast, and looking, restoring, deleting for good, searching and the window of Windows all work. Nothing feels slower. Whether a folder comes back with its file was not answered. For 0.8.17 they asked for small changes, with only the tests that these need:

1. "Where it was" is called as in Windows Explorer: "Original location", "Percorso originale", everywhere it is a title or a label.
2. The icons in the sidebar are a little bigger: the drawings of places and drives get 20 instead of 16, and the plain folder grows less, so that all look equally large. Rows and text stay where they are.
3. A tab, and the title of a pane, show the same icon as the sidebar when they are in one of its usual folders, as "Icons of places" says for tabs already. Their size there stays.
4. Seen in the picture of the person: the tab of the Recycle Bin showed it empty while the sidebar showed it full. Both show the same.

How it was built: `Size::Side` in `chrome.rs` is 20. The drawings fill 16 of these 20. A plain folder fills more of its box, so `SIDE_FOLDER` is 18, of which 16.5 can be seen; folders among the favourites were 20 and have the same 18 now. `usual` and `bin_icon` in `sidebar.rs` say what the sidebar, the tabs and the titles of panes show; a usual folder is known by its path. `try-bin.ps1` takes pictures in all three styles, dark and light, at 100 and 125 %.

**For 0.8.18: seven small additions.** From a comparison with Glint 1.2.0, agreed by the person on 1 January 2027. Begun when 0.8.17 is done. None may make the start, the memory or drawing measurably worse; compared with 0.8.17.

1. **A folder is read ahead.** The folder the mouse rests on for 60 ms, at once with the first click on it, and the one the arrow keys stop on. Opening it uses that listing if it is under 2 seconds old and the folder's own date is the same; otherwise it is read as now. At most 8 folders and 10,000 items are kept, and nothing is kept once the window is in the background. Only folders on drives of this PC: never the network, a folder that is only online, or the bin. Only names are read, never what is in the files. (Glint: `nav/prefetch.rs`.)
   - *How it is built:* most of it was there since 0.8.4, for the mouse (`win/ahead.rs`). New are the first click, the arrow keys, several folders (`cache::spare`) and that nothing is kept in the background. Instead of comparing the folder's date, which would
     be a call to the disk on the window's thread, the folder is read once more when it is opened, as since 0.8.4, and only what differs changes. The folder read last is kept even if it alone has more than 10,000 items, as before.
2. **More under "New".** "New folder" stays first, then "Text document", then what the programs on the PC have registered for new files, in the "New" button and in the right-click menu on an empty place. Only empty files, templates and fixed contents; entries that start a program are left out. The list is read when the menu is first opened, never at the start. The name is open for typing at once, as with a new folder. (Glint: `newmenu.rs`.)
   - *How it is built:* `templates.rs` decides what is offered, `win/templates.rs` reads what is registered (`ShellNew`) beside the window, when the menu is opened and the last time is more than 3 seconds ago. So a program that was installed meanwhile is there at once. "New" in the right-click menu had the
     entries of Windows before, without an open name and without undoing; now both menus are the same. The file is written by `write_new` in `files.rs`: only under a name that is free, and by its handle it goes away again if it could not be finished. In a folder that only an administrator may change
     a new file is refused with the words of Windows, while a new folder can be made there after the question of Windows.
3. **Put in a new folder,** F7 and in the right-click menu. A new folder beside the selected items, with all of them in it, named after what their names have in common, else "New folder", and the name open for typing. One Ctrl+Z undoes all of it. Not on the results of a search, on Home or in the bin.
   - *How it is built:* `enclose.rs` finds the name: the beginning that all have, without halves of words or numbers ("IMG_2024" and "IMG_2031" give "IMG"). `enclose` in `files.rs` makes the folder and moves the files with what moves them everywhere else. The first name that is typed joins the
     same step (`Step::takes_name`). Undoing takes the folder away only if nothing else is in it by then.
4. **Paste a picture or a text as a file.** Only when there are no files on the clipboard. A picture becomes a PNG, a text a UTF-8 `.txt`, with the date and time in the name, which is open for typing. Never replaces anything. Ctrl+V in a text field stays as it is. "Paste" is grey only if there is nothing of the three.
   - *How it is built:* `thing` in `clipboard.rs`, on the worker that pastes. A PNG that a program has put there is taken as it is; any other picture is fetched from Windows and written by `png.rs`, without transparency. A text comes before a picture, because spreadsheets add a picture to the cells that are copied. Files without a path,
     such as from an archive in Windows Explorer, count as files and are not pasted, as before.
5. **Suggestions for the path.** While a path is typed, the folders that begin so, in a list below it; arrows choose, Tab takes one over, Enter goes there, Esc closes the list first. Read beside the window, so that a slow drive never holds up typing. Nothing of a network PC is asked for before its share is typed out.
   - *How it is built:* `suggest.rs` decides what belongs in the list, `win/suggesting.rs` reads and shows it. A folder is read once while a path is typed, only its folders, at most 10,000, each on a thread of its own, so one that does not answer holds up nothing else. All are thrown away when the path is done.
     Hidden folders are only suggested while hidden files are shown. Nothing is suggested while the caret is not at the end, and not for the path that is there at first; Down opens the list then. Down and Up go past the ends to what was typed. 8 rows can be seen at once.
6. **Scrolling with the middle button.** Pressed on an empty place or a file and moved, the view scrolls towards the mouse, faster the farther away. Let go without moving, it stays on until the next click, Esc or the wheel. On a folder a click still opens it in a new tab, and on a tab it still closes it. (Glint: `autoscroll.rs`.)
   - *How it is built:* `autoscroll.rs` knows how fast and what letting go means, `win/autoscroll.rs` sees every message first while it is on. How fast comes from Glint: still within 12, then slowly faster up to 8,000 in a second. It uses the same loop as the wheel, and draws nothing while it stands still or is at the end.
     A view with nothing to scroll does not begin. The click that ends it does nothing else, also as a double click. In the preview there is none.
7. **Unblock.** In the right-click menu, only for files with the mark of the internet, with their number if there are several. It takes off only that mark (`Zone.Identifier`), and Ctrl+Z puts it back. Whether a file has the mark is looked up while the menu opens, without making the menu wait. The preview of a file that Windows does not show because of it is not changed.
   - *How it is built:* `win/unblock.rs` looks at the files on a thread of its own, which ends with the menu, and the row comes when it has something. `mark.rs` knows which marks count: zone 3, the internet, and 4, places that are not trusted. `take_mark` and `put_mark` in `files.rs` open only that part of
     a file, compare the number of the file, and leave its date as it was. The mark is kept as it was for Ctrl+Z, with the address in it. A read-only file keeps its mark, and Comet says so. It is a second exception to "only by asking Windows to", with its own lines in `tests/safety.rs`.

**Also in 0.8.18: six repairs, done before the seven additions.** Agreed by the person on 1 January 2027, after the issues of Glint were compared with our code. B to F were found by reading, not seen on a PC, so each is first shown with a check that fails.

A. **The Recycle Bin on the desktop opens in Comet.** Found by the person: a double click on its icon opens Windows Explorer. Our entries are only for folders and drives (`KINDS` in `in_place.rs`). Glint leaves the bin to Windows Explorer as well, so there is nothing to look up.
   - *First find out on real Windows 11* whether an entry for this person only, below `Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell`, is used for the icon, and by which verb. If it is not, nothing else is tried (no catching of clicks on the desktop); tell the hub.
   - *A row of its own* on the page Windows, which "Use as the main file explorer" turns on too. Whoever had that on before the update has to be told that this row is new. What was there before is noted and put back, as with the others, also when Comet is removed. "Empty Recycle Bin" and the other entries in the menu of the icon, and the icon itself, full or empty, must stay as they are.
   - *Programs that do harm use this same place to be started,* so a virus scanner may object. Look whether Defender does on GitHub's machine, with the switch on. If so, it stays off and the hub asks the person.
   - *No going round in circles:* "Open in Windows Explorer" on our page, and everything else that leaves the bin to Windows, must get the real window while the entry is there.
   - *Tried on Windows build 26100 on 1 January 2027 (`[look bin]`, commit 0caeff6):* it works for this person alone. A double click, Enter and everything that asks for the usual verb follow the entry, either with a verb of our own that is made the usual one, or with "open". With our own, "Open" of Windows stays in the menu and leads to Windows Explorer; with "open" it is ours too. `explorer.exe shell:RecycleBinFolder`, by which Comet leaves the bin to Windows, gets the real window in every case. "Empty Recycle Bin", the rest of the menu and the icon of the empty bin stay; the full one was not looked at. Taken out, all is as before. Defender, switched on and with nothing left out, said nothing about Comet or the entry, also after a quick scan (it found `provjobd.exe`, a file of GitHub's machine). Other virus scanners and the newer build of the person were not tried. So: a verb of our own, as for folders.
   - *How it is built:* `Switch::Bin`. A verb of our own below that CLSID is made the usual one and starts Comet with `--bin`, which opens only that page and leaves the tabs of the last time alone. "Open" of Windows is not touched, and our page
     starts `explorer.exe` itself, so neither comes back to us. The page Windows says under the main switch when only this one is missing (`Switches::lacks_bin`).
B. **Folders that other programs open with the verb "open",** as WinRAR seems to after extracting, still go to Windows Explorer. A switch of its own below "Open folders with this program", off at first, and not turned on by the main one. The same rule against circles. (Glint: commit 81c97592, its issue 182.)
   - *How it is built:* `Switch::Programs` takes "open" and also "explore", which browsers and programs built like them ask for (Glint takes only that one). "explore" stays out of the menu, as the one of Windows does. The trial of 28 December 2026 (b90449c, part B) had shown already
     that `explorer.exe` with a folder gets the real window while "open" is ours, and that Control Panel, This PC and ZIP files are not concerned. Which verb WinRAR uses was not seen.
C. **Dragging out of a window that lies behind another one.** The press on a file brings ours to the front, over the place where the file was to go. Now a window that is behind stays there while the button is held on an item, comes to the front when it is let go, and does not come at all once it is a drag. A press anywhere else brings it to the front at once, as now. (Glint: 2e37fbcb, issue 156.)
   - *How it is built:* Windows asks before the press (`WM_MOUSEACTIVATE`) whether to bring the window forward. Over an item the answer is no and `behind` is noted; what happens then is decided by the press itself, so a frame for selecting brings it
     forward at once. It comes forward outside of `with_app`, or the messages about it would be lost. A finger brings it forward at once as before. Checked by `scripts/files-behind.ps1`, which fails with 0.8.17: there the other program never got the file.
     Esc does not cancel such a drag, because keys go to the program in front; letting go over our own window does nothing.
D. **Names that end in a dot or a space.** Everything is refused for them (`guard::exact`). Renaming is allowed, done with the exact name (`\\?\`), for this one item only, never replacing anything, and with Ctrl+Z. Copying, moving and deleting stay refused, and the message says that renaming helps. (Glint: 7b4d9a12, issue 63.)
   - *How it is built:* `rename_in_full` in `files.rs`, only where nothing but the last name is the trouble (`guard::ends_inexactly`). `IFileOperation` drops the dot, so this is done by `MoveFileExW` without the flag for replacing, the only line of its kind
     (`tests/safety.rs`). Undoing has a step of its own (`Step::Name`) for the same reason. In a folder that only an administrator may change it fails, because this way Windows does not offer to ask one.
E. **Large photos without a thumbnail.** Where a camera saved a smaller picture in the JPEG (Multi-Picture Format), the thumbnail is made from that, and from the first scans if it is progressive. Never where the picture was cut or changed since, or has colours out of the ordinary. Only if it is measurably faster on our own photos. (Glint: 69122ca7, eed37a4c, issue 163.)
   - *Measured on 1 January 2027 on a machine of GitHub* (job 164577079545), 12 copies each that Windows had never seen, 256 pixels, one at a time: with a saved picture 23 → 8 ms (12 megapixels), 42 → 7 (24), 73 → 6 (45); progressive 187 → 10, 373 → 14, 694 → 24. With four at a time the same, a third of it. Photos without such a part lose 0.1 ms.
     Kept for that. For thumbnails of 768 a saved picture was slower with 12 megapixels (11 → 13 ms) and faster from 24 on (20 → 11), so there it is only used from 16 on.
   - *How it is built:* `saved.rs` finds the part, and reads only the first scans of a progressive photo, at an eighth of its size. Windows then makes the small picture of the saved one as of any other. What is made so cannot be put into the store of Windows, because only Windows can do that, so it is made again when it is needed again and is no longer
     among those that Comet keeps in memory. `try-photos.ps1` looks with colours which part was used.
F. **Videos whose sound Windows cannot play,** such as Dolby (AC-3) on new versions of Windows 11, and DTS. The preview says so in words: the picture plays without sound, or the video cannot be played, and why. No decoder of ours and no FFmpeg. (Glint: f51a79ad, issue 165.)
   - *What was found on 1 January 2027 (`[look videos]`, build 26100 of GitHub):* the engine says nothing at all when it leaves the sound out: the same events as with a sound that plays, and it claims to have sound. So the helper looks for itself which codec the sound has (`GetStreamAttribute`) and asks
     Windows for a decoder (`MFTEnumEx`). That names one for Dolby and DTS even where there is none: it only hands the sound on to a receiver. So only what makes plain sound (PCM) counts. Whoever has such a receiver may hear the sound although the preview says it cannot be played.
   - *How it is built:* `Tell::Mute` adds a row "Sound" to the details and crosses out the loudspeaker. Only the codecs in `CODECS` of `messages.rs` are ever said to be missing; of any other one nothing is claimed. For a video that does not play, the file is looked at once more (`streams_in`), and the
     text names HEVC, AV1, VP9 or MPEG-2 instead of "can't show this kind of file".

Named for after 1.0, as options: a double click on an empty place goes up, a slow second click renames, a start folder of one's own, hiding the extensions. Hidden extensions (agreed on 2 January 2027): the full name stays where it would mislead, such as `fattura.pdf.exe`, and for unknown types; renaming always shows all of it.

What writes here (new files, pasted files, the mark) goes into `src/win/files.rs` and the list of `tests/safety.rs`, like everything else. All words in English and Italian.

**For 0.8.21: the rows of the right-click menu, and Alt+Enter.** Agreed by the person on 2 January 2027, after the comparison with Glint 1.3.0. The last planned version before 1.0.0.
1. **Hide rows and put them in another order.** Settings, page "Right-click menu": a list of the rows that our own menu can have, for files, for folders and for the empty place in a folder, each with a switch. Another order by dragging and with Alt+Shift+Up and Down, as in the sidebar. One button brings back how it was, per list.
   - Nothing changes until somebody changes it. Rows are saved by names that stay the same, and a row that a later version adds comes in at its usual place.
   - A row that is only there at times ("Unblock", "Show again", "Eject") says when. A hidden row still works by its key.
   - "Menu of Windows" cannot be hidden, so that nothing ever gets out of reach. The programs of others stay one block that can be moved; which of them are shown is chosen where it is now.
   - Lines between groups go along: no line at the top, at the end, or two in a row. The row of icons at the top stays as it is.
   - Worth a look: Glint's `glint-model/src/menu_rows.rs` and `settings/menu_rows.rs` (1.3.0, MIT, credit when something is taken over).
2. **Alt+Enter opens "Properties"** for what is selected, for the folder itself when nothing is, and for the item in the sidebar when the keyboard is there. Until now it did nothing. The key stands beside the row in the menu and in the README.
3. Whatever comes from the trials of 0.8.17 to 0.8.20.

How 0.8.21 is built:

- **The rows are in `src/rows.rs`,** without Windows: for each of the three menus the usual order with its groups, and what the person made of it. A line comes wherever the group of a row differs from the one before it, so one at the top, at the end or two in a row cannot happen. `popup.rs` only makes a row when it is asked for one, and leaves out what is not for the item.
- **Saved as `menu files open -favourite …`,** a minus for what is switched off, and only for a menu that somebody has changed. A row that a later version adds is put behind the one that is before it in the usual order. A name that is not known is left out, and "Menu of Windows" is there whatever the file says.
- **The page has four lists, chosen at its top:** files, folders, empty place, and programs, which is what the page was until now. "Choose what is shown…" in the menu opens the last one. The menus of tabs, the sidebar, the path and deleted items are not concerned.
- **Dragging** begins after 4 units, a line shows where the row will go, the page moves on near its ends, and Esc or losing the mouse leaves all as it was.
- **Alt+Enter** asks the same process as the menu does, for "Properties" alone, without opening anything of ours. Not for deleted items, on Home and while something is typed.
- *About measuring:* the start with 50,000 files takes either about 105 or about 155 ms on GitHub's machines, in every version since 0.8.17, because it waits at most 60 ms for the folder and reading it just misses that or not. The middle of 8 turns then jumps by chance; look at the single ones ("all of …" in the log). `[look starts <commit> …]` starts several versions 40 times each: 0.8.19, 0.8.20 and 0.8.21 took 164.0, 163.6 and 163.9 ms on average (2 January 2027, commit c2217d5).
- Nothing was taken over from Glint; the copy read here is older than its `menu_rows.rs`.
- Tested by `scripts/files-rows.ps1`, which runs along with dragging, or alone with `[look rows]`.

**For 0.8.20: what keeps a file or folder busy.** From the person's first try of 0.8.19 on 2 January 2027: deleting the unpacked folder "comet-0.8.19" brought "Cartella in uso" of Windows. They asked for a row in the right-click menu that shows what holds an item, for example when this message comes.
1. **Repair: Comet keeps the folder it was started from busy.** Found by reading, not tried yet. A process holds its working folder open, and every process hands its own on. Windows Explorer starts `comet-setup.exe` in the unpacked folder; "Open Comet", the process beside the clock and all helpers and windows started from there keep that folder, so it cannot be deleted, moved or renamed, nor a stick be taken out, until all of Comet is closed. Every process of ours leaves it at the very start for a folder that nobody deletes (the one of Windows, for example), after paths from the command line were made whole against the old one. What we open for the person still gets the folder of the file, as now. Checks: started from a folder, with a window, the clock process and each helper running, the folder can be deleted; a relative path on the command line still opens.
2. **"Who is using it?" in the right-click menu** ("Chi lo sta usando?"), for files and folders, one or several. It lists the programs with icon and name, which file or folder inside is held, and says so when nothing was found or when Windows does not tell about a program with more rights. Never on the window's thread; the menu itself asks nothing when it opens, so it stays as fast.
   - Windows' Restart Manager, which Glint uses (MIT, credit), knows open files but not folders. Our own case above would have shown nothing. To try on real Windows first: whether `FileProcessIdsUsingFileInformation` names those that hold a folder, as a working folder too. If not, say what else there is and what it costs.
   - Per program "Go to its window" and "Close", which only asks it to close as the cross of its window does, so it can still ask about unsaved work. Nothing is ended by force. Windows' own processes and services are only named. Comet naming itself would be a fault of ours.
   - Large folders: with an end, and it says when not everything was looked at.
3. **When an operation fails because something is in use,** our message after it names the program too, with a button to the same list. The window "Cartella in uso" itself is of Windows and stays as it is.
4. **"Hide" and "Show again" in the right-click menu** ("Nascondi", "Non nascondere più"), asked for by the person on 2 January 2027; until now it takes "Proprietà" and its tick "Nascosto".
   - For files and folders, one or several. Only the Hidden mark changes, no other one. A mixed selection gets both rows, each for those it is about.
   - **With a folder among them it asks** (the person, 2 January 2027): "Only the folder" (the usual answer, "Solo la cartella"), "Everything inside too" ("Anche tutto il contenuto") or "Cancel". One question for all chosen folders. None for an empty folder, and when showing again none if nothing inside is hidden.
   - **Everything inside:** on a worker, with progress and a way to stop. Links and junctions are marked themselves but not followed. Items with the System mark are left as they are. What could not be changed is counted and named, the rest goes on. Ctrl+Z changes back exactly those that were changed, so what was hidden before stays hidden; after stopping halfway too.
   - While hidden files are not shown, a hidden item leaves the list at once. A message says so, with "Annulla". Ctrl+Z works for both directions, by number like the other steps.
   - Not for items with the System mark, drives, the usual folders, the Windows and the program folders and the Recycle Bin page. What Windows refuses is said with its reason. OneDrive and network folders as far as they allow it.
   - In `src/win/files.rs`, with its line in `tests/safety.rs`.

How 0.8.20 is built:

- **The cause was the one thought of.** Tried on GitHub's Windows before the repair (`[look busy]`, commit af2d749): with the window or the process beside the clock started in a folder, that folder could not be renamed, and `comet.exe` was named as the one that holds it. Now the first thing every process does is to go to the folder of Windows.
- **What can name who holds a folder:** `FileProcessIdsUsingFileInformation` (`NtQueryInformationFile`, 47), documented by Microsoft for programs of Windows itself. It names those that work in a folder, watch it, hold a file alone or run from it, also with the usual rights and about programs of an administrator. About 1.6 ms for each item, and only for exactly that item. The Restart Manager refuses folders, so nothing of Glint was taken over.
- So the list (`src/win/busy.rs`) asks for everything in a folder, first the folders, then programs, libraries and databases, then the rest, with four threads, for at most 4 seconds and with at most 50,000 items waiting, and says so if that was not all. After something failed, 0.8 seconds are enough, and only who really is in the way counts: who keeps the item from being deleted.
- Other windows of this Comet watch what they show and make way when Windows asks. They are left out, unless one runs from there or keeps the item and nobody else has it.
- "Close" is only offered when it is clear which window it is about: one window, or the one with the name of the file in its title. Parts of a larger program and programs in a terminal lead to the window of the one that started them, without "Close". Services and Windows Explorer are only named. After "Close" it looks again by itself.
- **The question about what is inside** is our usual window with three buttons; "Only the folder" is the one for Enter. When showing again, it looks for hidden items inside for at most 2 seconds and asks anyway if that was not enough.
  Folders with the System mark are left alone with everything in them. The message about how far it is comes after half a second, with "Stop"; Esc does the same. Hiding 20,000 files took 4.6 s at most on a GitHub machine (`[look busy]`, commit 1513722).
- **In `Program Files` nothing can be hidden,** also not with a question as for deleting: there is no good reason for it, and the rule above leaves it out.
- In the results of a search, a hidden item goes from the list, and comes back only with a new search, the same as after deleting and Ctrl+Z.

**For 0.8.19: small files faster.** Agreed by the person on 1 January 2027. Windows' engine takes small files one after the other. Glint does the simple cases itself and reports about ten times the speed; that is their figure, not measured here. **For the first time Comet would change files without that engine, so the order is fixed:**

**Decided by the person on 1 January 2027, after the measurements below:** 0.8.19 only makes faster what is ours, for copying, moving, the Recycle Bin and undoing. (They were told that Windows gets the whole list at once. Built was something simpler: files are looked up faster, and Windows still gets them one by one, since the list itself brought nothing.) Windows still does all of it, so no switch and no change of the safety rules. Copying and moving without Windows' engine (points 2 to 6) comes after 1.0, one file at a time. **The quick way for the Recycle Bin is left out.**

1. **Measure first.** 1,000 and 5,000 small files, copied, moved and deleted: how much of the time is Windows' engine, how much is ours (our undo, our checks), and what a quick way would take. What is ours is made faster in any case. Each quick way is only kept if it is at least three times as fast; the numbers go to the hub before the rest is built.
2. **Three ways, each on its own:** copying between SSDs of this PC, one file at a time (several at a time was the plan until it was measured); moving within a drive by a rename; the Recycle Bin by a rename. The last one writes the bin's own notes and is the riskiest, so it comes last and may be left out. (Glint: `copy_small.rs`, `move_by_rename.rs`, `recycle/by_rename.rs`.)
3. **Only what Windows would do without a question and with the same result.** Everything else goes to Windows as before: a name that is there already, links, files that are only online, encrypted or system files, places that need an administrator, drives other than NTFS or ReFS, USB and network, paths of 260 characters and more, more than 5,000 items or 256 MB, and whatever is not done after 5 seconds.
4. **Nothing is ever replaced, and nothing is deleted except a copy just made that did not become whole.** The original stays until Windows or the rename has it in its new place. Ctrl+Z, Ctrl+Y and restoring from the bin, in Comet and in Windows Explorer, work as with Windows' engine. So do dates, attributes, further streams and permissions.
5. **A switch** on the page "Files" of the settings, on at first, with which everything goes through Windows again.
6. **All file tests run both ways,** with new ones for a drive that fills up, a file in use, a program that changes files meanwhile, and Comet being ended halfway. The sentence "All of it is done by Windows itself" in the README and the rules in `CLAUDE.md` are changed in the same commit.

Measured on 1 January 2027 (`[look small]`, commits 0dcc276 and 0ceb36c, a GitHub machine with 4 processors; files of 1 to 32 KB, one by one in a usual folder; nothing of the quick ways is in the program). Seconds, middle of 3 rounds with 1,000 files and the slower of 2 with 5,000. "One list" is still Windows' engine, but gets all files at once.

| | 1,000: now | one list | quick, 1 at a time | 5,000: now | one list | quick, 1 at a time |
|---|---|---|---|---|---|---|
| Copy | 3.6 | 2.0 | 0.4 | 15.8 | 10.0 | 2.8 |
| Move on the same drive | 2.8 | 1.9 | 0.4 | 15.1 | 8.3 | 2.4 |
| Recycle Bin | 4.2 | 2.8 | 0.7, imitated | 30.5 | 24.5 | 3.3, imitated |
| Ctrl+Z of a move | 4.2 | not tried | | 20.5 | not tried | |
| Ctrl+Z of the bin | 4.9 | not tried | | 27.8 | not tried | |

- **What is ours** is mostly looking up each file by its whole path before Windows is told of it: 1.2 ms of about 3.5 ms for each file, and when undoing a move or the bin 2.3 ms, because the target folder is looked up again for each. Looked up within their folder (`ids_of`) it takes 0.03 ms. Our checks and notes for undo take about 0.1 ms. The rest of "checks" in the log, about 0.45 s whatever the number, is `Progress::start` waiting for the window of the operation before, because the test begins the next one at once.
- **Several at a time brings nothing certain:** copying 1,000 files took between 0.3 and 1.2 s with 1, 2, 4 and 8 threads, in no clear order. Moving with 4 threads is ten times *slower* than with one.
- **With the virus scanner looking at every file** (1,000 files): copying 3.5, one list 2.3, quick 0.6; the bin 6.1, one list 6.7, quick 0.6 (imitated). In the bin one list is then not faster.
- **Not measured:** a real PC, files that are not in memory yet, two different drives, and a real quick way for the bin (only a note and a rename into a usual folder were timed).
- **"1 Interrupted Action" while deleting is a question of Windows, and not because of Comet** (found out on 1 January 2027, `[look small question]`, commit b929aae). It says "An unexpected error is keeping you from deleting the file", error 0x80070050, "The file exists", with "Try Again", "Skip" and "Cancel". In the bin Windows gives each file a name of six random characters and stops if that is taken. Windows' engine alone, without anything of ours, asked it twice in 80,000 files, with 45,000 in the bin on average, which is what chance gives (36 to the power of 6 names). "Try Again" went on both times. Deleting 100 files with 1,000 in the bin, it would come about once in 20,000 times.
- **Seen on the way: after undoing a deletion, Windows leaves its note (`$I…`) about every single file in the bin,** 5,000 after undoing 5,000. They are small, we neither show nor touch them, and a file of its own no longer belongs to them. Whether Windows Explorer leaves them too when it undoes, and whether emptying the bin takes them away, was not tried.

**0.8.19 is only the first part, what is ours** (agreed with the hub on 1 January 2027). Everything still goes through Windows, no safety rule changes. Whether the quick ways are built is for the person; the proposal is to leave out the one for the bin before 1.0.
How it was built: `Finder` in `files.rs` looks up each file within its folder (`Near` in `shell.rs`, shared with dragging) and each target folder once in an operation, and then looks, as before, whether Windows means the same path. Where the folder is not a usual one for the shell (the Recycle Bin, very long paths) everything goes the old way. Windows still gets the files one by one: giving it one list made its own part no faster (copying 2.2 and 2.0 s, moving 1.4 and 1.5), so names, questions and the order stay as they were.

Before and after by turns in one run (commit bc86dfe, a slower machine than the one above; seconds, middle of 3 rounds with 1,000 files, one round with 5,000):

| | 1,000: before | now | 5,000: before | now |
|---|---|---|---|---|
| Copy | 7.0 | 4.7 | 35.1 | 20.5 |
| Ctrl+Z of it | 8.3 | 5.4 | 36.4 | 36.8 |
| Move | 6.0 | 3.3 | 27.5 | 15.6 |
| Ctrl+Z of it | 9.1 | 3.4 | 41.2 | 16.9 |
| Recycle Bin | 8.0 | 5.4 | 42.2 | 36.3 |
| Ctrl+Z of it | 8.1 | 3.9 | 40.3 | 22.9 |

Telling Windows fell from 2.7 to 0.14 ms for each file. What Windows needs for the bin varies much, and with 5,000 files it ate up most of the gain there. With the virus scanner on there is no result, because the question above ("1 Interrupted Action") stopped it.

**After the trial of 0.8.12, in 0.8.13.** Tried on 31 December 2026. It works: installing, the boxes at 125 %, moving the entries to the installed copy, deleting in Program Files with the question of Windows, the rows that end with the columns. Scrolling is fine now. 0.8.12 does not become the main version, because removing failed.

1. **Removing did not work.** "Comet non è stato rimosso del tutto: Comet è ancora in esecuzione". Most likely, not proven: the process for the menus of other programs. It has the same path, so `running` counts it, and it goes on without a window on purpose: at least 10 seconds after its last use, and as long as an entry works or a thread of another program's entry is held (`goes_on` in `menu/maker.rs`). This PC has 44 such programs, GitHub's machines have hardly any. **Still only likely:** later the same day removing worked there without any change, which fits a process that had ended in the meantime but proves nothing. To do: tell the processes apart. Windows, the archiver and anything that changes files are waited for. The one beside the clock and the ones for previews and photos can be ended. The one for menus may be in the middle of something an entry began, so ask, and only then end it. The message says what is still running. The same holds for installing over an older version. Test it with a menu process that does not end.
2. **After that, Win+E opened neither Comet nor Windows Explorer. Explained on 31 December 2026, and it was neither Comet nor the removal.** *Nothing opened* because Alt and the Windows key were swapped on a keyboard. *With the right key Windows Explorer opens,* although our entry is right and `--win-e` works by hand; it worked there with an earlier version. The PC has build 26300.10251, with neither `NoWinKeys` nor `DisabledHotkeys`. Users of Directory Opus (resource.dopus.com, topic 59625) and Glint report the same from build 26100 on: Windows starts Explorer directly without reading the key, switched on PC by PC, sometimes right after a restart. Microsoft does not say so, and it is not proven on that PC. Only a keyboard hook helps then. The person's answer on 31 December 2026: "Add it but optional". What was thought before that: The message came after the entries had been given back (`remove_here` does that before `hand_over`), or before; both leave a state that has to work, and it did not. To look at: what is written down as "before" can name a program that is gone by now (the person tried Glint, File Pilot, Files and others, some of which set the same key), and `put_back` then sets it again. Whatever names a program that no longer exists is not put back, but removed, so that Windows' own entry applies. Also Glint notes that builds from 26100 may stop reading the key. Win+E after giving back was never pressed in a test, only the registry was compared: press it after switching off and after removing, also with an entry of a program that is gone.
3. **Nothing is given back before it is certain that the program can go.** `take_away` does it anyway, so the earlier one in `remove_here` can go. A removal that fails leaves everything as it was, and the program that waits beside the clock is back.
4. **"Could not be put in the Start menu". Not found out:** with the next installation it worked. Possibly something named `Comet.lnk` is there already: "Add to Start" of Windows makes one with the name of the program, and the person had copies in Program Files. If it leads to a copy of Comet, or to one that is gone, it becomes ours. The message tells apart "something else is there" and "Windows refused", with the error.
5. **The title "Dimensione" stands at the left of its column,** like the other titles and as in Windows Explorer. The numbers stay at the right.
6. **Why not `C:\Program Files`?** The person asked. Everything for one person goes to `AppData\Local\Programs`, without an administrator, also for each new version. It stays so unless they decide otherwise.

How it was built, since 31 December 2026. *Seen on Windows build 26100 (`[look windows]`, commit 939051c):* an entry for Win+E that names a program that is gone opens nothing at all, neither with a message nor with Windows Explorer; the same for a folder whose usual entry names one. Empty keys and a usual entry that does not exist do no harm.
*1:* `part` in `installer.rs` reads the command line of each process of the program. Windows and archives are waited for, helpers are ended, and for the one for menus it asks after 15 seconds. *2:* `leads_nowhere` in `in_place.rs`: what was there before and names a program that is gone is not put back, and with the command goes the empty `DelegateExecute` beside it. "Gone" only counts for a whole path on a drive that is there. It does not repair what is broken already and was not ours: switching Win+E on and off once does. This was one way to a dead Win+E, but not what happened to the person.
*3:* only `take_away` gives back, after a look whether every file is free; if deleting fails all the same, the switches are set again. *4:* `may_link`; a copy of ours is known by the first line of the settings in it, because a browser is called Comet too. The tests now press Win+E and open a folder and a drive after switching off and after removing, and try it with a process for menus that goes on and with a window that does not answer; Win+E also while the message is there.
**Catching Win+E** (`win/keys.rs`, `win_key.rs`; adapted from Glint's `taken.rs`, MIT, credit there and in `licences/glint.txt`). A switch of its own below "Win+E opens this program", off to begin with; "Use as the main file explorer" does not turn it on, but off. It is grey until Win+E and waiting beside the clock are on, and says so. Only the process that waits does it, on a thread for nothing else, with the highest priority because every key waits for it. It looks at an E with a Windows key and without Ctrl, Alt and Shift; of other keys nothing is kept, and `tests/safety.rs` holds the hook in that one file and lets it neither write nor send. In place of the E it presses a key that no keyboard has: so Start stays shut, and Windows lets our window come to the front. Win+E caught is not noted as "seen to work", which is about the entry. When the page is opened, it asks the process that waits, which looks with a marked key whether Windows still shows it the keys, begins again if not, and says so if that does not help. If another program has got Win+E, it ends at the next start of a window or when the page is opened. *Limits:* not in programs with more rights (administrator), and nothing when Comet does not wait. `[look keys]` runs only these tests. *Measured on GitHub's machine on 31 December 2026 (build 26100, three runs):* a letter takes 0.43 to 0.63 ms with it and 0.34 to 0.53 without, about 0.1 ms more or less; waiting takes 1.45 MB in place of 1.41; Win+E opens a window after 90 to 100 ms. In the full run of 4bc648b 0.42 ms against 0.39. Not tried: build 26300, antivirus programs, games. *Full run of 4bc648b:* all file tests and the usual ones are green, and speed and memory are those of 0.8.11 (first picture 149 ms with 50,000 files, a frame 1.13 ms in place of 1.12, the same memory). *Found on the way and put right:* when another program took over Win+E, the next start of Comet removed that program's empty `DelegateExecute`, and Windows opened its own Explorer.
The page "Windows" says for as long as Win+E was not seen to work what to try, and says so if Windows has the key off (`NoWinKeys`, or `DisabledHotkeys` with an E, which are only read). *Seen on build 26100 (commit 18cd55c):* with either of them Win+E opens nothing, but only after Explorer has started again, while `explorer.exe` alone still follows our entry; taken out, all is as before. `NoWinKeys` for the whole PC (`HKLM`) was not measured, because of a mistake in the script, which is corrected.
So that the next time something is known: when installing, removing or the shortcut fails, `note` in `installer.rs` adds a line to `crashes.txt`, with the step, how long it waited, which of our processes ran and since when, and what Win+E leads to, without paths. `win/store.rs` writes it as it does all others, so no new place writes.

**After the trial of 0.8.11, in 0.8.12 before the installer.** The person tried it on 30 December 2026. All steps worked: dragging, highlight, gliding, grid and list, menus, no white icons. The size of the highlight and of the program icons is right, and moving with groups is better now.

1. **The highlighted row ends where the columns end.** In Windows Explorer the highlight of a row, and what can be dragged, goes from the name to the end of the last column, and follows when a column is made wider or narrower. Ours always goes to the edge of the pane (`tile` in `grid.rs`), also when the name was made narrower. Right of the last column a press begins a selection frame. With automatic widths the name still takes all the room, so there nothing changes.
2. **A folder in `C:\Program Files` could not be deleted.** The person keeps each version of Comet in a folder of its own there and wanted to remove the old one. That is `whole` in `protected()`: nothing in there may be deleted, moved or renamed. Windows Explorer allows it after asking for the rights of an administrator. The message, "belongs to Windows or is one of its usual folders", did not help: the person thought of missing rights. (a) The message tells apart what lies in a folder of Windows or of programs, what is a usual folder, and what contains one, and names that folder. (b) **Decided by the person on 30 December 2026: what lies inside `Program Files` and `Program Files (x86)` can be deleted, moved and renamed after a question.** The question names the item and says that installed programs are better removed in the settings of Windows; the safe answer is the one chosen beforehand. It comes before anything is done, also for cutting and pasting, dragging, and undoing. Windows may then ask for the rights of an administrator; if the person says no there, nothing has changed and Comet says so. Still always refused: the two folders themselves, the folder of Windows with everything in it, drives, and the usual folders. Tests: each of these still refused, also through a link and as part of a selection; inside `Program Files` nothing happens without a yes. Tests only touch a folder that they made there themselves.
3. **Items that need an administrator** were never tried (see "Not tested" of 0.7.0). Windows should ask for the rights by itself. Try what can be tried on GitHub with an account without rights, and give the person a step for the rest.
4. **The way of loading.** Recorded on their PC, in two folders with 2000 small photos, size 100, scrolled from top to bottom with the wheel, about 80 photos a second. With Glint's the pages were full nearly all the time. With Comet's they were mostly grey, with a picture or two in every row or second row, and filled only after the scrolling had stopped. F12, first screen: Glint's first 209 ms, all 622 ms (12 from Windows, 48 made). Comet's first 88 ms, all 8238 ms (110 from Windows, 229 made), but that includes the scrolling, so the two times cannot be compared. The first folder may have been known to Windows in part. **Decided by the person on 30 December 2026: Comet's way of loading goes away, with its row in the settings.** Only Glint's stays, with our grey tile. A line about it in an old settings file is ignored without a message. Comet's movement stays as an option.
5. **Scrolling while pictures load** misses more refreshes with Glint's: 196 of 555, longest 53 ms, against 87 of 424, longest 40 ms, with Comet's, while the screen was being recorded. More pictures come, so more has to be taken over. Look at what the thread of the window does for each picture that arrives, and spread it over the frames if it is that. The person did not complain about it.

How it was built, since 30 December 2026: *1:* `row_end` in `grid.rs`, which `tile` follows, and with it the highlight, dragging, the frame and the star. *2:* `Protected::why` tells `Itself` from `Holds`; `a_folder_in_the_root_of_a_drive` in `files/tests.rs` runs on `C:` and the small drive, only on GitHub.
While reading, a gap was found and closed: something directly in the root of a drive, reached through a link to that drive, was not recognised as protected. The two folders of programs are `programs` in `Protected`: `why` still refuses them themselves, and `asks` says where a yes is needed. `InPrograms::agreed` asks before anything is done and looks afterwards whether everything is still the same; deleting permanently has one question for both.
A no to undoing keeps the step for later. Bringing something back into `Program Files` asks nothing, since it takes nothing away. Not covered: another program that takes files dragged out of our window moves them itself, as before. *3:* `scripts/files-plain.ps1` starts the program as somebody without rights. Nobody can press "Yes" in the question of Windows there, so only "Cancel" and a "No" to that question are tried. With the "No" given by a rule of Windows instead of a person, Windows also says "This program can't run" in a box that Esc does not close. No file changed in any of these cases.
*5:* `arriving.rs` takes over pictures for at most about 2 ms before each frame while the page moves; the others wait for the next frame.
*4:* with Comet's loading went its number of makers, which was lower while the page moved. Thumbnails keep the order of Glint (`next_in_turn`), icons and the pictures in folders the plain one (`next`).

**The installer** (approved by the hub on 30 December 2026, for this person without an administrator). `comet-setup.exe` is the same file as `comet.exe`: by that name it offers to install (`is_setup`), so what is installed is what was tested. No new dependency.

- **Where:** `%LOCALAPPDATA%\Programs\Comet` with `comet.exe` and `licences.txt`, `Comet.lnk` in the Start menu, and the entry in "Installed apps" (`installing.rs`). Something else there by one of these names stops it; a shortcut of somebody else stays, and it says so.
- **Over an older one:** open windows of the installed program are closed as with their button, and a window that is changing files closes only afterwards; after 15 seconds it gives up and says so. The new program is written beside the old one, read again and compared, and takes its place in one step.
- **The page "Windows":** if another copy is named there, the installed one is named from then on, with the same switches, and the box says that the old copy can go. Installing switches nothing on.
- **Removing** (`--remove`, from "Installed apps"): first the entries of the page "Windows" are put back; if that fails, everything stays. A running program cannot delete itself, so a copy in a new folder for temporary files does the rest and stays there until Windows cleans up.
  Order, since 0.8.13: the program first, so that nothing else has gone if it cannot go; then licences, settings if ticked and the shortcut, each even if another fails; the entry in the list last, so that installing again repairs what is left, and it says so. Of the settings only `settings.txt` and `crashes.txt` go. Notes about unfinished archives stay, and so does the file that versions before 0.8.5 had.
- **Tests:** `installer/tests.rs` in folders of its own (failures at every step, links, things of others); `scripts/files-system.ps1` in the real places of GitHub's machines, with files and registry compared before and after.
- **Without a signature** (decided by the person on 30 December 2026). Signing later needs no change in the program, but has to happen before `comet-setup.exe` is copied from `comet.exe`, and changes the file, so sign first and test then.

**Measured for 0.8.12 on GitHub**, without a graphics card (commit e936359, run 52841295049, all jobs green, by turns with 0.8.11, each of them twice). Nothing differs by more than chance: a start with 50000 files 159 and 148 ms against 157 and 160, a normal start 41 and 39 against 40 and 40,
a frame in the grid 1.2 ms in all four, memory there 15.8 MB. New photos in tiles of 72: the first screen is there after 808 ms against 818 and 819, memory at most 32.5 MB against 32.3 and 32.2.
Taking over a picture costs 0.06 ms, and at most 0.9 ms before one frame (3.4 in one of five turns). Refreshes missed while scrolling through new photos: 24 against 26 and 25, so *point 5 brought nothing that can be measured there*. These machines draw without a graphics card, and only the person's PC can tell.

**Glint's movement and pictures, in 0.8.10.** The person wants to feel the difference on their own PC: Glint's animations and its settings for them as an option in ours, and the same for how it loads previews of pictures. They gave the source of Glint 1.1.0
(MIT). Ours stays the default until the person has chosen; then the other one may go again. Numbers from `glint-kit/src/theme/motion.rs`, `stage.rs`, `kit/presence.rs`, `file_list/settle.rs`, `glint-core/src/thumbs.rs`. Whoever takes code from it adds the credit to `licences/glint.txt`.

Page Look: **Movement** Off, Comet, Glint. With Glint also **Kind** Quick (times x 0.5), Usual (1), Slow (1.9), Springy (1.7, goes a little past its place and back). Animations off in Windows still turns everything off. The step into a folder is the same in both already
(6 %, 190 ms, same curve). What differs with Glint:

| What | Comet now | Glint |
|---|---|---|
| Curve for what comes | (.2, .8, .2, 1) | (.16, 1, .3, 1); springy (.3, 1.7, .45, 1) |
| Curve for what moves | the same, (.2, 0, 0, 1) for folders | (.2, 0, 0, 1); springy (.3, 1.45, .4, 1) |
| Another tab | slides in from the side, 280 ms | no sliding: grows by 3.5 % and fades, 170 ms; the same folder in the same view only fades |
| A jump to another place | rises by 12 | grows by 3.5 % and fades, 170 ms |
| Between list and grid | at once, nothing moves | each picture flies from its row to its tile, 340 ms; the old view is gone after a quarter |
| Another size of tiles, grid only | at once | grows about the mouse by the ratio of the pictures, 212 ms, old one gone at half, new one there at 60 % |
| No larger or smaller size left | nothing | gives by 3.5 % and comes back, 240 ms |
| Up to 8 files come or go in the list | jump | rows glide to their places, 170 ms |
| Picture under the mouse, pressed | nothing | 1.04 times as large, 0.97 |
| Menus, card, dialogs | menus, messages and questions fade in over 150 ms, menus and messages moving 4; the card is there at once; all go at once | menus come from 97 % and 35 % solid in 170 ms, dialogs in 240, messages and the card rise by 4 in 110; all go in 90 ms |
| What is selected | at once | fades in, 110 ms, rows only |

Everything is 16 ms on its way in its first frame. What goes is (1 - t)² solid. Nobody waits for any of it, as with ours.

**Loading pictures** Comet, Glint:

| What | Comet now | Glint |
|---|---|---|
| Until the picture is there | quiet grey tile | the icon of the type, the picture fades in over it in 150 ms |
| Order | what is on screen, from the top down: first looked up, all of them, then made. Every new picture of the window replaces what waits (`stages::next`, `Loader::want`) | in the order asked for: what Windows has comes first, then the rest is made, both first come first served |
| Look only | every worker | 2 that never make any, so they are always free, and the makers when nothing is to be made |
| Made at a time | 3/4 of the processors, at most 8 (8 on the person's PC); 4 while scrolling | half of them, 2 to 8 (6 there), the same while scrolling |
| Smaller one that Windows has | not used, except for files that are only online | is shown only when making the right one failed |
| Videos and other files that Windows itself makes | one after the other | by all makers at once, like everything else |
| Size asked for | at least 256 pixels | exactly that of the tile. Not taken over |
| Another size | the old one stands in, scaled, until the new one is there; for 150 ms after the last change none is asked for | the old one stands in, stretched, until the new one is there |
| Ahead | one row above and below, always; one screen in the direction of the last movement when nothing on screen is missing, up to a limit of memory | one screen in the direction of scrolling, behind all others, at most half of the makers |
| First look of a run | nothing special, all workers begin at once | alone, for at most 250 ms, because it loads what all others need; warmed up 1 second after the start |

One thing is not taken over: Glint makes photos inside its own process. With us a damaged file must not end the window, so they stay in the process of their own; the box with figures says how much time that costs, if it can be measured.
Our column was filled in from our code on 29 December 2026. If something of Glint's turns out better without any doubt, tell the hub instead of changing ours.

**How it is built:** `src/glints.rs` has the times, curves and places, with tests; `src/win/moving/glints.rs` says when something begins, `render.rs` draws it from one picture of the old files and one of the new, cut into cells or rows where they go to different places. So a
step costs about as much as with ours, however many files there are. `first.rs`, `filling.rs` and `icons.rs` are the loading. What differs from Glint: it has no groups, so folding them is ours, 280 ms, drawn in Glint's way since 0.8.11; files glide not in results; and submenus are there at once.
The preview comes from 10 pixels beside its place in 170 ms and goes by sliding out in 90 ms, while the files are at their new places at once, as there.

**So that the two can be compared:** both choices work at once, without a restart. The box with figures names which are on, and says for the folder opened last how long it took until the first picture and until all pictures on the screen were there, and how
many came from Windows and how many were made. The automatic comparison measures both choices with the same folders.

**Measured on GitHub**, without a graphics card (commit cecbf3d, run 52650892465, all jobs green). Against 0.8.9 by turns, with everything on Comet, nothing changed: start with 50000 files 177 to 180 ms in both, drawing a frame 1.4 ms in the grid, memory there 15.8 MB.

| Middle of the measurements | Comet | Glint |
|---|---|---|
| New photos, tiles of 72: first screen there after | 807, 819, 793 ms (the first and last are 0.8.9) | 902 ms |
| End pressed: that screen there after | 787, 808, 790 ms | 866 ms |
| The same folder again | 265, 246, 234 ms | 232 ms |
| Memory 3 seconds after leaving it | 27.5 MB | 26.1 MB |
| Moving: refreshes missed, folder | 72 of 302 | 72 of 303 |
| preview | 91 of 391 | 42 of 193 |
| tab | 74 of 374 | 72 of 267 |
| new pictures | 145 of 352 | 89 of 310 |
| between list and grid | does not move | 66 of 366 |

Drawing a frame while something moves takes 1.0 to 1.3 ms in both. So Glint's loading is about a tenth slower there with new photos, and no better in anything but a little memory. That may be different on a PC with 12 processors, where it makes 6 at a time and Comet 8; not measured. Glint gets nothing ready ahead until the page has moved, so the
comparison says "did not make those of the next row" for it and 15000, which is only where it stops waiting.

**When Windows Explorer ends and starts again** (asked by the hub, tried with `[look explorer]` on 30 December 2026): windows, menus, icons, thumbnails and the icon beside the clock go on by themselves. Only the list of windows for "Show in folder" was lost, so other programs got one more window each time
instead of the open one. Since 0.8.10 `shown.rs` enters the window again.

**Folder sizes, in 0.8.8.** Moved forward by the person on 28 December 2026, who missed them against the design. Agreed: a folder is counted only when the mouse rests on it or it is selected, and a large one may take a moment.

- **Where:** the card, the preview of a selected folder and of the open one, and below it the five largest things in it. The bars there stay an option, off by default. The list shows none yet.
- **While it counts:** a small ring and "2.56 GB so far", as the design has it. It stops at once when nobody looks any more, and before a drive is let go.
- **How:** by one worker of low priority, that never holds up thumbnails, scrolling or copying. What was counted is kept for a short while, with a limit. It is thrown away at once when Comet itself changes something there. Changes deep inside by other programs are not noticed: only the open folder is watched, because an open handle on others would keep them from being renamed. So it is counted again when it is looked at after that while, and until then the old number stays, with the ring.
- **What counts** (proposed by the hub, the person may still change it): everything that takes space, hidden files too, because the number would be wrong otherwise. Links to other folders do not count, what is only online counts as nothing and is never fetched. What may not be read is left out, and the number then says "at least".
- **Hidden things are not named** while hidden files are not shown (hub, 29 December 2026). Those directly in the folder are one line together, "Hidden files", with their sum, at its place among the five. What is hidden deeper inside belongs to the folder that it is in.
  Both lists come from the same count, so Ctrl+H changes them at once.
- **A switch in Settings,** on by default. A whole drive is never counted, since Windows knows its space already.

How it is built: `weigh.rs` adds up one folder per step and can stop anywhere, `win/weights.rs` has the worker and what is known. For every picture of the window `sync_weights` says what is looked at, the card first; whatever was not among it was
dropped until 0.8.8. A folder is counted after 0.25 seconds of rest, and the ring comes after 0.5. Results are kept for 60 seconds, 64 at most. When something changes in the open folder, it is counted again after 5 seconds at the earliest, or ten times
what counting took, so that a folder in which something is always being written is mostly left alone. The thread has the background priority of Windows only while it reads, never while it holds a lock that the window may need.
Before files are changed or a drive is let go, nothing more is read, and the change waits for the one folder being read, for half a second at most. While files are being changed or packed, nothing is counted.
`--bench <file> --weigh <folder>` says how long a folder takes with low and with usual priority. 
**For later** (left out of 0.8.8, accepted by the hub): folder sizes in the status line, for several selected items, and on network drives.

Measured on GitHub's Windows machines, which have no graphics card (0.8.8, 28 and 29 December 2026, three runs):

- `C:\Windows`, 41,282 folders with 35.6 GB: 26 to 31 seconds the first time, then 1.8 to 3.0. The first time is the disk, not us.
- Low priority costs nothing that can be seen: folders never read before took 3.1 to 3.5 ms each with it, and 3.0 to 3.5 without.
- While counting: 210 to 320 ms of processor time per second. None afterwards, minimised or without the preview.
- Photos while another process counts without a pause: one refresh (16 ms) more for a new screen in one run, no difference in the next; slow scrolling never lacked a thumbnail.
  Missed refreshes in the grid: 21 to 31, against 15 to 28 without counting.
- Others could rename a folder that was being counted 87 of 87 times. (Found in 0.8.9: the preview was closed in that test, so nothing was counted. With it open it was 81 of 83 times.)
- Start, scrolling and memory are the same as in 0.8.7. Not known: how long the first time takes on the person's laptop, with its virus scanner.

**Space between items, in 0.8.7.** Asked for by the person on 28 December 2026: there is too much, and there should be more than one choice. The numbers are in `DESIGN.md`. Found while drawing it:

- Narrower tiles alone do not help photos: they get smaller, not closer. What helps is not to spread what is left of a row over all tiles, and not to keep three lines free where all names are shorter.
- The lines kept free are one number for the whole folder, so that all rows stay equally high and a place in 50,000 files is still found by reckoning. Count them without holding up the first picture; if that costs too much in
  large folders, say so and keep three there. A file with a longer name that arrives must not make the rows jump while someone scrolls or drags.

**Name and icon, in 0.8.5.** The program is called **Comet**, with the icon of a folder that leans forward (chosen by the person on 27 December 2026; that other programs have the name does not matter to them).
The icon is in `design/icon/`: `comet.ico` with ten sizes, and the drawings, of which `comet-small.svg` is the one for 16 and 20 pixels.

- **The icon** shows on the program file, the taskbar, Alt+Tab, and in the title bar of the Settings window, in the size that fits each screen. The main window has tabs where the title would be; leave that as it is.
- **The name** is "Comet" in the title of the windows, in messages, in the properties of the file and in the texts of both languages. The program is `comet.exe` and the zip `comet-<version>.zip`.
  Where a text means the explorer of Windows, it stays "File Explorer". The repository keeps its name.
- **Nothing kept gets lost.** Settings, pinned folders and tabs are now in `%LOCALAPPDATA%\Comet`. When there are none yet, those of `file-explorer` are read, and the old folder is left alone, so that
  an older version still works. With a test, also for a damaged old file.

How it is built: the package is `comet`, and only the library keeps the name `file_explorer`. The settings file still begins with "file-explorer settings 1", so that nothing about its format changes.
The icon is resource number 1, put in by `build.rs`; Windows asks each window for it with the scaling (`win/emblem.rs`). Titles are "<folder> - Comet". Settings in the old folder count only while there is no file
in the new one: a damaged new file means a usual start and not older settings.

Our own right-click menu in 0.8.6. How it looks and what is in it: `DESIGN.md` and the model; Glint's ways are in `docs/features.md`.

- **Nothing gets lost.** The entries of other programs still come from the helper process, under "More programs" and, for those the person chose, directly. Our menu opens at once and never waits
  for them; they are filled in when they come. The complete menu of Windows stays one click away at the end of ours, and is what appears if ours cannot.
- **Everywhere:** on files and folders, on an empty place (new, paste, view, sort, group, refresh, properties), and on the sidebar, the path row and tabs, which was left open in milestone 7.
- **Compressing and extracting** with 7-Zip if it is installed, and otherwise with two libraries that are built in (decided by the person, see "What `tar.exe` can do" and what follows there).
  It runs as a process of its own that can be stopped, with progress. It is a file operation like the others: it goes through `src/win/files.rs`, has undo and never overwrites. A new archive gets
  its name only when it is complete, and a stopped one leaves nothing behind. Extracting goes into a new folder first, and no entry can get out of it, whatever its name says. Never on
  files that are only online. Passwords are not part of it.
- **Sharing** opens the window of Windows for it. "Share with" was to list only what can be known without waiting, which is nothing, so it is left out.
- **The page "Right-click menu" in Settings** chooses the programs that are shown directly, and their order.
- **Tests on real files only on copies made for that,** as in milestone 7. The safety rules of milestone 7 apply.

For the page Windows in 0.8.6, read how Glint does it first (`docs/explorer-integration.md`, `crates/glint-core/src/verbs.rs` and `win_e.rs`; MIT, with credit):

- **Only for this person, never for the whole PC,** and without administrator rights: everything below `HKEY_CURRENT_USER\Software\Classes`. What was there before is kept and put back; another program's
  entries are never touched. Checks compare the registry before and after, on a key made for that, and never on the real one.
- **Folders must always open.** The entries name the place of the program. If it is moved or deleted, a double click on a folder fails. So each start checks them and corrects the place, the settings
  say it plainly, and removing the program (0.8.12) takes them back. The person tries versions from a zip: before the switch goes on, ask, and name the folder the program is in.
- **What we cannot show goes to Windows Explorer,** in a way that cannot come back to us and go round in circles: Control Panel, phones, network places, special folders.
- **"Show in folder" of other programs** has to select the file, not only open the folder.
- **Win+E:** Glint found that new builds of Windows 11 may no longer read the entry. Then only a running program can catch the keys, with a keyboard hook. Antivirus programs may dislike that in a
  program without a signature: first find out whether the test PC needs it.
- **Running in the background** needs one program for all windows and an icon beside the clock. Measure what it uses while it waits; the aim is less than 10 MB.
- **"Open" and "Save as" in other programs come after 1.0** (the person decided this on 27 December 2026). It is by far the largest part (about 2,400 lines in Glint) and the riskiest: a fault there
  stops the other program from saving. Until then the page does not show that row, and the text of "Keep running" does not name it.

- **A small set of our own controls comes first** (button, button with a menu, menu, switch, choice, slider, text field, tip), with their states and keys in one place. The toolbar, the menus and
  the settings window all use them. We keep drawing everything ourselves: GPUI was built and measured on the test PC on 24 December 2026 and needed about three times the memory
  and start time.
- **All colours and sizes come from one place**, so that the other theme, another accent and later another text size need no change anywhere else. The accent and dark or light come from
  Windows, also when they change while the program runs. The contrast themes of Windows must stay readable.
- **Buttons only for what works.** Tags, folder sizes (now 0.8.8), command search and renaming many files come after milestone 8, so they are not shown before.
- **What was confirmed as good stays:** scrolling and its curve, the touchpad, the order of search results, what Home shows, and dragging. The right-click menu stays that of Windows until 0.8.6.
- **Speed and memory must not suffer.** Each version is compared with the one before it, in turns. About 15 MB and a start of about 0.12 seconds on the test PC are the measure.
- **Every text shown to the person is collected in one place in 0.8.0 already** if that is little extra work, and at the latest in 0.8.4.
- **Screen readers:** whether and when is decided after milestone 8, when the controls exist.

0.8.0 was tried on 26 December 2026 and approved: all 19 steps work. On the test PC 0 of 300 refreshes were missed in a long list at 75 Hz, the longest 14 ms, so the slow
frames below are not looked for any further. Drawing a frame took 4.27 ms (0.7.4: 3.98) and memory 26.4 MB (26.8), graphics 59.9 MB (55.7), with about 1,000 photos kept. The start took 222 ms
(0.7.4: 184), but each was started only once.

0.8.1 was tried on 27 December 2026 and approved, with four things to fix. On the test PC: start 109 ms, 0 of 300 refreshes missed at 75 Hz, the longest 13 ms, a frame 5.22 ms, memory 20.8 MB,
graphics 21.2 MB. New photos came "clearly faster" than in 0.8.0, stored ones most of all, so the process for photos stays. Not tried: Frosted light, and a path being typed while a stick is put in.

0.8.2 was tried on 27 December 2026 and approved: everything that was tried works, nothing is worse than in 0.8.1, and the person prefers it with movement. On the test PC at 75 Hz: start 169 ms, a frame 2.24 and 2.47 ms, memory 13.1 and
16.2 MB, graphics 21.7 and 25.7 MB; 2 of 306 and 23 of 325 refreshes missed while moving, the longest 27 and 40 ms. **Thumbnails that failed: 123 x 80004005 and 4 to 10 of a code that was cut off, all of them tried again, the slowest after 0.2 s.**
How many videos were missing in each version was not written down, only that 0.8.2 is faster.

0.8.3 was tried on 27 December 2026 and approved. Pictures are there at once on coming back, the movement is better than in 0.8.2, nothing is worse. After three minutes on Home
thumbnails kept went from 1,006 to 0, memory from 38.3 to 16.8 MB, graphics from 54.0 to 12.8 MB. Moving: 6 of 312 refreshes missed, the longest 53 ms. 104 mkv and 26 mp4 could not be
read (A0040002), which 0.8.4 is to repair. Not tried: slow scrolling (step 3) and ejecting a stick (step 10).

0.8.4 and 0.8.5 were tried together on 28 December 2026 and approved. 0.8.6, 0.8.7 and 0.8.8 were tried until 29 December 2026; 0.8.8 (1b4cd55) was the main version then. 0.8.9, 0.8.10 and 0.8.11 were tried until 30 December 2026; since then 0.8.11 (f5dba74) is the main version. All videos of the media test have their pictures. Two things were not good enough: scrolling through many new photos, and the movement, which is fine but looks better in Glint. 0.8.12 was tried on 30 and 31 December 2026 and did not become the main version, because removing failed. 0.8.13 (4bc648b) and 0.8.14 (8ab3dd7) were tried and approved on 31 December 2026; 0.8.14 is the main version now.
Recordings of the same folders in 0.8.5, Glint and File Pilot (laptop, 60 Hz, 37 frames a second) showed why, and 0.8.7 is to repair it:

- **The step into a folder loses its beginning.** Once the new folder can be read, 0.9 % of the zoom is left in Comet and 2.7 % in Glint (median of 24 openings each), 1 % or less in 14 of 24 and in none. Curve, time and size are the same.
- **Pictures that come during the step** are there at once, and those after it fade in.
- **Pictures are made too slowly.** First screen of 300 new photos: about 25 a second, Glint 32, File Pilot 55. Scrolling through 2,000: icons almost everywhere in 7 of 19 moments, in the other two in none. Only one is made at a time while the page moves.

How it was repaired in 0.8.7, measured on GitHub machines with 4 processors and no graphics card, by taking turns:

- **The clock of a movement starts when its first picture was handed to the screen** (`Patient` in `motion.rs`), and no more than one refresh at a time is left out until it is 0.1 s late. What is left of the zoom when the new files can be seen, typical of six turns:
  a folder 2.2 % (before 2.2), one with new photos 2.2 % (1.1), and with a first picture made 60 ms slower on purpose 2.2 % and 2.2 % (0.7 and 0.3). It costs a little: 42 of 285 refreshes missed instead of 35 of 267.
- **The box with figures counted only a part of each short movement,** because Windows tells about a frame two or three later. Now all of them count, the last ones 80 ms after the end.
- **While something moves, the files are drawn again for pictures at every third refresh** instead of for each one that comes. So they can fade in during the step and it still misses less: 68 of 303 refreshes, against 88 of 313 without fading and 93 of 314 with fading at each refresh.
- **Two pictures are made at a time while the page moves** (one before) with 4 processors. The part of the screen without pictures while scrolling fell from 6 to 2 % with small photos and from 7 to 5 % with medium ones; refreshes missed 43 of 343 (38 of 338) and 43 of 343 (the same), which is chance.
  With three or four at a time more were missed (50 to 77). Memory: 1 MB more. With more than 5 processors three quarters of them are used while the page stands still, 8 at most, and half of them while it moves, 4 at most. **That could not be tried:** GitHub's machines have 4.

0.8.6 was tried on 28 December 2026: compressing and extracting work, Comet stays smooth meanwhile, and nothing is worse than before. The page "Windows" is still to be tried. F12 at 75 Hz: start 125 ms, a frame 3.04 ms, memory 13.1 MB, graphics 19.4 MB,
gliding 0 of 301 refreshes missed, moving 2 of 205. To be repaired in 0.8.7:

1. **Programs choose themselves** to be shown directly in the right-click menu, also after the person has chosen.
2. **The list of programs in the settings is not complete** before menus were opened. It is to be asked for in the background when the page opens, and nothing is run for that.
3. **An entry without a picture and a name** (Microsoft Defender) is under "More programs" but cannot be chosen.
4. **Chosen programs or their pictures are sometimes missing** in the menu.
5. **"Share" does nothing.**
6. **Compressing is slow:** 5 GB take WinRAR 50 s, and Comet 1 to 2 minutes for ZIP and 3 to 4 for 7z.
7. **Rows missing against the design:** the type in the card, folders and files counted apart, Ctrl with a double click in the card, and a column in the preview that is too narrow for Italian.

How they were repaired:

- **Choosing:** `programs chosen` in the settings file says that the person has changed something on that page. From then on nothing is shown directly by itself.
- **Asking for all:** when the page is opened for the first time, a helper process of its own makes the menus for a text, picture, video, sound, ZIP, PDF, Word file, program, folder, empty place and drive, and ends. The files need not be there,
  only their names count. F12 says how long it took.
- **What was missing:** apps from the Store live in processes of their own, and whoever had not answered within a second was left out; if even their list took longer, all of them were. Now they come later, for up to 20 seconds. Some programs
  draw their picture only when Windows draws the menu (`HBMMENU_CALLBACK`), so there seemed to be none; they are asked to draw it for us. That this is what happened on the person's PC is likely, not proven.
- **What the keys chose** in the menu stays chosen when more entries come. Before, a mouse that rested beside the menu took it away.
- **A broken photo:** Windows is asked again 2 and 5 seconds after it failed. The grey tile stayed so long; now the icon comes at the first failure, and a picture that comes later replaces it.
- **Compressing:** measured on 28 December 2026 on a GitHub machine with 4 processors, 0.8.6 and the new version in turns, the middle of four, always the quickest level. Archives are equally large.

  | | 0.8.6 | 7-Zip by hand | now |
  |---|---|---|---|
  | 2 GB of photos and videos, ZIP | 17.2 s | 16.2 s | 6.3 s (1.6 to 15.7, depending on the drive) |
  | the same, 7z | 57.8 s | 58.1 s | 1.9 s |
  | 1 GB of programs, ZIP | 7.0 s | 6.8 s | 6.9 s |
  | the same, 7z | 14.0 s | 13.9 s | 14.0 s |
  | 1 GB of each, ZIP | 14.8 s | 14.6 s | 9.3 s |
  | the same, 7z | 42.7 s | 42.7 s | 18.6 s |

  So nothing was lost on the way through Comet: looking for the files takes less than 0.1 s and the list afterwards 0.3 s at most. Only trying to make photos smaller cost the time. The second run, which copies the first archive, takes 1.2 to 1.6 s.
  Below normal priority costs nothing while the PC has nothing else to do. Windows slowing down processes in the background could not be measured there.
  One file of 1 GB as ZIP keeps 7-Zip busy with one processor for 19 s, while our own way takes 10 s. **For later, not in 0.8.7:** use our own way there. The sizes of the two archives have to be compared first, which was not done.
- **Share** belongs to a window that can be seen, so ours asks for it (`menu/sharing.rs`) and says so if it fails.

What comes first in 0.8.3, agreed on 27 December 2026 after a comparison with Glint. The person still saw a moment of hesitation in folders with pictures that Glint does not have, and found the movement good but not as good as Glint's:

1. **Thumbnails stay when a folder is left.** Now `forget_icons` throws them away at once, so a folder just visited fills in again. They stay within the 24 MB there are already, those not seen for longest go first, and they go when nobody has looked at
   them for two minutes. They have to be found again when the folder is opened once more, and a file that changed meanwhile must not show its old picture for longer than now. This gives up some of what was won in 0.4.0, when memory
   went down one second after leaving a photo folder: measure how much, and say so.
2. **A thumbnail fades in** over its icon (`DESIGN.md`), and costs nothing when nothing fades. With "Movement" off it is simply there.
3. **One screen ahead** in the direction of scrolling instead of one row, and only when nothing on the screen waits.
4. **The list of a folder is read when the mouse has rested on it for 60 ms** (Glint does the same), one at a time and only on drives of this PC, thrown away after 2 seconds and never entered in what was visited. Nothing in it is opened.
5. **A quick refusal is asked again at once.** Now every failure waits for 2 seconds. When Windows says "could not" within a fraction of a second, it has probably not tried at all, so it is forced to at once, a single time; the growing pauses only come after
   that. Also find out whether 80004005 really comes from Windows, or from `find` itself, which uses the same code when a picture is too poor or cannot be read. The box with figures needs the kinds of files beside the codes.
   Whether one video at a time (`SLOW_MAKERS`) is right with that codec is still open.
6. **The movement into and out of folders** as in `DESIGN.md`, new since 0.8.2. Tabs, preview and groups stay as they are.
7. **The box with figures** breaks long lines instead of cutting them off.

What `tar.exe` can do, for compressing and extracting in 0.8.6 (`scripts/archives.ps1` of 7486218, version 3.8.9 of Windows build 26100, on GitHub, code page 1252):

- **Not good enough: names.** It only takes characters of the code page of the PC. With names in Japanese or Greek or with an emoji it ended with an error, or crashed (C0000005) and left a broken archive, also when it was given only the folder.
  Worse, such characters become `?`, which it takes for a wildcard: asked for `日本語.txt` it packed `@at.txt`. The archive itself cannot have such a name either. Accents of Italian work. A list of names in a file is no way out.
- **Works:** ZIP, 7z and TAR, more than 4 GB, paths of 395 characters when they are given with `\\?\`, being ended at any moment (5 ms, the unfinished file can be deleted), nothing left among the temporary files.
- **Dates:** whole seconds in ZIP and TAR, exact in 7z. "Hidden" was lost in TAR.
- **Links:** a junction becomes an empty folder. A link to a file is stored with its full path, which has the name of the person's account in it. A file in use is left out, the rest is packed, and it ends with code 1.
- **Strength**, 123 MB, half of it already compressed: ZIP 3.7 s and 85.3 MB, the same at the highest level, 2.5 s and 86.2 MB at the lowest. 7z 69 s and 79.4 MB with 99 MB of memory; lowest 19 s, 81.9 MB and 14 MB; highest 92 s, 78.6 MB and 679 MB.
  7z uses one processor only. TAR 0.2 s, not compressed.
- **Harmful archives:** `..` is refused and names with a drive or `\\` land inside the folder. A file through a link that leads out is refused, but the link itself is made. It does make names like `CON`, `dot.` and `nul.txt`, and `case.txt` silently replaces `Case.txt`.
- **Names again:** in an archive that another program made, `tar.exe` leaves out every file with an emoji, Japanese or Greek in its name or folder. It cannot take out what we need it to take out.
- **Passwords** are asked for in the console, so without one it gives up. From an archive that was cut off it takes out what is whole and ends with code 1. The mark for files from the internet is not handed on.

**`archiveint.dll`, the library of Windows below `tar.exe`, is not used either** (probe c6c5ae0): writing kept every name, but reading joined letters and accents that are apart in the archive, without a word. 10 of 16 names were the same, in every format and with every option.

**Decided by the person on 28 December 2026: 7-Zip if it is installed, and otherwise the crates `zip` and `tar` built in.** The person also decided that day that 7z files may need 7-Zip, which is on
their PC, so `sevenz-rust2` (0.4 MB, much memory) is not added and those two are the only new crates. Without 7-Zip, 7z is not offered, and on a .7z or .rar "Extract" says that 7-Zip is needed. The person only ever sees the way with 7-Zip, so
`FILE_EXPLORER_TEST_NO_7ZIP=1`, which only tests set, has `scripts/files-archives.ps1` and the tests of `src/win/archiver.rs` go through everything without it as well.

7-Zip on real Windows (`scripts/seven-zip.ps1`, version 26.06, c732765), compared with .NET:

- **Writing:** every name exact in ZIP, 7z and TAR. ZIP needs `-mcu=on`. A list of names loses spaces at the ends unless each is in quotes, and version 23.01 refuses emoji in a list in UTF-8, so the list is UTF-16.
- **Unpacking by itself is not good enough:** it changes names silently, lets twins replace each other, and does not hand on the mark of the internet. So it only lists (`l -slt`) and gives all contents in one stream (`x -so`), always in the order of the list and with
  the right sizes. We cut that, compare sizes and checksums, and write the files ourselves. Names, links and limits are therefore the same code for both ways (`src/archive/take.rs`, `names.rs`).
- **Codes:** damaged or cut off 2, but a damaged TAR 0, since that has no checksum. A file that could not be read gives 1 and an archive without it, so only 0 counts, and what is in a new archive is looked up afterwards.
- **A password** is never waited for with an empty input and `-p`.
- **Folders** are packed through links, so we walk them ourselves and give it a list.
- **120 MB, half of it random:** ZIP 1.6 s at its lowest, 9.9 s in the middle. 7z 3.5 s with 26 MB, 19.9 s with 383 MB, highest 35 s with 1.2 GB. So "Fastest" is the first choice, "Smallest" is `-mx7` with 32 MB of dictionary and two threads, and the job it runs in may take 2 GB.

Rules for the archive part:

- **7-Zip is only looked for** where an administrator's rights are needed to put something: the path in `HKEY_LOCAL_MACHINE\SOFTWARE\7-Zip`, or `Program Files\7-Zip`, and only if that really lies below `Program Files`. Never by PATH, beside our program or in the
  folder of now. Comet neither downloads nor installs it.
- **Its own process** writes only into a new hidden folder of its own beside the target, and is told no path of anything that exists already except what it has to read. `files.rs` moves what is complete to its place through `IFileOperation`,
  so never overwriting, undo and Cancel are as for everything else. `tests/safety.rs` allows exactly this one more place.
- **Nothing stays behind** after stopping, a fault or a crash. The window holds a pipe to the process; when that closes, for whatever reason, the process ends 7-Zip and removes its folder. If the process itself is gone, another one does it.
  **A left-over folder is ours** only if all of this is true: its name is `.comet-` and 32 hexadecimal digits; it is no link; in it lies `comet-unfinished.txt`, which says exactly that name and the number that the drive gave this very folder; and nobody has that file open,
  as a process that still works in it does. A copy of such a folder has another number and is left alone. An empty one without the file is removed too. Nothing is searched for: beside the settings lies a note `unfinished-….txt` for each folder being used, and only those are
  looked at, two seconds after the next start. A drive that is not there then is tried again another time.
- **Room:** if it is known before the start that there is not enough, it says so. While unpacking the free room is compared again and again, and it stops with a message, also for an archive made to unpack to an absurd size.
- **Links** are left out and counted in the message. **The internet mark** of an archive goes to its files. Names that Windows cannot have, and two that differ only in capitals, are never replaced silently: another name, or left out and said.
- **7z begins with its lowest level;** the stronger ones are under "More options", which says that they take longer.

What Windows puts into the menu (`scripts/menu-entries.ps1`, 28 December 2026): the first one takes 0.26 to 0.5 seconds, later ones 14 to 230 ms. `properties`, `openas` ("Open with"), `Windows.ModernShare` and `copyaspath` have names that
are the same in every language. Menus in it are filled when they open; "Cast to Device" took 347 ms, "New" 131, so each is asked for only when it is opened.

How our own menu is built (0.8.6, first of three parts):

- **Rows, places and keys** are in `src/popup.rs` with tests, for the menus of the toolbar too; `win/popup.rs` joins them to the window and has what is in the right-click menus. One menu can have others beside it.
- **It opens at once, with what we know ourselves.** The helper process makes the menu of Windows meanwhile and sends it as a list: title, picture, number, and the name that is the same in every language. Direct programs are
  filled in when they come. A click within 350 ms after rows have moved does not count, so nobody hits an entry that has just come under the mouse.
- **An entry of another program is run by its number,** in the process that made the list, and only there. If that process ends before, nothing is done and a message says so: a new process could mean something else by the
  same number. Before anything runs, the helper still sorts out our own entries as in 0.7.3, and `tests/safety.rs` looks for that.
- **Menus in the menu** (Open with, New, 7-Zip) are asked for only when they are opened, since "Cast to Device" alone took 347 ms.
- **What is shown directly** is in the settings file (`program direct` or `program more`). The first three programs that appear are shown directly to begin with. Names of files in titles ("Add to photos.zip") are
  replaced before they are written down.
- **The menu of Windows** is the last row, and what comes there when the helper fails twice is the simple menu as before. In that one, "Open" on a file only moved the keys and did not open it, since 0.7.3; it does now.
- **Not as in the design:** "Share with" is left out, because its list cannot be had without waiting; the button for sharing opens the window of Windows. The page in the settings shows programs without their icons.
  Tags are not in the menu yet.
- **Ctrl+Shift+C** copies the path, as in File Explorer. Before, it did the same as Ctrl+C.
- **Seen on Windows** (28 December 2026): our menu could be used 22 to 48 ms after the click, where the menu of Windows alone took 260 to 500 the first time.
  bfb0c88 against 0.8.5, taking turns: start, reading, frames, missed refreshes and memory are the same within chance. All file tests passed.
  The slowest single frame of the list looked worse in two of five comparisons then. **It was chance:** in the comparison of the finished 0.8.6 (fa17f2e), 25 of 80 measurements were above 22 ms in 0.8.5 and
  25 of 80 in 0.8.6, typical 17.0 ms in both. The middle values that the comparison prints jump by a whole refresh there, so look at all values ("all of ...") in the log.
  The other figures are the same as in 0.8.5 as well: start, reading, frames and memory.
- **Not tested:** whether the window for sharing appears (it did not within 3 seconds on GitHub, where it may not exist), and entries of programs that GitHub's machines do not have.
- **For tests** the window tells what is in the open menu as the title of a window nobody sees, only with `FILE_EXPLORER_TEST_MENU=1`.

What Windows does with another program for folders (`scripts/in-place.ps1`, 28 December 2026, build 26100 on GitHub; `[look windows]` runs it):

- **An entry of our own that is the usual one for folders and drives** (`Directory` and `Drive`, below `HKEY_CURRENT_USER`) is followed by a double click, `start`, other programs that open a folder, and network folders. The entry "open" of
  Windows stays as it is and leads to Windows Explorer, so handing something over cannot come back to us. Control Panel, This PC, the Recycle Bin, ZIP files and the page of a server do not use these entries at all, as long as `Folder` is left alone.
- **Programs that start `explorer.exe` with a folder or with `/select`** always get Windows Explorer. That cannot be changed, and the settings say so.
- **"Show in folder"** (`SHOpenFolderAndSelectItems`) opens the folder with us and then waits up to 20 seconds for a window that says it shows that folder. It has to be announced and entered in the list of `IShellWindows` as a window of the kind
  `SWC_BROWSER`; then Windows asks it for its document, that for its view, and the view for `SelectItem`. The announcement needs the thread of the **window**. With another one it stays in the list after the window is closed, and
  the next "Show in folder" for that folder waits 20 seconds and opens nothing. With the right one, 36 of 36 tries on four machines worked: 97 to 237 ms with a new window, 4 to 9 ms in one that is open.
- **Win+E** follows the entry on this build, and so does `explorer.exe` without a folder. No keyboard hook is needed there. Whether that holds on the test PC, only that PC can show.

How the page Windows is built (0.8.6, third part, built before the second):

- **What is written, and how it is put back,** is in `src/in_place.rs` with tests on a made-up registry: before a value is changed, what was there is written down below `HKEY_CURRENT_USER\Software\Comet`, with the keys that had to be made. Switching off puts back
  only values that are still ours; what another program set since then stays. Interrupted after any single step, folders still open and everything can be put back. When all is off, nothing is left, that key included.
- **Only `src/win/in_place.rs` writes to the registry** (`tests/safety.rs` looks), and only below `HKEY_CURRENT_USER`.
- **A switch shows what Windows says, not what we wrote.** For folders Windows is asked which program it would open; if it is not ours, the entry is taken out again and the row says that Windows did not accept it. For Win+E Windows cannot be asked: until it has
  opened the program once on this version of Windows, the row says to try it. If "Start with Windows" was switched off in Windows itself, the row says where.
- **Before Windows is told where the program is,** a question names the folder. Each start corrects the place if the program was moved. If another copy is named that is still there, the page says which, with a button to use this one.
- **A window that Windows opens for a folder** has only that tab and leaves the tabs for the next start alone.
- **Unlike the plan, there is not one program for all windows.** What waits beside the clock is a small process of its own (`src/win/waiting.rs`) that opens windows as before. So a waiting program keeps nothing of a window in memory, and a crash
  of one window does not take others along. The price is that it does not make windows open faster.
- **Tests** use a key of their own (`FILE_EXPLORER_TEST_REGISTRY`). What Windows does with the entries is only tried on GitHub's machines, in the real places, with the registry compared before and after (`scripts/try-in-place.ps1`).
- **Seen on Windows** (456f50a, 28 December 2026): a folder, a drive, Win+E and a click beside the clock open our window after 101 to 110 ms. "Show in folder" answers after 288 ms with a new window and 8 ms in an open one, with the right file selected.
  The process beside the clock takes 1.5 MB of its own, with 4 threads. After switching off, the registry was the same as before, line by line, with the entry of another program that had been there.
- **Not tested:** Windows 11 on the test PC (GitHub has Windows Server 2025 with the same build number), starting with Windows after signing in, and what happens when the program is deleted without switching off first. Folders then
  do not open until it is switched off or the entries are removed, which the question before switching on says.

How 0.8.5 is built:

- **Folders:** `src/folders.rs` has the shapes of the prototype as numbers, `win/render/art.rs` draws them and keeps the finished pictures (at most 16 MB for what is inside). `win/insides.rs` finds what is inside: one worker, one
  folder at a time, the 8 newest files that can have a picture, at most 20,000 entries. It begins 200 ms after the pictures of the open folder are there, or after 1 second at the latest, and not while something moves. A first round takes only what Windows has
  already, a second one makes what is missing. Local drives only, no links, nothing online or hidden. This replaces the pictures that looked out in 0.8.4; a stored `peek no` becomes "Without pictures".
- **Icons of places:** `src/art/` holds the paths of `design/prototype/icons.js`, made by a script from it. Arcs become Bezier curves there, because Wine draws them as straight lines.
- **Sizes in the list** are in `grid.rs` (`LIST_SIZES`) and are kept apart from those of the grid (`rows` in the settings file).
- **Sidebar:** what can go where is in `src/sidebar.rs` with tests, the mouse, menu and keys in `win/side.rs`. Only what differs from the usual order is kept; a drive that is away keeps its place. Sections for tags come with the tags.
- **Measured on GitHub** (ced7742 against 5a58b0d, no graphics card, both taking turns, middle of eight):

  | | 0.8.4 | 0.8.5 |
  |---|---|---|
  | a normal start: first picture | 37 to 38 ms | 47 to 48 ms |
  | a start with four tabs | 38 to 39 ms | 46 to 47 ms |
  | a normal start: memory, grid | 6.4 to 6.5 MB | 8.4 to 8.5 MB |
  | 50,000 files: memory, grid | 13.9 MB | 15.4 MB |
  | 50,000 files, frosted: the slowest frame, grid | 4.8 to 5.0 ms | 12.1 to 12.3 ms |

  Typical frames, reading and missed refreshes are the same. The start and the one slow frame are most likely the coloured icons of the sidebar, each of which is drawn once and then kept; this was not measured by itself.
  Opening a folder of 300 new photos (middle of five, pictures in folders off for 0.8.5, because closed folders would make some early): 802 ms against 792, End 800 against 801 to 806, the same folder again 206 against 202 to 215.
  The first of 150 folders showed its pictures 477 and 507 ms after the start of the program, in two runs.
- **Why the start takes longer, and what did not help** (8f046f8 against 0f587a8 and 0.8.4, taking turns): it is the coloured icons. A normal start takes 41 ms and 6.5 MB in 0.8.4, 50 ms and 8.5 MB with
  icons in full colour, and 42 ms and 6.7 MB with icons in one colour. 15 drawings take 11 to 12 ms together. With all places in one picture there were only 3, but they took as long, the start stayed at 50 ms and
  memory went up to 9.2 MB. So it is not the number of pictures that costs, but most likely drawing the shapes themselves, here without a graphics card. It was taken back. `--bench` still tells what the drawings took.

How 0.8.4 is built:

- **Italian:** `words.rs` has both languages side by side, and a test fails if a text is anywhere else. "Same as Windows" is the first choice.
- **Groups** are ranges of the sorted list, so they need no memory for each file. Nothing selected is ever hidden: its group opens. While searching nothing is folded.
  What is folded is remembered for at most 100 folders until the program ends. Weeks begin on Monday. Sorting 50,000 files on a Linux machine: 19 ms without groups, 24 by name, 34 by date, 46 by type, 25 by size.
- **Pictures that look out:** after 150 ms on a folder a worker looks at its first 128 entries and asks Windows for thumbnails of up to three pictures or videos that it has already. None is made, and nothing is opened.
  Our own picture of a folder shows only meanwhile. Not in tiles below 72, which includes the usual size of 48. A folder that was never looked into has nothing to show.
- **The next picture:** `win/preview/next.rs`. It is asked for 80 ms after the present one is there, one at a time, and not while an arrow key is held, over a network, or if it is only online.
  Before files are changed or a drive is removed, reading is ended at once.
- **Videos that Windows gives and we could not read:** on the PC of the person 104 mkv and 26 mp4 had failed with A0040002, which was one code for everything that can go wrong in `icons::pixels`. We thought of pictures larger than asked for.
  **The Windows build speaks against that:** a test codec gave up to 6000 x 3000, with 24 bits and upside down, and Windows had shrunk each to 256 before we got it. So the reason is still open. Now each has a code of its own
  (A0040002 Windows does not know the bitmap, 4 too large, 5 no memory, 6 rows missing, 7 empty), F12 shows the size and bits of the last one, and a bitmap that cannot be read is copied and read once more. All but "too large" are tried again
  as before, since many had come at a later try. Up to 4096 a side are taken, one large one at a time; only beyond that Windows is asked to shrink it (`WTS_SCALETOREQUESTEDSIZE`).
- **Measured on GitHub** (1004236 against 4619d5f, 300 new photos in tiles of 72, middle of five): the first screen of a new folder is complete after 683 ms (0.8.3: 712 to 715), with "Movement" off after 557.
  After End 709 ms (725), without movement 567. The same folder again 202 ms (203 to 217), without movement 77. So movement and fading together cost about 130 to 150 ms until everything is quite solid, which is all
  that 0.8.3 had seemed to lose against 0.8.2. Start, drawing, reading and memory are the same as in 0.8.3. The next picture in the preview, a photo of 12000 x 9000, was there 33 ms after the key.

How 0.8.3 is built:

- **Thumbnails that stay** are found by the path of the file, no longer by the number of the opened folder. Each knows when its folder was left. `forget_old` drops them after two minutes, looking every 20 seconds and only while
  there are any. They count in the 24 MB. If the time or size of the file is another one, the icon is shown until the new picture is there. The large ones of the preview and failures do not stay.
- **Fading** is drawn by the main loop like gliding, and only while a thumbnail on screen is less than 150 ms old. The icon below stays solid for the first half.
- **One screen ahead:** `look_ahead` in `render.rs`, after everything on screen, and up to 18 MB together with it, so that nothing on screen is pushed out. Until the screen is full it is one row on each side, as before.
- **Reading in advance:** `win/ahead.rs`. The folder is read once more when it is opened, and only what differs changes on screen. Not for links, folders that are only online, or drives that are not of this PC.
  It stops at once when Windows wants to remove a drive or files are about to be changed.
- **A quick refusal:** within 300 ms and for no known reason. Our own `find` now has codes of its own (A0040001 nothing came, A0040002 unreadable, A0040003 no store), so 80004005 in the box always comes from Windows.
- **Measured on GitHub** (4619d5f against 1f0eee7, without a graphics card, 300 new photos in tiles of 72, middle of five):

  | | 0.8.2 | now |
  |---|---|---|
  | the same folder opened again: first screen complete | 252 ms | 187 ms, about as long as the movement |
  | memory 3 seconds after leaving it | 17.4 to 18.1 MB | 26.5 MB, for two minutes |
  | new folder opened: first screen complete | 713 ms | 841 ms |
  | End pressed: that screen complete | 676 to 693 ms | 822 ms |

  The last two only count pictures that are quite solid, so the 150 ms of fading are in them. That this explains all of the difference is likely but was not measured by itself.
  In the longer test of photos, memory went from 38.7 to 9.6 MB when the kept thumbnails were dropped. With the movement into a folder 31 of 263 refreshes were missed (0.8.2, in another run: 78 of 378).
  Start, drawing and memory elsewhere are as before. Reading 50,000 files took about 10 ms longer in both comparisons (126 to 140 ms, 111 to 119 ms); the cause is not known, and chance has made larger differences.
- **The movement** was made from the numbers in `DESIGN.md`. The code of Glint could not be read from the session that built it.

What 0.8.2 is about, agreed on 27 December 2026:

- **Thumbnails of videos** were not all there when a folder was opened for the first time, until it was refreshed or opened again. The person has a codec of another maker. Probably Windows gave up on slow
  ones, and we take every failure as final. `WTS_E_EXTRACTIONTIMEDOUT` and `WTS_E_SURROGATEUNAVAILABLE` are not final, and `WTS_E_EXTRACTIONPENDING` neither. Glint tells them apart as well.
- **The light of the wallpaper** followed a new wallpaper only after a new start. The tests had only used their own way to give one, never a real change.
- **Recent files** stayed empty without a word, since Windows keeps no list on this PC.
- **Missing from the design:** the button for refreshing beside the path, and the icons in the menus of the toolbar.
- **New in the design:** raised tabs; movement, with a switch; the view for all folders inside. `DESIGN.md` has all three.
- **Movement must cost nothing when nothing moves,** and is measured against 0.8.1: missed refreshes while it runs, the time from a click until the new folder can be used, memory for graphics.
- **The view for all folders inside** must not fill the list of folders with something of their own, which has a limit: one entry for "everything below" is enough.

What 0.8.1 is about, agreed on 26 December 2026. The person changed the model for it; `DESIGN.md` has it in words:

- **The settings window** with the pages Look, Files, Order and view, Start and Home, Mouse and preview. No row for what does not work yet: language and groups come with 0.8.4,
  the page "Right-click menu", folder sizes and tags later. "Same as Windows" is the first choice for the theme and stays the default.
  The row "File name endings" of the model is not built either and still to come; in which version is open.
- **Order and view for each folder:** what a folder has of its own is kept in the settings file, with a fixed limit, the ones not opened for longest go first.
- **Frosted themes must not cost anything while scrolling.** No blur for each frame: the wallpaper becomes one very small, already blurred picture, made by a worker when the wallpaper, the screen
  or the theme changes, and is only stretched when drawn. The wallpaper is a file like any other, so it is opened by the helper with few rights. Every frame is compared with that of the plain dark theme.
- **What the design has and 0.8.0 had not:** dimensions of a picture and length of a video in the details, and the length on the thumbnail of a video.
- **Hidden files** look faded while they are shown.
- **The start** is compared with 0.7.4 once more, several times in turns.

Thumbnails in 0.8.1, after a comparison with Glint. The person chose all three. Each is measured by itself against 0.8.0 before it stays:

1. **What Windows has already comes first.** Workers that only look into its store (`WTS_INCACHEONLY`), and others that make what is missing, so that a slow new one never holds up a stored one.
2. **New ones faster, and still outside of our program.** Now every new one goes through Windows' own process, which according to Glint makes about 50 a second however many ask, against 220 with 8 threads
   that use Windows' own reader directly. That reader may run in a helper process of ours, only for the types that Windows itself can read (JPEG, PNG, GIF, TIFF, BMP) and only while it is the
   one registered for them. It must be no less safe than now: a damaged file ends the helper at most, and the next one goes on. If it is not clearly faster on the same machine, it is left out.
3. **The first page of a PDF,** when no program on the PC makes thumbnails for PDFs, drawn by Windows' own reader for PDFs in the helper with few rights, as in the preview.

For all three: sharpness stays that of 0.5.1, the limit of 24 MB stays, nothing that is only online is opened, sticks can still be removed, the queues stay apart for each drive,
and the memory of a helper is counted and goes when there is nothing to do.

How 0.8.2 is built:

- **Movement:** `moves.rs` has the times and places, without Windows, and `win/moving.rs` says when it begins and ends. A folder that is left is kept as one picture of its part of the window, with
  nothing behind it; what comes is drawn once on a second picture and again only when something in it changes; both are given back at the end. Files that go to new places beside the preview are drawn as usual.
  `App::moves_end` puts everything in its place at once; every key, click and turn of the wheel calls it. Clicks always count for where things will be. A folder that took more than 250 ms to read, search results and
  the first folder of a tab appear without moving. `FILE_EXPLORER_TEST_SLOW_MOVES=20` makes it 20 times slower for pictures, and `--bench <file> --moves` measures it with and without.
- **One view for all folders inside:** `below.rs` counts in a worker and `win/asking.rs` asks. One line `below` in the settings file stands for everything inside a folder, at most 100 of them. Folders that had a view of
  their own keep their order. Links and folders that are only online are not entered while counting. After 0.3 seconds the question says "all folders inside" instead of a number.
- **The raised tab** (`lift.rs`) is a small picture of its shadow, made once for each scaling and theme and stretched in the middle.
- **Thumbnails that failed** (`stages.rs`) are asked for again after growing pauses, only while on screen: up to five times when Windows says that it was too slow, twice for an unknown reason. The box with figures
  counts them by the code of the error. Tried on GitHub with a slow maker of thumbnails of our own (`scripts/slow-thumbs.rs`): Windows makes them one after the other and waited 12 seconds for one without an
  error, so slowness alone does not make them stay away. But **Windows remembers a failure:** asked in the usual way (`WTS_EXTRACT`) it says "could not" again within 3 ms without calling the maker. With
  `WTS_FORCEEXTRACTION` it is really made, and stored. So that is what is asked after a failure. Whether this is what happened to the videos on the test PC is not known; its codec was not there to try.
- **A new wallpaper** is asked for again after 1 and 4 seconds and whenever the window comes to the front. On GitHub it was followed after 0.05 to 0.95 seconds, set in either way.

- **Measured on a GitHub machine without a graphics card** (1f0eee7, 12 times there and 12 times back each, refreshes missed in all of these movements together): going into a folder 78 of 378, about three in each
  movement, the longest gap 72 ms; a tab 19 of 319; the preview 22 of 322. In the run before, on a slower machine, 92 of 392 and 87 of 387 (the preview not measured). Nobody waits longer: a folder is on the
  screen after 35 ms with and 63 without movement, a tab after 17 and 16, the preview after 16 and 32. Those without came first in the run, which may have made them slower. Memory for graphics cannot be measured there.
- **Compared with 0.8.1** (896d499, in turns): start, reading a folder, drawing and missed refreshes are the same within chance; memory 0 to 0.6 MB more. A folder of new photos opened: the first screen after 729 ms
  against 683 and 712, the row below 740 against 722 and 719, the last screen after End 708 against 676 and 693. One measurement of the new one only, so 2 to 5 % slower or chance.

How 0.8.1 is built:

- `choices.rs` has what can be chosen, and what single folders have of their own (`Owns`, at most 500); `settings.rs` has the rows, places and keys of the settings window without Windows,
  `win/settings.rs` the window with all its words, and `win/render/settings.rs` draws it. A row only names what it changes; `take` does it, and writes the file.
  Tried with words 40% longer in the usual text size. For Italian in 0.8.4, look at the five themes and the seven text sizes in the largest text: their words just fit in English.
- Text sizes are read from one place (`grid::text_size`); everything that depends on them is worked out from the height of a line.
- **Frosted themes:** `win/wallpaper.rs` has the wallpaper read by a helper with few rights in 160 x 160 pixels, and `light.rs` keeps 16 x 10 colours of it, which are written into the settings file, so that the
  next start has them at once. A picture of 96 x 64 is made from them once and only stretched when drawn. How bright it may be is limited so that text keeps a contrast of 4.5 on any wallpaper;
  tests try the worst ones.
  Changed after the first pictures on real Windows, and agreed with the person on 26 December 2026 (`DESIGN.md` has the rules): strong wallpapers are made paler and blurred until
  at most two neighbouring colours are left (dark with the wallpaper of the model stays exactly as it was). In the light one, bars are never more colourful than in the model and files about half as much; files
  are always the lightest, then the bars, then what is behind the tabs, whatever the wallpaper; the veil on the files is 83 instead of 80 %; and the lines beside the sidebar and below the toolbar are
  1B3A4A at 13 % instead of white. Below the veils every wallpaper now has nearly the same brightness: with that of the model the light theme became lighter by this (sidebar from 216 to 232 of 255), with
  a nearly white one darker. Menus and the settings window are solid.
- **Dimensions and lengths** (`win/measures.rs`) come from another helper of the same kind, one file at a time and at most 5 seconds each; it ends after 15 seconds without work. It also draws the first page of a
  PDF as its thumbnail, only when no program is registered for that.
- **Recent files** (`win/recent.rs`) are the newest 40 shortcuts that Windows keeps. Only files on drives of this PC are shown, 8 at most, and nothing is looked at while the choice is off, as at first.
- **Stored thumbnails first:** four workers for each drive look into Windows' store, and at most three of them make what is missing (`stages.rs`).
- **New thumbnails of photos in a process of their own** (`win/photos.rs`). Windows' own process makes thumbnails one after the other, whoever asks and however many are asked for at a time. So ours asks the
  same store of Windows to make them inside itself (`WTS_EXTRACTINPROC`), four at a time. The pictures are exactly those that Windows makes, and they land in its store like all others. Only for jpg, png, gif, tif
  and bmp, only while Windows' own maker is the one registered for them, and only on drives of this PC. It may use 256 MB, may not start other programs, and ends after 20 seconds without work. A file that takes more
  than 5 seconds is given up, and after three bad ends within a minute the usual way through Windows is used until the next start. Before a drive is let go it gets half a second to finish.
- **In the program itself** (74e0607 against 0.8.0, in turns, 5 each, timed from outside by what is on the screen, start included, a folder of 300 photos of 12 megapixels that Windows had never seen, of which 24 fit on the screen in tiles of 72): all there
  after 726 ms instead of 904 to 930. If Windows has every other one already, those are there after 235 instead of about 400 ms. Memory of the window as before, that process 5 MB. Scrolling through new photos misses
  30 of 240 refreshes instead of 25 to 27; with several made at once also while the page moves it was 40, so then it is one at a time. When the page stands still, the others start again without waiting for anything.
- **In a program that is open already** (896d499, the same way, 5 turns each): from Enter on a folder of 300 new photos until the first 24 are there, 425 ms against 582 and 567 in 0.8.0 (26 % less), until the
  row below them is stored too, 433 against 647 and 638 (33 % less). From End until the last screen is there, gliding included, 518 against 669 and 659 (22 % less). Without the process 0.8.1 is as slow as 0.8.0.
- **The start is not slower than before:** in 8 turns each, a normal start took 24 and 25 ms in 0.8.1, 25 in 0.8.0 and 26 in 0.7.4, and one with four tabs 25 and 26, 24 and 23. These are starts right after others,
  so the program was in memory already; a first start after turning on the PC was not compared. A frosted theme adds 5 ms to the start and 0.2 MB, and nothing to drawing.
- **Ended in the middle of its work 12 times:** 237 thumbnails were in the store already and all the same as others from there; 243 were missing, and Windows made them exactly as always. A thumbnail just made
  and the same one from the store differ by up to 92 of 255, because the store compresses it. Four PNG and four TIFF of 50 megapixels took 8 MB.
- `--bench --photos` goes through the whole folder before it measures how fast a screen fills, so it only tells about stored thumbnails. `compare.ps1` looks at the screen instead.
- The trial before that, on a GitHub machine with 4 processors and photos of 12 megapixels: Windows' own process 32 a second, whether asked for 3 or 8 at a time; ours with two threads 57, with four 80,
  with eight 80. A reader of our own reached 98, but its pictures differ from those of Windows. About 40 such processes ended in the middle of their work left no damaged picture in the store.
- **Typing while Windows' progress window comes up** pressed "Pause" there with Space. Keys that follow each other within half a second now stay out of that window during its first three seconds
  (`typing.rs`), Esc only during the first one, since it is how one cancels. A key after a pause of half a second, and every key after a click in that window, works at once. **Known limit:** an Esc
  that comes in the first second of the window, without a pause after other keys, is lost, and a second one works. After its end our window is brought to the front, because Windows does not always choose it.

How 0.8.0 is built:

- `theme.rs` has every colour, for dark, light and contrast themes, and tests that text can be read on each ground. `look.rs` asks Windows, again whenever Windows says that something changed.
  `FILE_EXPLORER_LOOK=dark`, `light` or `contrast` chooses one for tests.
- `frame.rs` (parts of the window), `bar.rs` (the row of buttons), `grid.rs`, `sidebar.rs`, `menu.rs` and `preview.rs` have the places and sizes, without Windows. `win/controls.rs` joins them to mouse and keys, and
  `win/render/chrome.rs` draws them. The words of buttons and menus are at the end of `controls.rs`, those about an empty folder and searches at the end of `pane.rs`.
- **The buttons for files call the same functions as the keys**, so `works.rs` and `files.rs` check the same things. The second click of a double click on a button and a key held down on it do nothing.
- **How many things are in a folder** is counted by one worker (`win/counts.rs`): the last question first, only on drives of this computer, at most 100,000, and never while the window waits for it.
- The preview shows a picture first and what is known below it. Text and pages come last, because they take all the room that is left.
- Words may become 40% longer: buttons then lose their words, menus get wider, and hints get more lines. Tried on 25 December 2026 by lengthening every text.
- **A click is only for what the person saw.** The button in a message carries the number of the operation it is about, and is there only while undoing would take exactly that one (`turns::Next`).
  Buttons that change files or favourites note on the way down what they are for, and do nothing if that is different on the way up (`click_for`). A menu does the same from opening to choosing.
- **Measured against 0.7.4** (1e852df) in turns on one GitHub machine, which has no graphics card, with 50,000 files. The start takes as long as before (78 ms), and memory is slightly lower (grid 13.6 to
  13.4 MB, list 14.7 to 14.2 MB, Home 6.5 to 6.0 MB). A frame took 0.25 ms more, mostly for the icons of the bars and the sidebar, which were laid out anew
  each time. Now that is done once, and a frame takes what it did (54e9fb2: grid 1.29 to 1.32 ms, list 1.44 to 1.47 ms). Scrolling through photos in tiles of 72 takes 25.6
  instead of 20.5 MB at most, probably because a picture may now fill the width of its tile. Leaving the folder gives it back.
- **In the list, about one frame in 240 waits while it is sent** (`EndDraw`), for 15 ms or a multiple, in every run. 0.7.4 never did that there. It needs the sidebar and the bars together; neither
  rounded shapes nor icons are the reason, and the reason is not known. Slightly more refreshes are missed as well: of 240, on average 14.1 instead of 10.7 on Home,
  18.5 instead of 14.3 in a list of 50,000 files, and no clear difference in their grid. Whether any of it happens with a graphics card is not known.
  Over 1,440 frames it comes every 420 or so, in the grid as well, and 0.7.4 has none in the same time. Such a frame costs the processor hardly more than others, so it only waits.
  A `Flush` between the files and the bars changes nothing.
  To look at if the person notices it: what is made anew for each frame and kept until the graphics side is done with it, and whether the distance between slow frames follows the number of draw calls.
  `compare.ps1` counts such frames and the missed refreshes in both versions.

Agreed with the person on 24 December 2026, besides what the table says:

- **Pictures look out of a folder.** In the grid, from medium tiles on, up to three pictures come out of a folder when the mouse rests on it for about 0.15 seconds. Only its
  first 128 items are looked at, never on a network drive, and nothing that is only online is downloaded. They use the thumbnails there are, within the same
  limit of memory. The folder needs a picture of our own in two parts for this; folders with an icon of their own, like Documents, keep it and do not take part. It can be
  turned off in the settings. The details still come after 1 second.
- **The next picture is ready in the preview:** the one that follows in the direction last gone is read while the present one is looked at. One at a time, only while
  the pane is open, not over a network, not for files that are only online, and not while an arrow key is held.

### Milestone 7 in detail

Written by the hub. The person agreed to start with these: the safety rules below, the usual keys of File Explorer, and the full classic Windows
menu on a right click. The rest are sensible defaults; a better way is welcome, with the reason.

- **Selecting several items comes first**, since everything else works on them: Ctrl+click, Shift+click, Shift with the arrow keys, Ctrl+A, and a
  frame drawn with the mouse from an empty place. The number and total size of what is selected are shown. The preview is about the last one.
- **Keys as in File Explorer:** Ctrl+C, Ctrl+X, Ctrl+V, Ctrl+Z, Ctrl+Y, F2, Del, Shift+Del, Ctrl+Shift+N. Holding a key down never repeats a delete or paste.
- **Copy, move and delete** go through `IFileOperation`, on a thread of their own. Windows asks its own questions and shows its own progress. The
  explorer stays usable meanwhile, and closing it does not cut an operation off without asking.
- **The clipboard is shared** with File Explorer and other programs in both directions, with the difference between copying and cutting. What was cut looks faded.
- **Renaming happens in place**, on several lines like the name itself, with the part before the extension marked. A name that is taken or not allowed
  is explained and never lost. Several items at once can wait.
- **Dragging** works within a pane, to the other pane, tabs, folders, the sidebar and the path bar, and to and from other programs. As in Windows, it
  moves on the same drive and copies to another; Ctrl and Shift change that. What will happen, and where, is written at the mouse before letting go. Esc
  cancels, and a small slip of the mouse is not a drag.
- **Undo** knows what this window did. It never deletes for good without asking, and never overwrites: undoing a copy moves the copies to the Recycle Bin,
  undoing a delete brings the items back from there. When things have changed meanwhile, it says so and does nothing. Where there is no Recycle Bin, it asks
  whether to delete the copies permanently (decided by the person on 25 December 2026; before, it left them there).
- **The right-click menu** is the classic one with the entries of other programs, made by a helper process that is started on demand. Rename, delete,
  cut, copy and paste in it go through our own way, so that the same rules and undo hold. If the helper fails or takes long, there is a basic menu of our own.
- **On the Home page, Del never deletes files:** favourites there are only references. Drives and the folders of Windows cannot be deleted or renamed from it.
- **Afterwards** the new or renamed item is selected and in sight, a favourite that was renamed or moved here follows, and the other pane is up to date.
- **Before an operation** the preview and the thumbnails let go of the files it is about.

**Delivered in two parts.** 0.7.0 has everything up to and with undo; dragging and the right-click menu follow as the next version.

**For the part with dragging and the menu**, agreed with the person on 24 December 2026 after a look at Glint and Cajonera (see "Licences"):

- **Folders open while something is held over them.** Holding files over a folder for about 0.3 seconds (to be tuned by trying) opens a small panel with its
  subfolders, one of those the next panel, and so on. Letting go on a folder or on an empty place in a panel puts the files there. Only folders are listed, and the
  folder that would get the files is marked; no gap opens between the names, since they are sorted. A panel never moves once it is open and never covers the
  name of the folder it belongs to. It also works for files dragged from other programs. The disk is read by a worker, so a slow drive holds up nothing.
- **The words at the mouse** say what happens and where ("Move to Documents"). They are about the folder under the mouse at the moment of letting go, not the one before it.
- **Dragging starts at once, also with hundreds of files:** their folder is looked up once and each file by its name in it. Glint needed 630 ms
  for 500 files before and 20 ms after. If the button was let go meanwhile, no drag starts.
- **Whoever gives us files is told that we moved them ourselves**, so that it deletes nothing. What other programs hand over is checked before it is read.
- **Tabs that are scrolled out of sight** do not react to files held where they would be.
- **The menu knows its window**, since Microsoft Defender's entry is missing otherwise; this has to be tried with our helper process. Entries of apps from the
  Store (Notepad, Terminal) are not in the menu that Windows makes for a program and are added. The first menu took Glint 0.55 seconds, so it must not hold up the window.
- **A lost selection comes back:** when a click, an arrow key or Esc drops two or more selected items, Ctrl+Shift+A selects them again, less those that are gone.
- **A folder that was deleted or moved away** while it is shown: the pane goes to the nearest folder above it that still exists, and says so. This replaces the
  message of milestone 2. For a drive that is gone it stays This PC.

**How it was built (0.7.0)**

- **One module, `src/win/files.rs`, changes files.** It looks at every item again right before acting (still there, same kind, a name that
  Windows takes exactly), lets Windows act, and then looks at the disk to see what really happened: that decides what is shown and what can be undone.
  `tests/safety.rs` fails if other code calls anything that can change files.
- **What it refuses,** with the reason on screen: names that end in a dot or a space, since Windows would take another file for them; folders of Windows and the
  person's usual folders; a folder into itself; copying a link to a folder; and moving a link, or a folder with one in it, to another
  drive, because Windows would leave an empty folder in its place.
- **Undo keeps the last 50 steps** of this window, or 100,000 items, in memory only. Each remembers the number Windows gives a file, which stays the
  same when it is moved or renamed. Copies are only taken back while they are unchanged: names, sizes and times are compared, never the contents.
  After files were replaced or folders merged, undo says that it cannot.
- **The clipboard** is read and written by a worker of ours or in one short step. After a complete move it is emptied, as in File Explorer.
- **Before an operation** the preview, the watched folder and the thumbnails let go of what it is about.
- **Closing** during an operation waits for its end, and Windows is told so when it shuts down.
- **The window in which Windows shows progress and asks** crashed the program when it got a second Esc after the answer, seen when a drive
  was pulled out during a move. `src/win/progress.rs` hides it as soon as nothing is going on any more. While two operations run at
  once it stays visible until both are done, so there the crash may still be possible.

**0.7.0 on the test PC:** all nine steps work, also name clashes, merging a folder, a real USB stick (it asked before deleting), and copying to and from
File Explorer. Window 9.5 to 11.8 MB, graphics 13.6 to 15.1 MB, start to first picture 147 ms.

**0.7.1: one after the other, for now**

- **Decision of the person: "Yes, the second job can wait for now, later this will need to change."** So copying, moving, deleting and undoing go one
  after the other, which also keeps the crash above from happening. New names and new folders start at once. A message says that something waits.
- **Later several operations must run at the same time.** The likely way is a separate process for each, so that Windows shows a window for each and a crash
  in one does not end the explorer. The queue is only in `src/turns.rs` and the part "Starting" of `works.rs`, so that it can be replaced without touching `files.rs`.
- **What waits is fixed when the key is pressed:** the items, the folder they go to and what was on the clipboard, with the number Windows gives each file. When its
  turn comes all of that is compared, and if anything is another one, nothing is done and it says so. The question before deleting permanently also comes only then.
- **Esc cancels what waits last**, and so does Ctrl+Z when that was asked for last. If the last thing still goes on, Ctrl+Z waits for it and then undoes exactly that.
- **Fixed in deleting:** a file that takes the place of another while the program asks about a place without a Recycle Bin is not deleted; and what already went to the
  Recycle Bin can be undone whatever fails after that. The same holds for copies made in two steps.

- **Messages about a part (`src/outcome.rs`):** skipped, stopped and failed are told apart, and a failure is never hidden behind the others. When Windows
  only says that something was aborted after files in a folder were skipped, the message says that it can be either. What the person skipped in a window of
  Windows that told the reason (a file in use, for example) counts as skipped.
- **New items are only selected if no key and no click came since they were asked for** (found by a test; 0.7.0 moved the selection, so a Del at that
  moment would have been for the copied files).
- **An ending does not stand alone on a line** (`names.rs`) when there is an earlier place to break. 200,000 names take as long as before.

- **Tested on real Windows (0.7.1, acd7fe4):** all file tests, with keys pressed while 15,000 files are copied. The speed was compared with 0.7.0 one commit
  earlier (819057d; after it only the rule about the selection changed): no difference in start, drawing or memory. Windows tells skipping and stopping apart.
- **Not tested (0.7.1):** Ctrl+Z on an operation that is already going on, with real keys; a real failure in the middle of several items.

**0.7.2: when something does not work the first time**

The ideas came from the history of fixes of Glint (github.com/shadijhade/glint). No code was taken over.

- **The clipboard belongs to one program at a time** (`src/win/copying.rs`). What cannot be done at once waits in a queue: tries after 25, 50, 100 and then
  every 200 ms, 1.2 s in all (`src/tries.rs`), by a timer, so that the window goes on. Copying and pasting keep their order: a pasting only starts once
  the copying before it worked, and if that fails, all that waits is dropped and a message says so.
- **Nothing newer is overwritten or pasted by mistake.** What was on the clipboard is noted at the press of the key. If something else is there when it is free,
  nothing is done and it says so. Text that comes late is only cut or pasted if nothing else was pressed since.
- **An undo that fails stays the next one** if the reason may pass: in use, cancelled, no access, the place is taken, the folder it was in is missing. After
  a part was done, what still lies where it was is kept. All is compared again on each try. What is gone or has changed is given up, as before. After three
  tries in a row that did nothing, the step is given up, so that it never bars the way to older ones.
- **Notes about crashes** (`src/crash.rs`, written by `store.rs`): version, time, thread, place in the code and message, at most 32 KB, the newest kept. Whatever
  is in quotes or looks like a path is left out of the message. The preview helper may not write files, so it tells the window. If it ends without a word,
  for example in a codec, the code it ended with is noted. **Crashes of the window inside Windows code are not noted:** writing a file from a
  process in that state can hang or make it worse, and Windows itself notes the code and module (Event Viewer, Windows Logs, Application).
- **An open folder kept others from renaming the folders above it:** confirmed on real Windows ("Access is denied"). Our handle for live updates did that,
  although it shares everything. Now `Promise` in `folder.rs` asks for an opportunistic lock: Windows tells us when someone needs the folder closed, and we close it
  and look again. Others have to wait for that answer, so the lock is only held while the thread waits, also in the pause after a change. In the short
  moments in which it reads the folder, or while many files are written into it, renaming is refused as before. So it is on drives that do not offer such locks, such as some network drives.
- **Tested on real Windows (0.7.2, 879ed9a):** the clipboard held by another program for 0.5 to 2.5 seconds, a file in use while undoing, renaming above an open folder
  when it is quiet and right after a change, and crashes made on purpose. Before the fixes, the same tests failed with 0.7.1. Speed and memory were compared
  with 0.7.1 at 80786f4, which is the same program: no difference beyond chance.
- **Not tested (0.7.2):** clipboard managers that put back what was copied (then Ctrl+V directly after Ctrl+C may say that something else is there), Ctrl+Y that
  fails, with real keys, "Safely remove" after the folder was let go of and opened again, and renaming above an open folder on network drives and USB sticks.

**0.7.2 on the test PC** (75 Hz): start 123 ms, frame 1.92 ms, memory 14.4 MB, graphics 15.5 MB, gliding 4 of 306 frames missed, the longest 67 ms. All that was tried works,
also Ctrl+C directly followed by Ctrl+V. **Approved.** The person does not want the scrolling changed.

**0.7.3: dragging and the right-click menu.** The person wants both in one version.

- **Three parts:** `src/held.rs` has the rules and is tested without Windows (copy or move, what fits where, the place of a panel, when holding is long enough,
  what other programs hand over). `src/win/dragging.rs` decides what is under the mouse. `src/win/dropping.rs` talks to Windows and has the pieces from Glint.
  Whatever is let go becomes an ordinary operation in `works.rs`, with the same checks, questions, order and undo as pasting.
- **Dragging out:** a worker looks the files up; the window only starts to drag when that is done and the button is still down. We never delete an original
  because another program says that it moved it. From the Home page files can only be copied, since they are only shown there.
- **From other programs:** only files with a path are taken, not pictures of web pages or attachments of mails; Windows shows the sign for "no" there. They hear
  "nothing" after a move, so that they delete nothing. If their files are in a folder for temporary files, as with programs for archives, they are only told when the copying is over.
- **What letting go means is worked out again at that moment.** If the page moved, a tab opened or a panel came under a mouse that stood still less than
  0.4 seconds before, nothing is done and it says so.
- **Where nothing can be dropped:** Home, This PC, results of a search, a folder that is still being read, a folder in itself, and moving to where the files are
  already. Over a file, the folder it is in counts. Programs and shortcuts do not take files.
- **Times:** a list opens after 0.3 s, a tab after 0.6 s. All of this is in `held.rs`.
- **A click on one of several selected items** only counts when the button is let go, since it may be the beginning of a drag. This now also holds for Ctrl+click.
- **The menu** is made and shown by another process of the same program (`src/win/menu/maker.rs`), which starts when the right button goes down. It has the full rights of the
  person, unlike the helper for the preview, since the entries of other programs need them. What goes wrong in such an entry does not touch the window.
- **Which entries are ours** is decided by the names that Windows gives them, which are the same in every language (`src/menu.rs`). These are never run by Windows: delete, rename, cut, copy,
  paste, new folder, undo, redo, and opening a single folder. They come back to the window with nothing but their name, and are done with the items for which the menu was asked, through
  `works.rs` and `files.rs`. `tests/safety.rs` checks that entries are run in one place only and right after our own were sorted out.
- **All other entries are Windows or other programs acting on the click,** so our undo does not know them ("New, Text document", "Paste shortcut", "Extract here").
- **That process is never ended while an entry is at work,** not even when our window closes: a copy through "Send to" would be cut off. Otherwise it ends after a minute
  without use. If it does not answer within 2.5 seconds or fails, there is a simple menu of our own (`src/win/menu.rs`).
- **Entries of apps from the Store** (`store_apps.rs`) are read from their manifests, each asked on a thread of its own, and left out if they take more than a second longer than the rest.
- **The menu is dark when Windows is,** as in File Explorer. Windows has no official way for that, so it is asked for by the number of a function, in that process only. If that fails, it is light.
- **In the menu of an empty place** Windows only gives what programs, "New" and "Properties" add; the rest belongs to the window of File Explorer. Paste is therefore added by us. View, Sort by
  and Refresh are not there.
- **Tested on real Windows (0.7.3, 3a0931c):** about 300 checks in the file tests. Dragging: into folders, through the small lists, to tabs, the other pane and another drive, Ctrl, Shift, Esc, 800 files at
  once, to and from another program, files with the same name, and undo. The menu: all our own entries with undo, Shift+Delete, keys, Properties, New, a process that fails or ends, and a menu that is open
  while the window closes. The first menu came after 0.4 seconds, later ones after 0.04 to 0.16.
- **Compared with 0.7.2** in turns: start, reading and drawing the same, memory 0.2 to 0.3 MB more. The process of the menu takes 8 MB while it is there.
- **Not tested (0.7.3):** the dark menu, a program whose entries hang, entries of apps that only Windows 11 has, dragging with a real touchpad or between two monitors, and dragging to a
  browser or a mail program.
- **0.7.3 on the test PC** (25 December 2026): start 120 ms, frame 1.64 to 2.40 ms, memory 10.5 to 12.4 MB, graphics 12.5 to 19.4 MB, 0 of 71 frames missed. All dragging works (touchpad, both
  screens, browser or mail, sidebar, path, tabs, panes, File Explorer both ways), and so do the menu's entries (dark, Italian, WinRAR, 7-Zip, Defender, PowerRename, Send to), our own entries with
  undo, Ctrl+Shift+A, the nearest folder and the larger message. **One fault:** at 125% the menu opened too far from the mouse and was blurred.
- **0.7.4: scaling of the menu.** Its process had not told Windows that it follows the scaling of each screen, so Windows stretched the menu and its place. It does so first of all now. The pictures of
  entries from the Store have the size for the screen on which the menu opens. The helper for the preview has no windows and gets all sizes in real dots, so it stays as it is.
- **0.7.4: undo without a Recycle Bin.** What can go to the Recycle Bin goes there, and one question is about the rest. After a yes, the number, size and times of all of the rest are compared
  once more, and if any of it has changed, none of it is deleted. After a no the step stays, and that is not a failed try. What Ctrl+Z brought back from the Recycle Bin may be an original, so
  Ctrl+Y never offers to delete it for good: it stays, as before. What was deleted for good this way cannot be done again with Ctrl+Y.
- **0.7.4 on GitHub** (1e852df): all tests pass, at 100% and 125% in both directions. Compared with 0.7.3 in turns: drawing and memory the same; the start of a folder of 50,000 files 169 and 171 ms
  instead of 165 and 167, which is as much as reading the folder differed by chance.
- **Not tested (0.7.4):** two screens with different scaling at once, a real USB stick without a Recycle Bin or a drive of another computer (a share of the same machine stood in for them), and
  copies changed by another computer while the question is open.
- **0.7.4 on the test PC** (25 December 2026): all 11 steps work. The menu is at the mouse and sharp on the screen with 125% and the one with 100%, after moving the window between both, and near
  the lower edge; so is Properties. On a real USB stick: the question, Esc, OK, a new folder, and a changed copy that stays. In a folder with a Recycle Bin there is no question. **Approved.**
- **Wine** has no way to drag files out of a program with the calls we use, so only real Windows can tell.

**Measured on GitHub's Windows machines (0.7.0, 05ea331)**

- Compared with 0.6.0 by taking turns: start, reading a folder, drawing a frame and memory differ by no more than chance.
- Selecting all of 50,000 items: 0.2 ms, and drawn 16 to 18 ms later. Gathering their paths: 24 ms.
- 1,000 small files: 6.2 s to the Recycle Bin, 6.8 s back, 6.7 s to copy. In earlier runs about half of this was Windows itself, and the machines differ a lot.

**Not tested (0.7.0):** a network drive of another computer, files that need an administrator, the dialogs in Italian, and two large operations at once.

**What milestone 7 leaves open** (25 December 2026)

Everything in the list at the top is built. Three things differ from its words, or go less far:

- Closing during an operation does not ask. The window says that files are still being changed and closes when that is finished.
- Operations go one after the other, as the person decided for now (see 0.7.1). Several at the same time come after milestone 8.
- Renaming several items at once was allowed to wait and is planned for after milestone 8.

Not there:

- A right-click menu for the sidebar, the path bar and tabs.
- View, Sort by and Refresh in the menu of an empty place. The keys and buttons for them work.

Not explained: in one test run of many (51691777569, before 0.7.3), Ctrl+L did not open the path bar right after a new drive had appeared. It has not happened again. No cause was found in the code;
a key press lost on the test machine is likely but not proved.

Never tested, by us or on the test PC as far as reported:

- Drives of another computer: copying, undo and its question, a copy changed from there while the question is open, and renaming above an open folder.
- Files that need an administrator, and a real failure in the middle of several items.
- A program whose menu entries hang. Only a menu process that fails or ends was tried.
- Clipboard managers that put back what was copied, Ctrl+Y that fails, and Ctrl+Z on an operation that is already going on, with real keys.
- "Safely remove" after the folder on the drive was let go of and opened again.
- OneDrive: the test PC has none.

### Safety rules for milestone 7

- Delete goes to the Recycle Bin by default. Permanent delete always asks.
- Nothing is overwritten without asking.
- We never write our own copy or delete code.
- Undo needs our own history: Windows offers no public way to trigger File Explorer's undo.
- Automated tests run on real Windows, only in temporary folders: name conflicts, locked files, very long paths, full disk, cancelling halfway.
- Where there is no Recycle Bin (network drives, many USB sticks) or a file is too large for it, Windows deletes for good. This is always asked first, in words that say so.
- What an operation is about is fixed when it starts, as full paths. A list that changes, a new selection or a changed folder never alters it.
- Only one module may change files of the person, through Windows. A check in the build fails if another part of the program calls anything that can.
- Every automated test counts and compares all files around it before and after, not only those it is about.
- You try it on a test folder before using it on real files.

## Testing

| Where | Catches | Cannot tell us |
|---|---|---|
| Linux and Wine, every change | Build errors, logic bugs, layout (by screenshot) | Real speed, memory, right-click menu |
| GitHub's Windows machines, every version | Behaviour on real Windows, file-operation safety | How it feels, your graphics card |
| Your PC, every milestone | Speed, memory, feel, your installed apps | |

## Main risks

| Risk | Response |
|---|---|
| Right-click menu add-ons are unpredictable | Helper process; fall back to a basic menu |
| A small unsigned `.exe` triggers a SmartScreen or antivirus warning | Expected for new apps. Decided by the person on 30 December 2026: 0.8.12 comes without a signature. A signature would not take the warning away at once either (Microsoft: several weeks and hundreds of installs). If Comet is to be given to others, choose an open source licence first, then Certum (49 euros, shows the person's name) or SignPath (free, needs a released program with some reputation). Microsoft's service is not open to private persons in Italy |
| Screen readers cannot see a custom-drawn window | Needs separate work; not in version 1 unless required |
| Features slowly make it heavy | Re-measure speed and memory at every milestone |

## After milestone 8

Chosen by the person. "Open" and "Save as" come first, the order of the others is not fixed. Our own right-click menu moved to 0.8.6. "Glint" and "Cajonera" say whose way of doing it is worth a look first.

| What | How | Look at |
|---|---|---|
| **"Open" and "Save as" in other programs** | This program in place of the window of Windows. The first thing after 1.0. The window of Windows stays the real one underneath, and comes back whenever ours is late or fails, so that no program is ever kept from saving. Needs the program running in the background (0.8.6) | Glint's `file_dialog` |
| **Small files faster, second part** | Decided by the person on 1 January 2027: right after 1.0. Copying between SSDs and moving within a drive without Windows' engine, where it would ask nothing; 3 to 5 times as fast again as 0.8.19 when measured. With a switch in the settings, and all file tests both ways. Not for the Recycle Bin. Rules and numbers are under "For 0.8.19" | Glint's `copy_small.rs` and `move_by_rename.rs` |
| **Command search** | Every command with its key, and folders | |
| **Several operations at the same time** | Probably a separate process for each, see 0.7.1. A list of what is being done and what waits, with pause, resume, cancel, speed and time left | Glint's copy queue |
| **Renaming many files** | Names now and afterwards side by side while typing, clashes marked before anything happens, numbers and dates, and "type one new name and the rest follow". All or nothing, and one undo for all of it | Glint |
| **Color tags** | Kept with the file itself, so that they survive renaming, moving and other programs. USB sticks often cannot keep them that way and need a small hidden file in the folder. OneDrive and Dropbox do not carry them to other PCs; that has to be said | Glint's "marks" |
| **Folder sizes in the list** | Without a click, as a column. What is asked for one folder at a time comes in 0.8.8 | |
| **Instant folder sizes** | Only as an option, off by default: it needs a service in the background with administrator rights that keeps a list of all files. Glint reports 168 MB for a drive with 3 million files. The same list would make searching a whole drive instant | Glint's instant search |
| **Results by kind** | All, folders, pictures, videos and so on, above the results of a search. They are in the approved model; where they go is still to be asked | The model |
| **Archives: seen in the preview, and opened like folders** | Asked for by the person on 28 December 2026, as the first of the further previews. First what is in a ZIP, 7z or RAR, with names, sizes and folders, in the preview. Then going into one like into a folder, with tabs, path, back and search. Only for looking and copying out at first: nothing inside is changed, and what would change it is grey and says why. Files are taken out by the code of 0.8.6 with the same limits, into a folder for temporary files that is emptied. 7z and RAR need 7-Zip, as in 0.8.6, and say so without it. What is inside is read from the list in the archive, without unpacking it, where the kind allows that | Glint's `docs/archives.md` and `crates/glint-core/src/archive/` |
| **More kinds of files in the preview** | In the order the person gave on 28 December 2026: Word, Excel, PowerPoint; Markdown with its formatting; CSV as a table; then SVG as a picture, Photoshop, fonts, e-books (EPUB). Each is read in the helper with few rights, and none may make the start slower or need Office | Glint's previews |
| **Sending to devices nearby, with LocalSend** | Agreed by the person on 30 December 2026. "Send to a device" in the right-click menu lists the phones and PCs nearby that have LocalSend open; one is chosen, and the progress is shown as for a copy. This PC does not need LocalSend, the other device does. **Only sending:** receiving stays with LocalSend's own app, since it would keep the program running and listening. Nothing is looked for in the network before the entry is used. The protocol is public (version 2.2). LocalSend's own library in Rust brings many large ones along, so first try what Windows has for the network. To find out first: a receiver demands a certificate from the sender too, which has to be made and kept; whether the firewall asks when only looking for devices; and the certificate of the receiver has to match the fingerprint it gave. Bytween (first version of 14 December 2026, a protocol of its own) is only reached through "Send to" of Windows | [The protocol](https://github.com/localsend/protocol), and the client in LocalSend's `packages/core` (Apache 2.0) |
| **A lock on folders and files** | Agreed by the person on 31 December 2026, after 1.0. A lock that works only in Comet was too little for them, because other programs can still go in. So Windows itself refuses: locking puts a refusal for this person's account into the permissions of the folder or file, and unlocking takes out exactly that again. Unlocked with a code of 4 digits, or with the PIN or fingerprint of Windows, which also helps when the code is forgotten; after a few wrong codes one waits, longer each time. A lock on the icon, no thumbnail or preview, "Lock" and "Unlock" in the right-click menu. **It is no encryption, and Comet says so when the first one is locked:** whoever knows Windows well can take it out in the security settings, and another PC reads the disk. *Before anything is built,* try on Windows: that Windows Explorer, other programs, those run as administrator and searches are refused, that thumbnails Windows kept from before are not shown, and that the owner can always take the refusal out without an administrator. *Safety:* what was there before is noted before anything changes, and an interruption at any step can be put right; never the folders that Comet refuses to delete either (Windows, Program Files, the usual folders, whole drives); only on drives with permissions (NTFS); a folder that is synchronised or backed up gets a warning; removing Comet unlocks everything first, and lists what could not be. A way to unlock without Comet is written in the settings. The code is never kept as such | |
| **Archives with a password** | For what has to be really safe: make and open 7z archives with a password, encrypted by 7-Zip and not by anything of ours. A long password, and a clear word that without it the files are lost | |
| **BitLocker** | Asked for by the person on 31 December 2026, after 1.0. A lock on locked drives in the sidebar and on Home. A click opens the window of Windows for the password or the recovery key, and then the drive. In the right-click menu of a drive "Unlock" and Windows' own settings. Comet never sees a password, and does not encrypt, decrypt or change one. To be tried first: starting the entry `unlock-bde` of Windows from here, for which we found no documentation, and how a locked drive can be told without waiting for it | |
| **Your own commands** | Agreed by the person on 30 December 2026, in place of a store for plugins. A page in the settings: a name, a program with what it is given, and for which kinds of files or folders. It then stands in the right-click menu. The program is started directly, without a command prompt in between, so that a name of a file is never read as a command. Not run by itself, only at a click | Glint's commands in "Right-click menu" of its settings |
| **Photo timeline** | Much later. The pictures of a folder uncropped, by date, with a bar to jump to a month or year | Cajonera's Photos view |
| **Own "Properties" window** | Agreed by the person on 2 January 2027. In the colours of Comet, there at once, each part filled in as it comes: place, size, size on the disk, dates, what opens it, who signed it, who may do what, details of photos, videos and songs (codecs too), contents of a folder, several items together. "Read-only" and "Hidden" can be changed there. Drives, shortcuts and what we cannot read keep the window of Windows, which is always one button away | Glint 1.3.0: `properties.rs` |
| **Edit a text in the preview** | Agreed by the person on 2 January 2027. An option, off at first. "Edit" in the preview, Ctrl+S saves, and it asks before unsaved text is lost, also when Comet closes or Windows shuts down. Encoding, line ends, rights and streams stay. Written to a new file first, which then takes the place of the old one; what another program wrote meanwhile is never replaced without asking | Glint 1.3.0: `text_edit.rs` |
| **Copy the picture from the preview** | Agreed by the person on 2 January 2027. A button over a picture in the preview that copies the picture itself and not the file | Glint 1.3.0 |
| **Icon and colour for one folder** | Agreed by the person on 2 January 2027. Chosen in Comet, kept in the folder's `desktop.ini` as Windows does, so that it shows there too; with Ctrl+Z. Goes together with colour tags | Glint 1.3.0: `of_folder/giving.rs` |
| **Moving GIFs in the preview** | Agreed by the person on 2 January 2027. Only in the preview, only while it is seen, and still when Windows or the settings want no movement. A limit for memory with large ones | Glint 1.0 |
| **Five seconds back and on in a video or song** | Agreed by the person on 2 January 2027. Ctrl+Left and Ctrl+Right while the preview plays; the arrows alone go on choosing files | Glint 0.27 |
| **Sidebar as a strip of icons** | Agreed by the person on 2 January 2027. With a key and a button, and back again; names as a tooltip. Remembered | Glint 1.3.2: Alt+S |
| **Named, but not decided** | From the comparison with Glint 1.2.0 on 1 January 2027, to be asked about after 1.0: search by kind, size and date, and inside files; a large preview with Space; in the right-click menu where a file came from, who signed it and which program has it open; comparing the two panes; phones and cameras as places. From 1.3.0 on 2 January 2027: asking Everything for names and folder sizes, which helps most with whole drives. Advised against for now: only its version 1.5 can be asked, which was a beta then, and it has to run all the time. To be taken up if the person uses it. From Glint's wishes, same day: choosing one's own keys; deleting the originals after compressing, to the Recycle Bin and only once the archive was checked | Glint |

## Not in version 1

Previews of Office and other further kinds (after 1.0, see above), free pane splitting, cloud sync status, Git information, FTP, opening archives like folders (after 1.0, see above), plugins and a store for them (your own commands come instead, after 1.0).

## Licences

Files (MIT and MPL-2.0) is a reference for behaviour only; no code is copied. File Pilot is a speed benchmark, not a design to copy.

[Glint](https://github.com/shadijhade/glint) and [Cajonera](https://github.com/javicordero/cajonera) are both under the MIT licence. The person agreed to take over
pieces of Glint's code for dragging and the right-click menu. That was done in 0.7.3: `src/win/dropping.rs`, the place of the panels in `src/held.rs`, `src/win/menu/maker.rs`,
`src/win/menu/store_apps.rs`, and what manifests say in `src/menu.rs`; its notice is in `licences/glint.txt`, which has to be in every zip. For 0.8.5, `licences/lucide.txt` (ISC) and `licences/fluent-icons.txt` (MIT) are
in every zip too. Whatever is taken over keeps the copyright notice of its author in this repo, with a word on
which part it is, and is tested like our own. Ideas need no notice. Cajonera draws in another way, so only its ideas are of use.
Their figures for speed and memory are their own; none were measured here.
