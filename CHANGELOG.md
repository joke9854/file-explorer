# Versions

Newest first. The number is 0.MILESTONE.FIX; 1.0.0 comes when milestone 8 is done.
The code in brackets is the commit it was built from.

## 0.8.21 (07634db): your own right-click menu, and Alt+Enter

- **Choose the rows of the right-click menu.** In the settings, page "Right-click menu", there is now a list for files, one for folders and one for the empty place in a folder. Each row has a switch, and another place by dragging it, with its arrows or with Alt+Shift+Up and Down. A button brings a list back to how it was. Nothing changes until you change something.
- What is switched off still works with its key. "Menu of Windows" is always there, so that nothing gets out of reach. What other programs add stays together and can be moved as one; which of them are shown is chosen on the same page under "Programs", and those can be dragged now too.
- **Alt+Enter opens "Properties"** of what is selected, of the folder itself when nothing is, and of a place in the sidebar when the keyboard is there.

## 0.8.20 (2e37c5e): what keeps a file or folder busy

- **Comet no longer keeps the folder busy from which it was started.** After "Open Comet" in the window that installs it, the unpacked folder could not be deleted until all of Comet was closed, not even the part beside the clock. The same went for a stick or any other folder it was started from.
- **"Who is using it?" in the right-click menu** of files and folders. It names the programs that have the item, or something in the folder, in use, and what that is. "Go to its window" shows the program, and "Close" asks it to close, as the cross of its window does, so it can still ask about work that is not saved. Comet never ends a program by force. In very large folders it stops after a few seconds and says so, and it says when Windows does not tell.
- **When something could not be deleted, moved or renamed because it is in use,** the message of Comet names the program and has a button that opens the same list.
- **"Hide" and "Show again" in the right-click menu** of files and folders, one or several. Hidden items leave the list unless hidden files are shown (Ctrl+H). A message says so, with "Undo", and Ctrl+Z works both ways. With a folder that is not empty, Comet asks whether only the folder is meant or everything inside too. That can be stopped with Esc, and Ctrl+Z changes back exactly what was changed.

## 0.8.19 (6591df7): many files faster

- **Copying, moving and deleting many files at once takes less time, and so does undoing it.** Comet looked up every file and its target by the whole path before Windows could begin. Now it does so within the folder. Windows does the work itself as before.
- **"Put in a new folder" on some servers and drives** said that it could not be undone, did nothing and left an empty folder behind. Now it does it there too, only without Ctrl+Z.

## 0.8.18 (439d2a8): repairs and small additions

- **A double click on the Recycle Bin on the desktop opens Comet.** This is a switch of its own in the settings, page "Windows". "Use as the main file explorer" turns it on too; if you had that on before, turn it on once more to add it. "Open" in the right-click menu of the icon still shows the window of Windows. Switched off, or when Comet is removed, all is as before.
- **Folders that some programs still opened in Windows Explorer** can open in Comet: a new switch in the settings, page "Windows", "Also when a program asks Windows to “open” it". It is off at first, also with "Use as the main file explorer", because "Open" in the right-click menu of Windows Explorer then leads to Comet too.
- **Dragging out of a window that lies behind another one.** Comet now stays behind while you hold the button on a file, so it no longer covers the place where the file is to go. Let go without dragging, it comes to the front.
- **Names that end with a dot or a space** can be renamed in Comet, with F2, and Ctrl+Z takes it back. Windows itself drops the dot and takes another file for it, so copying, moving and deleting stay refused, and the message now says that renaming helps.
- **The preview says when Windows cannot play the sound of a video,** for example Dolby or DTS, for which newer versions of Windows 11 have nothing. Before, such a video was silent without a word. If a video does not play at all, the preview names what is missing, such as HEVC.
- **Folders open at once more often.** Comet already read the folder under the mouse in advance. Now it also does so with the first click and where the arrow keys stop.
- **More under "New".** Besides "New folder" there is "Text document", and then what the programs on the PC offer for new files, such as documents of Word. In the "New" button and in the right-click menu. The name is open for typing at once, and Ctrl+Z takes the new file away again. Entries that would start a program are left out; they are still in the menu of Windows.
- **Put in a new folder.** F7, or "Put in a new folder" in the right-click menu, puts what is selected in a new folder beside it. It is named after what the names have in common, otherwise "New folder", and the name is open for typing. One Ctrl+Z undoes all of it, the new name too.
- **Paste a picture or a text as a file.** When there are no files on the clipboard, Ctrl+V makes a PNG of a picture, such as a screenshot, and a `.txt` of a text. The name has the date and the time and is open for typing. Nothing is ever replaced, and Ctrl+Z takes the file away again.
- **While you type a path, Comet suggests the folders that begin so,** in a list below it. The arrows choose one, Tab takes it over and goes on inside it, Enter goes there, Esc closes the list. Nothing of a PC in the network is asked for before the name of its share is typed out.
- **Scrolling with the middle button.** Press it on a file or an empty place and move the mouse: the view goes that way, faster the farther away. Let go without moving, and it goes on until the next click, Esc or the wheel. On a folder a click still opens a new tab.
- **Unblock.** Windows marks files from the internet and is careful with them, for example with a warning at every start. The right-click menu of such files now has "Unblock", with their number if there are several. It takes off only that mark, and Ctrl+Z puts it back.
- **Thumbnails of large photos come sooner.** Where a camera has saved a smaller picture in the photo, or saved it so that it can be read step by step, Comet makes the thumbnail from that part: 3 to 29 times as fast as before with photos of 12 to 45 million pixels. Photos without such a part, or changed since, or with unusual colours are done by Windows as before.

