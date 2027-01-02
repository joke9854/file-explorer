# Working on this project

A light, fast Windows file explorer in Rust. `PLAN.md` has the goals, decisions, milestones and
safety rules. Read it first, and keep it up to date when something is decided or measured.
`DESIGN.md` says how everything looks and behaves, with a working model in `design/prototype/index.html` that the person approved.
Both only change when the person agrees. `PRODUCT.md` says who it is for.

## The person you work for

- Reads code but does not write it. Explain in plain words, and ask only what you cannot decide.
- Uses Windows 11 on a laptop with 8 GB of RAM and built-in graphics, plus a 24-inch monitor.
- Cares most about speed, low memory use and multiline file names.
- Gets each version as a **zip** sent in the chat: a bare `.exe` could not be downloaded.

## How work is organised

- One session is the hub: it starts the others, reviews and merges. Each milestone has its own
  session and its own branch, `milestone-N`.
- Push to your branch only. `main` always holds a version that works; the hub merges after the
  person has tried the new one. No pull requests unless they ask.
- Version tags cannot be pushed from cloud sessions (HTTP 403). Do not try to work around it.

## Versions

- The number is 0.MILESTONE.FIX, and 1.0.0 when milestone 8 is done. `version` in `Cargo.toml` is its
  only source; run a build afterwards so that `Cargo.lock` follows.
- Every program given to the person gets a new number. Never give the same number twice.
- `CHANGELOG.md` says in plain words what is new, newest first, with the commit of each version. A
  commit cannot contain its own code, so add that with the next change.
- Zips are named `file-explorer-<version>.zip`, from 0.8.5 on `comet-<version>.zip`.

## Rules for the code

- Logic that does not need Windows goes in `src/` with tests. Everything that does goes in `src/win/`.
- Few dependencies: ask before adding one.
- **Only `src/win/files.rs` may create, change, move or delete files of the person**, and only by asking Windows to
  (`IFileOperation`). Exceptions: emptying the Recycle Bin, writing a new file under a name that is free (`write_new`), the mark of the internet on a file (`take_mark`, `put_mark`), whether something is hidden (`mark_hidden`), and renaming something whose name ends with a dot or a space (`change_name`), because `IFileOperation` would take another file for it. It is called only from `src/win/works.rs`, for something the person just did. `tests/safety.rs` fails if other
  code calls anything that can change files. The only exception is `store.rs`: the app's own settings file and its notes about crashes, which never lie among user files.
- **`src/win/archiver.rs` writes too, but only in a new hidden folder that it makes itself,** in a process of its own. `files.rs` moves what is finished to its place. `tests/safety.rs` lists every line there that changes files; whoever changes that list has to look whether it
  still stays in its folder. How a left-over folder is known to be ours is in "Rules for the archive part" in `PLAN.md`.
- **`src/win/installer.rs` puts the program itself in its place and removes it:** only files with the fixed names in its `Places`, a folder only when it is empty, and it stops where a link is in the way.
  `tests/safety.rs` lists every line there that changes files, too. Old copies from a zip are never deleted.
- The rules for changing files are in "Safety rules for milestone 7" in `PLAN.md`. When a case is unclear, it does nothing and says so on screen.
- **Only `src/win/in_place.rs` may write to the registry**, only for this person, and so that switching off puts back what was there (`tests/safety.rs` looks). Never try that in the real places outside of GitHub's machines: `FILE_EXPLORER_TEST_REGISTRY` names another key.
- Nothing slow on the window's thread: no disk, network or shell calls. Use a worker, drop results
  that are no longer wanted, and stop work when the folder changes.
- Browsing must never open the contents of a file that is only online (OneDrive and similar), because
  that downloads it. `has_own_icon` in `listing.rs` has the attributes to look for.
- Memory use must not grow with the number of files beyond the compact list in `Listing`.
  Prepare text and pictures only for items near the screen, and cap every cache.
- Icon and text sizes will become options (milestone 8): use the constants in `grid.rs` and `frame.rs`,
  and do not write such sizes anywhere else.
- Every text shown to the person is in `src/words.rs`, in English and Italian side by side, and nowhere else (`tests/safety.rs` looks). Only the box
  with figures (F12) and notes about crashes stay in English. `FILE_EXPLORER_TEST_LANGUAGE=it`, or `SAYS=it` with `scripts/wine.sh`, shows it in Italian.
- Sizes are in 1/96 inch units; text must be sharp at any scaling, on every monitor.
- No warnings: `cargo fmt --check` and `cargo clippy --all-targets -- -D warnings`, the latter also
  with `--target x86_64-pc-windows-gnu` when not on Windows.

## Traps already met

- `window_proc` can be entered again while the app is in use. `with_app` returns `None` then, so do
  not call `SetWindowPos` or anything else that sends messages while expecting them to be handled.
- Dragging, the snap menu and the window menu depend on the answer to `WM_NCHITTEST`. Mouse messages on
  the three window buttons are `WM_NC...` ones, not the usual ones.
- Tests must pass `--settings <file>`, or they change the tabs of whoever runs them. `--bench` never writes.
- While a page glides, `WM_PAINT` must not draw: it shows the same place again and costs a refresh of the
  screen. The main loop leaves it out and `animate` draws; loops of Windows itself (menus, moving) still do.
- Release graphics objects in `WM_DESTROY`. Left until process exit, they crash on real Windows.
- Memory of dropped Direct2D bitmaps comes back 3 to 4 seconds later. Measured sooner, it looks like a leak.
- Wine does not know `HitTestTextPosition`; caret positions come from cluster widths instead.
- Speed on GitHub machines varies twofold: compare two versions by taking turns in one run,
  with one of them twice to see what is chance (reading a folder has differed by 60 ms for no reason).
  `scripts/compare.ps1` does that against `main` when a commit message contains `[compare]`, or against
  another version with `[compare <commit>]`, written in full, or two with `[compare <commit> <older commit>]`. `[compare photos 72 <commit>]` compares
  thumbnails in tiles of 72, and `[compare photos opening 72 <commit>]` opening a folder of new photos and going to its end. One of the photos and one without can be in the same message.
- Windows keeps thumbnails of 48, 96, 256 and 768 pixels and gives the next larger one. Tiles of 128 have always got
  those of 256, so measure tiles of 72 as well.
- The list of a folder tells the times of folders in it late. Tests that compare times must ask each folder itself.
- Even a handle that shares everything keeps others from renaming the folders above it. `Promise` in `folder.rs` gives it up when Windows asks. While it is held,
  others wait for the answer: never do anything slow then.
- After its own operations the program reads the folder again from the beginning, while a change from outside is only taken in. Whatever has to happen when files come or go must be tested with "New folder" and "Delete" of the program too.
- The clipboard can be held by another program at any moment. Go through `copying.rs`, which tries again and keeps the order.
- DirectWrite only breaks lines at spaces, so `names.rs` decides the breaks.
- Files for the preview pane are opened by a helper process with few rights (`src/win/helper.rs`). Whatever only it needs of Windows is loaded
  through `helper::function`: linked the usual way, it would make every start of the window slower.
- While a video is paused, Media Foundation does not announce the new frame after moving in it. `SEEKED` is the sign to fetch it.
- The window that Windows opens by itself on GitHub's small screen is less than 860 wide, where the design has no preview. Tests of the preview must set the size first, or they measure nothing.
- What a frame asks workers for is also collected before `Renderer::draw`, while the preview is laid out, so drawing must not clear `wants`.
- A typical frame says nothing about single slow ones. Look at "late" in the measurements as well.
- While Windows changes files, it brings its own window to the front, a quarter of a second or more before it can be seen, and it would get the keys. `keep_keys` in `progress.rs` takes the front back.
  About 15 ms remain in which a key can still be lost, so tests that send keys at once after Del can fail by chance.
- When the progress window can be seen, Space presses "Pause" in it. `guard` in `progress.rs` keeps out what belongs to typing that began in our window.
- Releasing Alt or F10 makes Windows send `SC_KEYMENU`, and it then waits in a loop of its own, takes the next key and stops our drawing. Both windows refuse it.
- Once in about 150 times a message box of Windows ignored Esc for as long as it was open, while Enter worked. Our own questions are a window of our own since 0.8.14 (`question.rs`). A worker asks through
  `question::ask`, which waits; the window's thread must never wait for an answer. Cancel is chosen at first, so tests say yes with `{LEFT}{ENTER}`.