## 0.8.17 (e2428ca): icons, and a name as in Windows

- **The icons in the sidebar are a little bigger,** and a plain folder now looks as large as the others.
- **A tab, and the title of a pane, show the icon of the place** in Desktop, Downloads, Documents, Pictures, Music and Videos, the same as in the sidebar. Folders inside them keep the icon of a folder.
- **The tab of the Recycle Bin** shows whether something is in it, as the sidebar does. Before, it always looked empty.
- **"Where it was" is now called "Original location",** as in Windows Explorer.

## 0.8.16 (81d9025): the Recycle Bin in Comet

- **A click on "Recycle Bin" opens it in Comet,** in a tab or beside a folder, no longer in the window of Windows. It shows the deleted files of all drives together, under the names they had, with where they were and when they were deleted, the latest first. Pictures, the preview, searching by name, order and groups work as in a folder. The window of Windows is still there: right click on it in the sidebar, "Open in Windows Explorer".
- **Restore** puts files back where they were: with the button at the top left, or with a right click. If the folder is gone, it is made again. If something else has the name now, Comet asks whether to put the file beside it with a number; nothing is ever replaced. Ctrl+Z takes them back into the Recycle Bin. You can also drag them to another folder in Comet, or cut and paste them.
- **Del there deletes permanently.** Comet says how many files and how much, and asks first; Enter means Cancel until you choose OK. This cannot be undone.
- **A menu that changed by itself:** a right click in the sidebar, on a tab or on the path in the first moments after starting could turn into a menu for files. It stays what it is now.
- Files in the Recycle Bin cannot be opened, renamed or copied: Comet says that they have to be restored first. Nor can they be dragged to other programs.

## 0.8.15 (97f3a81): columns of your choice

- **A right click on the titles of the columns** opens a menu: fit this column or all, and choose which columns there are. New are created, length, dimensions, date taken, artist, album, title and frame rate. The same is under "Columns" in the menu with three dots, for the keyboard.
- **"Order by" and "Group by" offer these too,** where a folder has photos, videos or music. To put a folder in such an order Comet has to look into every file. Until that is done the files stay as they are, and the bottom line says how far it is. Files that do not say anything come last.
- **Each folder keeps its own columns, widths, order and groups.** All others have the standard view. "Use the standard view", in the menu of the titles, of an empty place and of the order, lets a folder forget its own; "Use these columns in all folders", in the menu of the titles, makes those of the open folder the standard, and Ctrl+Z takes that back; the settings, page "Order and view", can do that for all. Comet remembers up to 1,000 folders, and takes it along when you rename or move a folder in Comet.
- Nothing is read from your files unless you choose such a column, order or group. Files that are only online are never fetched for it.

## 0.8.14 (8ab3dd7): boxes for selecting, and the Recycle Bin

- **Boxes to select several files without Ctrl.** A file under the mouse shows a small box at its top left, in the list before its picture. A click on it adds the file to what is selected or takes it out, and everything else stays selected. With Shift it selects up to there. The settings, page "Mouse and preview", have a switch for it.
- **The Recycle Bin is in the sidebar,** below Videos. Its icon shows whether something is in it. You can drop files on it, which is the same as the key Del, also with Ctrl+Z. A click opens it in the window of Windows. With a right click you can empty it; Comet says how much will be gone for good, and asks first.
- **Comet's own questions look like Comet,** dark when Comet is dark. Enter means Cancel until you choose OK, now also in the settings, page "Windows".
- **The menu of Windows is dark or light as Comet is,** also when Windows itself is set to the other one. The questions and the progress that Windows shows while it copies, "Properties", and the boxes for installing are still those of Windows, and stayed light where we tried them.
- **"Use as the main file explorer"** now says that it does not turn on catching Win+E.
- **After deleting something permanently** the message no longer offers "Undo", because it cannot be undone.
- **Win+E:** if you let go of the E while another window had just come to the front, the next Win+E works all the same.

## 0.8.13 (4bc648b): removing works, and leaves Windows as it was

- **Removing no longer stops because "Comet is still running".** Most likely, but not proven, that was the part of Comet that shows the right-click menu: entries of other programs can keep it running without a window. Now Comet ends its own helpers by itself, and asks before it ends that one. If something else is still running, it says what.
- **When Comet cannot be removed, nothing changes:** Win+E and folders still open Comet, and the icon beside the clock is back.
- **Win+E and folders** open Windows Explorer after you switch them off or remove Comet, also if another program that was used for that before Comet is gone by now. Then nothing opened. If another program takes over Win+E while Comet has it, Comet leaves its entry whole; before, it removed a part of it, and Win+E opened Windows Explorer. Until Win+E has worked once, the page “Windows” in the settings says what may be in the way, also if it is switched off in Windows.
- **Win+E where Windows opens its own Explorer all the same:** some new versions of Windows do that whatever is set. For them the page “Windows” has a new switch, “Catch Win+E while waiting beside the clock”. It is off until you turn it on, and needs “Win+E opens this program” and “Keep running when the window is closed”. For this, Windows shows Comet every key that is pressed; Comet only looks for Win+E and keeps nothing. Some antivirus programs or games may not like that. In programs that run as administrator, Win+E stays as Windows has it.
- **If installing or removing fails, a short note stays on your PC,** in the file `crashes.txt` beside the settings: what still ran, and what Win+E led to. It has no names of files in it and is sent nowhere.
- **The Start menu:** if a shortcut to an older copy of Comet is there already, it now leads to the installed one. If Comet cannot be put there, the message says why.
- **The title "Size" stands at the left of its column,** like the other titles.

## 0.8.12 (e936359): installing, and what you found in 0.8.11

- **In the list, the highlight ends with the last column,** and so does what you can drag. Right of it a selection frame begins. As long as the names take all the room, nothing changes.
- **When something must stay as it is, the message says why:** it is a drive, one of the usual folders of Windows, contains one of them, or lies in the folder of Windows. It names that folder.
- **What lies in `Program Files` can be deleted, moved and renamed now, after a question.** The two folders themselves stay as they are, and so does everything in the folder of Windows.
- **Comet can be installed.** Start `comet-setup.exe` from the zip: it asks, and then Comet is in the Start menu and in "Installed apps" of Windows. It is only for you and needs no administrator. A newer one simply goes over it, and your settings stay.
  If Windows opened folders with a copy from a zip, it uses the installed one from then on, and you can delete the old folder. Removing puts everything back that the page "Windows" had changed; your settings go only if you tick that.
  Without installing, `comet.exe` works as before.
- **Pictures that arrive while you scroll** are taken over a few at a time, so that less of a frame goes to them.
- **Comet's way of loading pictures is gone,** as you decided, and with it its row in the settings. The movement still has both.
- **Our own words in menus are never cut,** also with the largest text.

## 0.8.11 (f5dba74): what you chose after trying 0.8.10

- **Movement and loading pictures as in Glint are the usual way now.** Comet's stay as choices in the settings, page "Look". If you had chosen something other than Comet's, it stays. Comet's was the usual one before, so whoever wants it back has to choose it once more.
- **The quiet grey tile is there with Glint's loading too,** instead of the bright icons, until the picture comes.
- **New and deleted files glide into place, in the grid too.** After "New folder" and "Delete" in the program itself nothing moved before; only changes from outside did. In the grid the others go along their row, and what leaves a row at one end comes in at the end of the next. It works with groups as well.
- **What is highlighted is what you can drag.** In the grid the highlight is only as high as the picture and the name, and you can drag from anywhere in it. Outside of it a selection frame begins. In the list a selected row can be dragged from anywhere, another one by its picture and name.
- **From the grid to the list, only the pictures fly.** The names and columns are in their places at once.
- **Folding and opening groups** costs less to draw.
- **Menus are narrower.** Very long names of other programs end in "…".
- **Comet's own loading** makes more pictures at a time while you scroll, on PCs with more than 9 logical processors.

## 0.8.10 (cecbf3d): movement and pictures as in Glint, to compare

Both are choices in the settings, page "Look". They work at once, and Comet stays as it was until you choose something else.

- **Movement: Off, Comet or Glint.** With Glint:
  - Between list and grid, each picture flies from its old place to its new one.
  - Another size of pictures grows out of the old one, around the mouse. Where there is no larger or smaller size, the page gives a little and comes back.
  - Another tab grows a little and fades in, instead of coming from the side.
  - When up to eight files come or go in the list, the others glide to their places.
  - The picture below the mouse is a little larger, and a little smaller while the button is down.
  - Menus, messages, questions and the card grow into their places, and fade when they go.
  - A row that you select gets its colour little by little.
- **Kind of movement,** only with Glint: Quick, Usual, Slow, or Springy, which goes a little past its place and comes back.
- **Loading pictures: Comet or Glint.** With Glint the icon is there until the picture comes, what Windows has ready comes first, and fewer new ones are made at the same time.
- **The box with figures (F12)** says which of them are on, and for the folder opened last how long it took until the first picture and until all of them were there.
- **Mended:** after Shift+F10 or the Alt key alone, the next key was lost. So Esc closed the right-click menu only the second time.
- **Mended:** once in a while Esc did not close the question before deleting for good. Now it always means no.
- **Mended:** after Windows Explorer was ended and had started again, "Show in folder" of other programs opened one more window each time instead of using the open one.

## 0.8.9 (9345ab7): one look for all folders, and counting that goes on