- Emptying the Recycle Bin is tested only with that of the small drive of the tests: `FILE_EXPLORER_TEST_BIN=V:\` lets the program neither look at nor empty another one.
- **Paths in a Recycle Bin (`$R…`) are for reading only.** `leaves_bin_alone` in `files.rs` is the one place that refuses them, as what is changed and as where to; only restoring, deleting for good, emptying and undoing may. Notes (`$I…`) are never written or deleted by us, also when Windows leaves one behind.
- What renews an open menu when something has come (`renew_menu`) is only for menus with a number (`ticket`). Those of the sidebar, tabs and the path have none and would become a menu for files.
- On the page of the Recycle Bin `path(i)` is the real `$R…` path and `name(i)` the name it had. Whatever shows a name or finds out a type must use the second, and whatever reads the file the first.
- On build 26100 the questions and the progress of Windows stay light, whatever a program asks for; only menus come dark. `[look dark]` takes pictures of all of them. Newer builds may differ.
- Looking up many files for the shell by their whole paths is slow, 1 to 3 ms each. Within an operation go through `Finder` in `files.rs`.
- Deleting thousands of files in a test can stop with a question of Windows, "The file exists" (0x80070050), when a random name in the bin is taken. That is chance and not a fault of ours.
- `SHCreateItemFromParsingName` refuses paths with forward slashes.
- `$env:X = $null` or an empty value leaves the variable there in the PowerShell of GitHub. Use `Remove-Item env:X`, and compare with `1` in the program.
- Refreshing can come at any moment (a drive, a notification) and must leave alone what is being typed.
- After undoing, the files are where they were well before the program is told so. A second Ctrl+Z before that is refused.
- GitHub machines have no sound device and no graphics card. `FILE_EXPLORER_TEST_CARD=1` tries the way of videos with a card.
- `IFileOperation` often says that all went well after Cancel, and tells of a folder it stopped in the middle of as done. Look at what is where afterwards.
- The window in which Windows shows copying and asks about it stays for a moment after the answer. Another key in it then crashes the
  whole program, so `progress.rs` hides it as soon as the operation is over.
- Some tests in `src/` are only built for Windows, so `cargo test` here says nothing about them. `cargo test --lib --target x86_64-pc-windows-gnu --no-run` and running the result in Wine does.
- The shell writes paths of more than 260 characters with short names (`AFOLDE~1`). `path_of` in `files.rs` gives the real ones.
- Moving a folder to another drive, Windows puts empty folders in the place of the links in it. That is refused.
- Names of functions in PowerShell do not care about capitals: a function `DiskPart` that calls `diskpart` calls itself.
- Dragging has a loop of its own inside Windows, and asking for what is dragged can let messages through. So `dropping.rs` asks Windows outside of `with_app`, and nothing else may.
- The process for the right-click menu must never be ended while an entry runs in it (only installing and removing do, after a clear yes), and must not get into a job object: programs that were started from the menu would end with it.
- `Item` paths that are not `guard::exact` must not reach the shell: Windows would take another file for them.
- `IShellWindows::RegisterPending` needs the thread of the window, not of the caller. Otherwise "Show in folder" of other programs hangs for 20 seconds, even after our window is closed.
- Downloads, Documents and the like have two names (ID lists) inside of Windows, and `SHParseDisplayName` gives another one than browsers use. Windows does not see that both mean the same, so our window is entered under both. `[look shown]` tries it with Edge and Chrome themselves.
- The list of windows for "Show in folder" belongs to Windows Explorer and is lost when that ends. `shown.rs` enters the window again at `TaskbarCreated`. `[look explorer]` ends Explorer and tries what still works.
- **Only `src/win/keys.rs` may see keys that are typed into other programs,** only for Win+E, only in the process that waits and only while its switch is on. It keeps and writes nothing (`tests/safety.rs` looks). Every key waits for it, so nothing slow may happen on its thread.
- New builds of Windows open their own Explorer with Win+E whatever the registry says, PC by PC. GitHub's machines do not, so a green test of the entry says nothing about the person's PC.
- When a window has not answered for some seconds, Windows puts one of its own (process `dwm`) in its place. While that is in front, no key that a test sends arrives anywhere, not even Win+R. `Arrives` in `files-system.ps1` tells. Keyboards are not concerned.
- Wine lets a program open a read-only file for writing as if it were not. Real Windows refuses, so a test that makes a file read-only to have something fail later fails earlier there.
- An entry for Win+E or folders that names a program that is gone makes Windows open nothing at all, not its own Explorer. Comparing the registry does not show that: press Win+E and open a folder after everything that gives entries back.
- Not every process of ours has a window: `part` in `installer.rs` tells what each is there for. Whoever adds another kind adds it there.
- A process holds its working folder open and hands it on to all it starts. `run` in `mod.rs` leaves it first of all (`leave_folder`), after paths of the command line were made whole. Nothing may use a path that is not whole after that.
- Only `FileProcessIdsUsingFileInformation` names who holds a folder; the Restart Manager refuses folders. It answers for exactly that item and nothing in it, so `busy.rs` walks. Wine does not know it: the list there always says that Windows does not tell.
- Another program, a browser, is called Comet too, with the same `comet.exe` and `Comet.lnk`. `is_comet` in `installer.rs` tells them apart.
- Whatever is drawn over the title bar needs its place in `title_hit` as well. Otherwise Windows takes a click there for one on the title: a tall menu closed without doing anything.
- Every process of ours with a window must call `follow_scaling` first of all. Without it Windows stretches its windows and takes real places for unscaled ones, which only shows on a screen with scaling.
- A process that starts while a mouse button is down takes it for down until a mouse message reaches it, and its menus then ignore Esc and all other keys. `forget_released_keys` in `maker.rs` sets that right.
- On GitHub the console that runs the job lies beside our window. A click there stops the whole job without a word, so tests click through `Button` in `files-shared.ps1`, which looks first.
- Wine cannot drag files out of our window (`BindToHandler` and `SHDoDragDrop` are missing there). Dragging is tested by `scripts/files-drag.ps1`.
- Windows remembers that a thumbnail failed and then answers "could not" without trying. Only `WTS_FORCEEXTRACTION` has it made again.
- `try-*.ps1` run inside `try.ps1` and share its variables: `$before` there is what the safety check at the end of a part compares with.
- `SystemParametersInfo` in tests needs 3 as its last number, or nobody is told of the change.
- 7-Zip gets names in a list in UTF-16 and in quotes: some versions refuse emoji in UTF-8, and spaces at the ends get lost. Only its code 0 is success.
- Wine cannot move files with `IFileOperation`, so there the last step of every archive fails. Everything before it can be tried in Wine, also with a `7z.exe` in `Program Files\7-Zip` of its prefix.
- Wine hides real bugs and its speed and memory mean nothing. Trust only the Windows build.

## Checking your work

1. `cargo test`.
2. `scripts/wine.sh` runs the program here and takes pictures; look at them.
3. Builds cost the person: they once used up all minutes of a month. Collect several changes before pushing, never push only to see
   what happens while a build is running, and test here first what can be tested here. A new push stops the build of the one before,
   and changes of only `.md` files start none.
4. Whatever changes files is tested by `scripts/files.ps1`, in six jobs of its own that run only when the commit message says `[files]`, or
   `[files module]`, `[files window]`, `[files drag]`, `[files menu]`, `[files archives]` or `[files system]` (installing, and things of an administrator) for one, or `[files drag menu]`, `[files menu archives]` or `[files module archives]` for these two. Any other combination runs all six. A version for the person needs all, and `[compare]` once at the end. These tests may only work in the
   new temporary folder they make, and never empty the Recycle Bin. Only `[files system]` uses the real places, because GitHub's machines are thrown away afterwards; never run it elsewhere.
5. Every push that changes more than notes is built, tested, photographed and measured on real Windows by
   `scripts/try.ps1`. Extend that script for new features. To read the result:

   ```sh
   R=repos/joke9854/file-explorer
   gh api $R/commits/$(git rev-parse HEAD)/check-runs --jq '.check_runs[]|"\(.id) \(.status) \(.conclusion)"'
   gh api $R/check-runs/<id>/annotations --jq '.[].message'      # measurements
   gh api $R/actions/jobs/<id>/logs                              # full log
   gh api $R/actions/artifacts --jq '.artifacts[]|"\(.id) \(.workflow_run.head_sha)"'
   gh api $R/actions/artifacts/<id>/zip > build.zip              # program, picture, measurements
   ```

   Give the person only a program that passed there.