- **All folders look the same.** Camera Roll, Screenshots, Program Files, Users and others had the yellow folder of Windows, because Windows marks them the same way as folders with an icon of their own. Now only a folder whose icon really is another one keeps it.
- **Icons of programs and documents are smaller in the grid,** at most as wide as a folder, and stand on the same line. Thumbnails keep their full size, and the list and Home are as before.
- **Counting goes on.** The size of a folder that you selected or opened is counted to its end, also while you are in another tab or at another folder; what you look at comes first. If the mouse only rested on a folder, counting stops, but goes on from there when you come back within three minutes. When the window is minimised it rests, and goes on afterwards.
- **"Show more"** below what takes the most space opens up to 100 lines, and "Show less" closes them. The whole preview of a folder can be scrolled. With the keys: Tab goes to the button, Enter presses it, and the arrows and Page up and down scroll.
- **The line "Hidden files"** can be switched off in the settings, page "Files". The size of the folder stays the same.
- **Ctrl+Z for sizes too.** Changing the size, the order, the view or the sidebar can be undone like everything else, also when the message is gone or another folder is open, and Ctrl+Y does it again. A size for the folders inside goes back together with that of the outer folder. Until now that only worked as long as the message was there.
- **"Show in folder"** in the browser and other programs selects the file. Several files are selected together, and a file that has only just come is selected as soon as it is there.

## 0.8.8 (1b4cd55): how large folders are

- **The size of a folder** stands in the card when the mouse rests on it, and in the preview when it is selected or open. Below it the preview has what takes the most space: the five largest things in it.
- **Large folders take a moment.** Until then a small ring turns, beside "2.56 GB so far". Comet counts only what you look at, one folder at a time, and only while the disk has nothing else to do. It stops as soon as you look at something else.
- **What counts:** everything that takes space, hidden files too, so the number can be larger than what you see. While hidden files are not shown, they are not named either: those directly in the folder are one line together, "Hidden files". Links to other folders do not count, and what is only online is neither counted nor fetched. If something may not be read, it says "at least". Whole drives are not counted, because Windows knows their space already.
- **In the settings:** page "Files" turns folder sizes off and on, as does the menu with the three dots. Page "Mouse and preview" has bars that compare the largest things; they are off to begin with.

## 0.8.7 (03b7aa8): any size, less space, and quieter pictures

- **Pictures and icons can have any size:** 48 to 512 in the grid and 16 to 96 in the list. The slider goes to every number, and the size stands beside it. A click on it opens a menu where a number can be typed.
  The size can be used for the folders inside too, or for all folders, and Ctrl+Z takes it back. The settings, page "Order and view", have the sizes for folders without one of their own. Ctrl with the wheel still goes in steps.
- **Less space between items.** The settings have three choices: Wide, as before, Normal and Compact, which is the one to begin with, also for you. Rows are only as high as the names in the folder need.
- **Going into a folder** shows the whole movement. Until now its beginning got lost while the first picture of the new folder was being drawn.
- **Pictures of photos and videos come more quietly:** a plain grey tile stands in their place until they are there, instead of the bright icon of a program, and they fade in, also while the step into the folder still runs. If there is no picture, the icon fades in, also while Windows is asked once more.
- **More pictures at the same time,** also while scrolling. The box with figures (F12) says how many processors the PC has and how many pictures are made at a time.
- **What the mouse is on** gets lighter and darker little by little: files, sidebar, bars and menus. With "Movement" off, while scrolling and in contrast themes it is there at once, as before.
- **Right-click menu:** once you have chosen the programs that are shown directly, Comet adds none by itself any more. The page in the settings asks for all programs when it is opened, instead of learning them one by one, and those without a
  picture or a name, such as Microsoft Defender, can be chosen too. Apps that take long to answer come into the open menu a little later instead of being left out, without moving the row under the mouse.
- **Share** opens the window of Windows for sharing. Until now nothing happened.
- **Compressing is quicker:** photos, videos and archives are already as small as they get, so they are only stored. "Smallest" still tries with everything. 7-Zip is no longer slowed down by Windows to save power.
- **Details of a folder** say how many folders and how many files are in it, and the type is always there. **Ctrl with a double click** opens a folder in a new tab, like the middle button.
- **Mended:** in the first moment after the start, an open menu of a button could suddenly show the entries of the right-click menu.

## 0.8.6 (fa17f2e): a right-click menu of our own, and in place of Windows Explorer

- **The right mouse button opens a menu of our own** that is there at once, in the look of the rest: cut, copy, rename, share and delete as pictures at the top, then open, open in a new tab or in the other pane,
  open with, copy as path, favourites and properties. On an empty place it has new, paste, undo, order, groups, the view and refresh.
- **Nothing is lost:** entries of other programs come a moment later. The first three are shown directly, all others are under "More programs", and the last entry opens the complete menu of Windows as before.
- **Settings, page "Right-click menu":** which programs are shown directly, and in which order.
- **Tabs, the path and the places in the sidebar** have a menu too.
- **"Compress to"** a ZIP or TAR file, or a 7z file if 7-Zip is installed. "More options" has the name and the strength; the quickest is the one to begin with, because the others take much longer and save little.
- **"Extract"** on an archive: here, to a folder with its name, or with options to another folder. With 7-Zip installed it does the work, and knows RAR and many others too. Without it, ZIP, TAR and TAR.GZ are done by Comet itself.
  Nothing is ever replaced, and Ctrl+Z takes back what was made. When it takes longer, a message says how far it is, and Esc cancels it. A cancelled or broken one leaves nothing behind.
  Links to other places are left out, names that Windows cannot have are changed, and both is said. Files from an archive of the internet keep the mark that warns before they are opened. Archives with a password cannot be opened here.
- **Settings, page "Windows":** use Comet in place of Windows Explorer. Folders and drives open in it, also with "Show in folder" of other programs, and with Win+E; an entry in the right-click menu of Windows; waiting beside the clock; starting
  with Windows. All of it is off to begin with, applies only to you, and switching it off puts back exactly what was there before. Programs that start Windows Explorer directly still get it.
- **Ctrl+Shift+C** copies the path of what is selected.
- **Mended:** in the simple menu that appears when the one of Windows does not answer, "Open" on a file did nothing.

## 0.8.5 (ced7742): Comet, folders with pictures, and the sidebar

- **The program is called Comet** and has an icon of its own: a folder that leans forward. The file is `comet.exe` now, and the name is in the titles of the windows.
- **Your settings, favourites and tabs come along.** They are in `%LOCALAPPDATA%\Comet` from now on. The first start takes them from the folder of the older versions, `file-explorer`, which stays as it is.
- **Folders show what is in them:** their newest pictures, videos and documents. The settings, page Look, have four choices: pictures on top, fanned out, inside as in Windows, or without pictures.
  Pictures that Windows does not know yet are made, after those of the open folder. Only on the drives of this PC. If you had turned off the pictures that look out, you begin without pictures.
- **Pictures in the list too,** of files and in folders, with five sizes. The slider at the bottom and Ctrl with the wheel now change the size in the view you are in, so going below the smallest tile no longer switches to the list.
- **Icons of places in three styles:** one colour, lines in colour, or full colour, which is the one to begin with.
- **The sidebar can be made wider** by dragging its edge; a double click there gives the usual width back. **Its places, favourites, drives and sections can be dragged into another order,** with undo.
  The right mouse button in the sidebar has the same in a small menu, and Alt+Shift+Up and Down move what the keys are at.
- **The settings have moved** from the toolbar into the menu "…". Ctrl+, opens them as before.

## 0.8.4 (5a58b0d): Italian, groups, and pictures ahead

- **Italian,** when Windows is in Italian. The settings have a choice of their own for the language, on the page Look.
- **Files in groups** by name, date, type or size, with a new button beside the one for sorting. A click on the heading of a group folds it. Every folder can have groups of its own; the settings have the choice for all others.
  A folder that you come back to has the same groups folded until you close the program. A search looks into folded groups too.
- **Pictures look out of a folder** while the mouse rests on it, in tiles of 72 or larger. Only pictures that Windows has a thumbnail of already, and only on the drives of this PC. It can be turned off in the settings, on the page Files.
- **The next picture is ready in the preview** while you look at one, in the direction you went last.
- **Thumbnails of videos with a codec of another maker:** a picture that cannot be read at once is copied and read again, and larger ones are accepted. Whether this is what was missing, only a PC with such a codec can show.
  If some still fail, the box with figures (F12) now says exactly why and what the picture was like.
- Documents of Word, Excel and the like that have no picture inside no longer count as failures there.
- The hint about recent files names the switch in the settings of Windows as it is called in Italian.

## 0.8.3 (4619d5f): folders with pictures without hesitation

Tried on the test PC and approved on 27 December 2026.

- **Thumbnails stay for two minutes** after you leave a folder, so they are there at once when you come back. A picture that changed meanwhile is made again.
- **They appear softly** over the icon instead of jumping in, and those of the next screen are made before you scroll there.
- **A folder opens faster:** its list is read while the mouse rests on it. Only on the drives of this PC, and nothing in the folder is opened.
- **A new movement** into and out of folders: both views grow a little around the folder you clicked, like one picture.
- When Windows refuses a thumbnail within a moment, it is asked again at once instead of after 2 seconds.
- The box with figures (F12) says for which kinds of files thumbnails failed, and breaks long lines.

## 0.8.2 (1f0eee7): tabs, movement, fixes

Tried on the test PC and approved on 27 December 2026.

- **The tab you are on is raised** above the row, in every theme.
- **Things move** when you change tabs, go into or out of a folder and open or close the preview, so that you see where something comes from. You never have to wait for it: the next key or click counts at once.
  It can be turned off in the settings, on the page Look, and is off when the animations of Windows are.
- **One view for all folders inside:** click the view that is on already, grid or list, at the bottom right. After a question that says how many folders it is about, all of them
  show like this one. A button in the message takes it back. Only the settings of this app change, nothing in the folders.
- A button to refresh beside the one for the folder above, and icons in the menus of the row of buttons.
- Thumbnails that Windows could not make the first time, which can happen with videos, are made again by themselves while they are on screen. Before, they stayed away until you refreshed.
- Fixed: the frosted themes follow a new wallpaper at once, not only after the next start.
- Fixed: when Windows keeps no list of recent files, the settings say so and where to turn that on, and Home has no empty heading for them.

## 0.8.1 (896d499): settings, frosted themes, faster thumbnails

Tried on the test PC and approved on 27 December 2026.

- **Settings,** in a window of their own: the gear at the right end of the row of buttons, or Ctrl+, (comma). Everything works at once, without a button to confirm. Esc closes it.
  - Look: the theme, which stays "Same as Windows" unless you change it, the accent colour, and seven sizes of text.
  - Files: 2, 3 or 5 lines for a name, eleven sizes of the pictures in the grid, and hidden files.
  - Order and view: how all folders are shown and sorted, and whether folders come first, last or mixed with the files.
  - Start and Home: Home or the tabs from last time, which was in the menu with three dots before, and recent files on Home.
  - Mouse and preview: how far one click of the wheel goes, and the preview at the side.
- **A folder where you change the order or the view keeps its own.** All others follow the settings. The menu for sorting and the settings can take that back. The 500 folders
  opened last are remembered.
- **Two new themes,** Frosted dark and Frosted light. The colours of your wallpaper shine softly into the window from the top left. Text stays readable with any wallpaper.
- **Recent files on Home,** if you turn them on. They come from the list that Windows keeps.
- Hidden files look faded while they are shown.
- The details of a file also tell the dimensions of a picture and the length of a video or sound, and the thumbnail of a video shows its length.
- Thumbnails that Windows has already no longer wait for new ones that are still being made.
- New thumbnails of photos are made several at a time, without a loss of sharpness.
- PDF files show their first page as a thumbnail, also when no program on the PC does that.
- A path that is being typed is no longer thrown away when a USB stick is put in or taken out meanwhile.
- A key pressed right after Del is no longer lost while Windows starts to delete, except in the first hundredths of a second. Typing on
  while the progress window of Windows comes up no longer pauses the copying.

## 0.8.0 (c8e4a79): the new look

Tried on the test PC and approved on 26 December 2026.

- The whole window has the look that was chosen in the drafts, in dark and in light. It follows Windows in this, also in its accent colour, and
  changes at once when you change it there. The contrast themes of Windows work too.
- A row of buttons above the files: new folder, cut, copy, paste, rename, delete, undo, sort, two panes and preview. They do the same as the keys.
  Rest the mouse on a button and it says what it does, and with which key. The button with three dots has the rest: favourites, select all, refresh, hidden files, and
  whether to start with the tabs of last time, which was at the bottom of Home before.
- The search field is always in view, at the right of the path. In the results, the letters you looked for are marked.
- The line at the bottom tells how many folders and files there are, then what is selected and its size. Hidden ones only count while they are shown. At its
  right you switch between grid and list, and a slider makes the pictures larger.
- Rest the mouse on a file for a second and a small card shows its full name, size, date and folder. For a folder it also says how many items are in it.
- The preview shows the picture first, with the name and what is known below it. It also tells about folders, and about several selected items together.
- The star of a favourite is still in the corner of an item, now only while the mouse is on it.
- Home shows your folders with the number of items in them, and your favourites.
- After copying, moving, renaming or deleting, a message at the bottom right says what was done, with a button to undo it.
- Everything can be reached with the keys: F10 goes to the row of buttons, and with one pane Tab goes on to the next part of the window. The arrows move
  between the buttons there, Enter presses one, and Esc goes back to the files.
- Pictures have softly rounded corners.

## 0.7.4 (1e852df): the right-click menu on a screen with scaling, and undo without a Recycle Bin

Tried on the test PC and approved on 25 December 2026.

- On a screen with scaling, such as a laptop at 125%, the right-click menu opened too far from the mouse and was blurred. It now opens at the mouse and is sharp, and so are
  windows that its entries open, such as Properties.
- Ctrl+Z after copying to a place without a Recycle Bin, such as many USB sticks, now asks whether to delete the copy permanently. Before, it left the copy there. Enter and
  Esc mean no, and after a no Ctrl+Z asks again. The same holds for a new folder made there.
- Only copies and folders that the explorer made are deleted this way, and only if they have not changed since, also not while the question is open. The originals are never touched.

## 0.7.3 (3a0931c): dragging and the right-click menu

Tried on the test PC on 25 December 2026. All works, except the right-click menu on the laptop screen (see 0.7.4).

- Files and folders can be dragged with the mouse: into a folder, to the other pane, to a tab, a place or drive at the left, or a part of the path, and to
  and from other programs. On the same drive they are moved, to another drive they are copied. Ctrl always copies, Shift always moves. What will happen
  and where is written at the mouse before you let go. Esc cancels, and Ctrl+Z undoes it.
- Hold the files over a folder for a moment and a small list with its subfolders opens. Hold them over one of those for the next list. Let go
  on any name in it. Held over a tab, the tab opens. Held near the upper or lower edge, the page moves.
- If something else came under the mouse in the very moment of letting go, nothing is done and a message says so.
- Ctrl+Shift+A brings back a selection of several items that was lost by a click, an arrow key or Esc.
- When the folder you are in is deleted, moved or renamed elsewhere, the explorer goes to the nearest folder above it that is still there, and says so.
- Messages at the bottom are larger. After skipping there is only one sentence: "1 of 6 items copied, 5 skipped."
- A right click shows the full classic menu of Windows, with the entries of other programs and of apps from the Store. It also works on an empty place in
  the folder, on several files, and with the menu key or Shift+F10. Shift shows more entries. Delete, Rename, Cut, Copy, Paste and New folder in it do the same as the
  keys, so Ctrl+Z undoes them. A folder opens in our window. If a program in the menu hangs or fails, a simple menu comes instead.
- Parts of the code for dragging and the menu come from Glint by Shadi Sadi, under the MIT licence (see licences/glint.txt).

## 0.7.2 (879ed9a): when something does not work the first time

Tried on the test PC and approved on 24 December 2026.

- Copying and pasting no longer fail silently when another program is using the clipboard at that moment. The explorer tries again for about a second,
  while you can go on using it, and then says so. Ctrl+C directly followed by Ctrl+V never pastes older files.
- Ctrl+X in a name, a path or a search only removes the text once it is really on the clipboard.
- An undo that does not work, for example because a file is open in another program, is no longer forgotten: press Ctrl+Z again when the file is free. If
  only a part could be undone, Ctrl+Z goes on with the rest. After three times in vain, the next Ctrl+Z is for the step before it. The same holds for Ctrl+Y.
- A folder that is open here no longer keeps other programs from renaming or moving the folders above it. Afterwards the explorer says that the folder is gone.
- If the explorer crashes, it leaves a short note in the file crashes.txt, in %LOCALAPPDATA%\file-explorer. It has no names of your files and is sent nowhere.

## 0.7.1 (acd7fe4): one after the other, and clearer messages

- Copying, moving, deleting and undoing now go one after the other. What you ask for while one goes on waits, and a message says so. Esc cancels what waits.
  Renaming and making a new folder still work at once. Later, several will run at the same time.
- Ctrl+Z cancels the last thing you asked for if it still waits. If it is going on, it is undone as soon as it is finished.
- Whatever waited is looked at again before it starts. If a file is no longer the same one, nothing is done and it says so.
- If something fails halfway, what already went to the Recycle Bin or was copied can now always be undone.
- If you select something else while files are copied, your selection now stays when the copying ends. Before, it jumped to the copied files, and a
  Del at that moment would have been for them.
- Clearer messages: skipping is told as your choice ("1 of 6 items copied, 5 skipped."), stopping as stopping ("Stopped: 2 of 6 items were copied."),
  and a real failure always with its reason.
- In the grid, an ending like ".txt" no longer stands alone on the second line when the name can be broken earlier.

## 0.7.0 (05ea331): milestone 7, changing files (first part)

**This is the first version that can change your files. Please try it in a folder of copies first.**

- Several items can be selected: Ctrl+click, Shift+click, Shift with the arrow keys, Ctrl+A, or a frame drawn with the mouse from an empty place.
  The line at the bottom says how many they are and their size.
- Del moves to the Recycle Bin. Shift+Del deletes permanently, and always asks first. Where there is no Recycle Bin, it asks too.
- F2 renames in place, on as many lines as the name needs. If a name is taken or not allowed, it says why and what you typed stays.
- Ctrl+Shift+N makes a new folder and lets you type its name.
- Ctrl+C, Ctrl+X and Ctrl+V copy and move, also from and to File Explorer and other programs. What was cut looks faded. If a name is taken, Windows
  asks whether to replace or skip it.
- Ctrl+Z undoes and Ctrl+Y does it again. Undoing never deletes permanently and never replaces anything. If something has changed meanwhile, it says so
  and leaves everything as it is. It only knows what this window did since it was opened.
- While Windows copies or moves much, the window can be used. If you close it meanwhile, it closes when that is finished.
- Enter opens all selected files, at most 15.
- Drives, the folders of Windows and your usual folders (Documents, Pictures and so on) cannot be deleted, moved or renamed here.
- Ctrl+I also counts the graphics memory of a video in the preview.
- Not there yet: dragging files with the mouse, and the menu on a right click. They come next.

## 0.6.0 (fb9d608): milestone 6, the preview pane

- Alt+P, or the new button left of the lens, opens a pane at the right that shows the selected item: its full name on as many lines as
  needed, type, size and date, and below that what is in it. The line at its left edge can be dragged. The app remembers whether it is open and how wide.
- Pictures fill the pane sharply, never larger than they are, and upright if the camera was turned.
- Text can be scrolled, marked with the mouse and copied with Ctrl+C. Of a very long file it shows the start.
- PDF documents show all their pages while you scroll.
- Videos and sounds play in the pane, but only after a click on the play button or the space bar, with a bar to move in them and the volume.
- Everything else shows its icon and the facts about it. Files that are only online are never downloaded for this.
- Pictures, documents and videos are opened in a second process of the app that Windows does not allow to change your files. A damaged file cannot
  take the window with it, and all of that memory is given back when the pane is closed. Ctrl+I shows its memory too.
- Fixed: a file that is only online, of which Windows has just a small thumbnail, showed its icon in 0.5.1. It shows that thumbnail again.

## 0.5.1 (e8f327d): sharper thumbnails

- Thumbnails in the grid show more detail: small text is easier to make out, and fine lines are clearer. They are now made from the
  larger picture that Windows keeps, in one step and slightly sharpened. Memory use stays almost the same.
- Pictures that are partly see-through keep their colours at soft edges.
- The first visit to a folder of photos with small tiles may make Windows prepare that larger picture once.

## 0.5.0 (008b0ee): milestone 5, search

- Ctrl+F, or the new button with a lens at the top right, opens a search box in the active pane. What you type narrows the
  folder at once. Esc or the cross brings everything back as it was.
- Enter, or the button "Subfolders" beside the box, looks in all subfolders too. Results appear while it is still busy, with a line that
  says how far it is. The same button stops it, and so does Esc.
- It looks for parts of names, in any order, and takes upper and lower case and accents as the same: "perche" finds "perché". `*` stands for any
  text and `?` for any one character, and then the word is about the whole name. "Quotes" keep words together.
- Results are a normal page, in the grid or the list, and say which folder each one is in. A click on that folder, or
  Ctrl+Enter, opens it with the item selected. Going back returns to the results.
- Typing more words in the results picks from them, and other words search again.
- Folders that may not be opened are counted. Folders that only lead to another place, and those that are only online, are left out.
- Nothing is written about searches: there is no index, and the settings file does not tell what was searched for.
- Fixed: after moving to another screen, the information panel (Ctrl+I) still counted the missed refreshes of the last one.

## 0.4.1 (e4a5ad9): smoother scrolling

- Scrolling with the wheel, the keys and the scrollbar moves like File Pilot: twice as quick to arrive, and without creeping
  at the end. A click of the wheel goes a little less far. The steps follow the refreshes of the screen.
- The page no longer stands still for a moment at every click of the wheel and whenever a thumbnail arrives while it moves.
- The highlight and its star no longer travel along with the page. They disappear while it moves, and are on the item under the
  mouse once it stands still.
- The Home page shows the usual folders without your own folder, and then the favourites. Your own folder and the drives are in the
  sidebar; in a narrow window without it, Home has an item for This PC. Without favourites a line says how to add one.
- The information panel (Ctrl+I) also shows how often the screen refreshes, and how many refreshes the last movements missed.

## 0.4.0 (3c43d3f): milestone 4, thumbnails and favourites

- Pictures, videos and whatever else Windows can make a thumbnail for show it in the grid, in place of the
  icon. They come from the same store File Explorer uses, so what it knows already appears at once.
- Larger tiles: hold Ctrl and turn the mouse wheel, pinch on the touchpad, or press Ctrl and + or -. Smaller than
  the smallest tiles is the list. Every pane remembers its size.
- Favourites on the Home page, between the usual folders and the drives. Rest the mouse on a file or folder and click
  its star, or press Ctrl+D; the same again takes it off. Nothing about the file itself changes.
- Files that exist only online show their icon, unless Windows has the thumbnail already, so nothing is downloaded.
- Fixed: typing a name right after another key or a click was taken as more of the name typed before.
- Fixed: when Windows failed once to give the icon of folders or of a type of file, all of them kept a plain stand-in until
  the app was closed.
- The information panel (Ctrl+I) also shows the memory for graphics and how many thumbnails are kept.

## 0.3.1 (0ad4a38)

- The app starts with a Home page, as File Explorer does: the usual folders, and below them the drives with
  their free space. It is also at the top of the sidebar, in every new tab, and under Alt+Home.
- Bringing back the tabs from last time is a choice now, at the bottom of the Home page, and is off at first.
  The window, view, sorting, column widths and hidden files are remembered either way.
- A folder given on the command line opens by itself, without other tabs unless that choice is on.
- The names of the usual folders are there from the first moment, except the very first time.

## 0.3.0 (effc218): milestone 3, tabs and two panes

- Tabs in the title bar. Ctrl+T opens one, Ctrl+W closes it, Ctrl+Tab goes to the next, Ctrl+1 to 9 to
  one by number, and Ctrl+Shift+T brings back the one closed last. A middle click opens a folder in a
  new tab, or closes a tab. Tabs can be dragged into another order.
- Two folders side by side: the button beside the one for grid and list, or Ctrl+P. A click, Tab or F6
  goes to the other pane, and the line between them can be dragged. Each has its own view, sorting,
  columns and history.
- Everything comes back at the next start: the window, tabs, panes, and the view, sorting and column
  widths of each pane. For this the app writes one small file of its own, in
  `%LOCALAPPDATA%\file-explorer`.
- Coming back to a folder shows the same place as before, also when the window has another size.

## 0.2.3 (51cb170)

- In the list, names always stay on one line, as in File Explorer. Rest the mouse on a name that is cut
  to see all of it. The grid is unchanged.
- Columns of the list can be made wider or narrower by dragging the line between their titles. A double
  click on that line fits the column to its contents.
- When the drive of the open folder is taken out, the app shows This PC, and Back does not lead to
  that drive any more.

## 0.2.2 (0d2fc4d)

- Scrolling with a touchpad is slower. The mouse wheel is unchanged.
- The information panel also opens with Ctrl+I, for keyboards where F12 needs Fn. It now shows the
  version, and whether the last scroll came from a touchpad or a mouse wheel.
- The version is in the program's properties in Windows.

## 0.2.1 (dccda58)

- Browsing never opens files that exist only online, such as in OneDrive, so it cannot make Windows
  download them. They show the icon of their type.

## 0.2.0 (d3aa593): milestone 2, the everyday view

- List view with date, type and size, next to the grid.
- Sorting by any column, in both views.
- Windows' own icons.
- Path bar to click, type or paste in.
- Sidebar with the usual folders, and drives with their free space.
- Changes in a folder show up by themselves.
- Shortcuts to folders open inside the app.

## 0.1.0 (63a72e1): milestone 1, browsing

- Grid with file names over several lines, also names without spaces.
- Moving through folders by mouse and keyboard, back and forward, smooth scrolling.
- Sharp text on every screen.
