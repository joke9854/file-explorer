# Runs the built program against test folders, checks that each feature works, takes pictures
# and measures it. Where the program went is read from the title of its window.
$ErrorActionPreference = 'Stop'
$exe = 'target/release/comet.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-try-$PID"
$names = "$root/names"
$version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version
$properties = (Get-Item $exe).VersionInfo
if ($properties.FileVersion -ne $version -or $properties.ProductVersion -ne $version) {
    throw "The file properties say '$($properties.FileVersion)' instead of $version"
}
"ok: version $version in the file properties"
if (-not (Select-String -Path CHANGELOG.md -SimpleMatch "## $version")) { throw "CHANGELOG.md does not mention $version" }
New-Item -ItemType Directory out, $names, "$root/big", "$root/target folder", "$root/second" -Force | Out-Null

1..50000 | ForEach-Object { [IO.File]::Create("$root/big/file number $_ with a fairly long name.txt").Dispose() }
foreach ($n in 'Projects 2026', 'vacanze_estate_sardegna_2025_originali', 'Folder with its own icon') {
    New-Item -ItemType Directory "$names/$n" | Out-Null
}
foreach ($n in 'Quarterly financial report - final version (revised after review) 2026.xlsx',
    'IMG_20261222_184530_HDR_portrait_edited_copy_final_final.jpg', 'short.txt', 'invoice.pdf',
    'Meeting notes about the kitchen renovation.docx', "Citt$([char]0xE0) pi$([char]0xF9) bella.txt",
    'photo2.png', 'photo10.png', "$([char]0x65E5)$([char]0x672C)$([char]0x8A9E).txt",
    "party $([char]::ConvertFromUtf32(0x1F389)).png") {
    [IO.File]::WriteAllBytes("$names/$n", [byte[]]::new((Get-Random -Maximum 3000000)))
}
Copy-Item "$env:SystemRoot/regedit.exe" "$names/program.exe"
# Marked as being somewhere else, so it must show the plain icon of programs.
Copy-Item "$env:SystemRoot/regedit.exe" "$names/online only.exe"
[IO.File]::SetAttributes("$names/online only.exe", 'Offline')
$special = "$names/Folder with its own icon"
"[.ShellClassInfo]`r`nIconResource=%SystemRoot%\system32\shell32.dll,43" | Set-Content "$special/desktop.ini"
(Get-Item $special).Attributes += 'ReadOnly'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $names 'go there.lnk'))
$link.TargetPath = (Get-Item "$root/target folder").FullName
$link.Save()
(Get-Item "$names/Projects 2026").LastWriteTime = '2001-02-03 04:05'
function Snapshot { Get-ChildItem $names -Recurse -Force | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } }
$before = Snapshot

. "$PSScriptRoot/window.ps1"
Start-App "`"$names`""
# Every place that is clicked is for a window of this size.
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Start-Sleep 3
Expect 'names' 'start'
Send '^i'
Send 'quart'
Start-Sleep 1
Shot 'grid'

# Live updates: a folder made by someone else can be found and opened.
New-Item -ItemType Directory "$names/zz fresh arrival" | Out-Null
Start-Sleep -Milliseconds 800
Send 'zz fr'
Send '{ENTER}'
Expect 'zz fresh arrival' 'live update'
# Showing a folder must not keep others from deleting it.
Remove-Item "$names/zz fresh arrival"
if (Test-Path "$names/zz fresh arrival") { throw 'The open folder could not be deleted' }
Start-Sleep -Milliseconds 800
Shot 'deleted'
Send '{BACKSPACE}'
Expect 'names' 'up'

# Sorting, in the grid and in the list.
Send '%2'
Send '%2'
Send '{HOME}'
Send '{ENTER}'
Expect 'Projects 2026' 'oldest first'
Send '{BACKSPACE}'
Expect 'names' 'up again'
Send '^g'
Send '%2'
Send '{END}'
Send '%4'
Send 'quart'
Start-Sleep 1
Shot 'list'
Send '%3'
Send '{ESC}'
# Small steps, as a touchpad sends them.
Point 400 300
foreach ($i in 1..4) { [Native.Mouse]::mouse_event(0x800, 0, 0, -30, [UIntPtr]::Zero); Start-Sleep -Milliseconds 20 }
Start-Sleep 1
Shot 'list-by-type'
Send '%1'

# In the list a long name is cut; resting the mouse on it shows all of it.
Send '^i'
Send '{HOME}'
# Dragging the line after the title "Name" moves "Changed" to where "Name" was.
Drag 728 133 @((700, 133), (500, 133), (400, 133))
Shot 'narrow-column'
Point 300 340
Point 301 341
Start-Sleep 1.6
Shot 'tooltip'
Click 450 133
Send '%2'
Send '{HOME}'
Send '{ENTER}'
Expect 'Projects 2026' 'a column was made narrower'
Send '{BACKSPACE}'
Expect 'names' 'up from the narrow list'
Send '%1'
Point 400 133
foreach ($i in 1..2) { Button 2; Button 4 }
Start-Sleep -Milliseconds 400
Shot 'fitted-column'
Send '^i'
# This folder keeps its own view, so it is the one to go back to the grid.
Send '^g'

Send 'go th'
Send '{ENTER}'
Expect 'target folder' 'shortcut to a folder'

# The path bar, by keyboard and mouse. Pasting avoids characters that SendKeys treats specially.
Set-Clipboard "`"$(Join-Path $root 'names')`""
Send '^l'
Send '^v'
Send '{ENTER}'
Expect 'names' 'pasted path'
# What is suggested while a path is typed. Without the list, "proj" leads nowhere.
function Type-Path($text) { Send '^l'; Send $text; Start-Sleep -Milliseconds 700 }
Type-Path 'proj'
Shot 'suggestions'
Send '{DOWN}'
Send '{ENTER}'
Expect 'Projects 2026' 'a suggested folder, by the arrows'
Send '%{LEFT}'
Expect 'names' 'back from it'
Type-Path 'proj'
Send '{TAB}'
Send '{ENTER}'
Expect 'Projects 2026' 'Tab takes it over'
Send '%{LEFT}'
Expect 'names' 'back again'
Type-Path 'proj'
Click 250 101
Expect 'Projects 2026' 'a click on a suggested folder'
Send '%{LEFT}'
Expect 'names' 'and back'
Type-Path 'proj'
Send '{ESC}'
Send '^a'
Send '../target folder'
Send '{ENTER}'
Expect 'target folder' 'Esc closes the list first, and the path can still be typed'
Send '%{LEFT}'
Expect 'names' 'back for a wrong path'
Type-Path '{%}SystemRoot{%}/s'
Shot 'suggestions-many'
Send '{ESC}'
Send '{ESC}'
Send '^l'
Send 'C:\does not exist'
Send '{ENTER}'
Shot 'wrong-path'
Send '{ESC}'
Send '^l'
Send '{%}SystemRoot{%}/win.ini'
Send '{ENTER}'
Expect 'Windows' 'path to a file, with a variable'
Click 184 57
Expect 'This PC' 'click on a part of the path'
Send '^g'
Start-Sleep 1
Shot 'drives'
Click 60 199
Expect 'Desktop' 'click in the sidebar'
Send '%{LEFT}'
Expect 'This PC' 'back'

# The Home page.
Click 60 139
Expect 'Home' 'Home in the sidebar'
Start-Sleep 1
Shot 'home'
Send '^g'
Start-Sleep 1
Shot 'home-list'
Send '^g'
Send 'docu'
Send '{ENTER}'
Expect 'Documents' 'a folder on the Home page, by typing its name'
Send '%{LEFT}'
Expect 'Home' 'back to Home'
Send '{END}'
Send '{ENTER}'
Expect 'Videos' 'Home ends with the usual folders'
Send '%{HOME}'
Expect 'Home' 'to a narrow Home page'
$wide = $(Place) -split ' '
[Native.Mouse]::MoveWindow($app.MainWindowHandle, $wide[0], $wide[1], 520, 560, $true) | Out-Null
Start-Sleep 1
Shot 'home-narrow'
Send '{END}'
Send '{ENTER}'
Expect 'This PC' 'without the sidebar Home leads to This PC'
$right, $bottom = ([int]$wide[2] - [int]$wide[0]), ([int]$wide[3] - [int]$wide[1])
[Native.Mouse]::MoveWindow($app.MainWindowHandle, $wide[0], $wide[1], $right, $bottom, $true) | Out-Null
Send '%{HOME}'
Expect 'Home' 'the key for Home'
Send '^l'
Send 'this pc'
Send '{ENTER}'
Expect 'This PC' 'a typed name'
Send '^l'
Send 'home'
Send '{ENTER}'
Expect 'Home' 'and that of Home'
Send '%{LEFT}'
Expect 'This PC' 'back again'
Send '^l'
Send '{%}SystemRoot{%}/System32/drivers/etc'
Send '{ENTER}'
Expect 'etc' 'on to a folder'

# A drive that is taken away while it is open. Everything about it is forgotten, so back leads to
# the folder before it.
subst X: (Get-Item "$root/target folder").FullName
if ($LASTEXITCODE) { throw 'The extra drive could not be made' }
New-Item -ItemType Directory "$root/target folder/inside" | Out-Null
Send '^l'
Send 'X:\inside'
Send '{ENTER}'
Expect 'inside' 'folder on an extra drive'
subst X: /D
Expect 'This PC' 'the drive of the open folder is gone'
Start-Sleep 1
Shot 'drive-gone'
Send '%{LEFT}'
Expect 'etc' 'back does not lead to the drive that is gone'

# Tabs, by keyboard and mouse. They are 200 wide and start at 8.
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
GoTo "$root\names" 'names'
Send 'projects'
Send '^t'
Expect 'Home' 'new tab'
Send '^+{TAB}'
Expect 'names' 'previous tab'
Send '{ENTER}'
Expect 'Projects 2026' 'the tab still has its selection'
Send '%{LEFT}'
Expect 'names' 'and its history'
Send '{HOME}'
Start-Sleep -Milliseconds 800
# Ctrl with a double click does the same as the middle button.
Point 280 200
[Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
foreach ($n in 1..2) { Button 2; Button 4; Start-Sleep -Milliseconds 60 }
[Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 500
Expect 'names' 'Ctrl with a double click does not leave this folder'
Send '^{TAB}'
Expect 'Folder with its own icon' 'and opened a tab beside it'
Send '^+{TAB}'
Expect 'names' 'back to the first'
MiddleClick 300 24
Expect 'names' 'and that tab is closed again'
MiddleClick 280 200
Expect 'names' 'a middle click opens a tab without leaving this one'
Click 300 24
Expect 'Folder with its own icon' 'the tab made by a middle click'
Click 60 24
Expect 'names' 'click on a tab'
Point 60 24
Button 2
foreach ($x in 80, 120, 200, 260) { Point $x 24 }
Start-Sleep -Milliseconds 300
Shot 'tab-dragged'
Button 4
Start-Sleep -Milliseconds 300
Send '^1'
Expect 'Folder with its own icon' 'the dragged tab is the second now'
MiddleClick 60 24
Expect 'names' 'a middle click closes a tab'
Send '^+t'
Expect 'Folder with its own icon' 'and it can be opened again'
Click 192 24
Expect 'names' 'the cross closes a tab'
Click 430 24
Expect 'Home' 'the button for a new tab'
Send '^w'
foreach ($i in 1..18) { Send '^t' }
Shot 'many-tabs'
foreach ($i in 1..18) { Send '^w' }
Send '^1'
Expect 'names' 'back at the first tab'

# Two panes. At this size the line between them is near 596.
Send '^p'
GoTo "$root\second" 'second'
Send '{F6}'
Expect 'names' 'F6 goes to the other pane'
Click 800 500
Expect 'second' 'a click goes to the other pane'
Send '^g'
New-Item -ItemType Directory "$names/zz left", "$root/second/zz right" | Out-Null
Start-Sleep -Milliseconds 900
Send 'zz r'
Send '{ENTER}'
Expect 'zz right' 'live update in the right pane'
Send '{BACKSPACE}'
Send '{TAB}'
Expect 'names' 'Tab goes to the other pane'
Send 'zz l'
Send '{ENTER}'
Expect 'zz left' 'live update in the left pane'
Send '{BACKSPACE}'
Expect 'names' 'up in the left pane'
Remove-Item "$names/zz left", "$root/second/zz right"
Send 'quart'
Start-Sleep 1
Shot 'two-panes'
Drag 596 400 @((560, 400), (500, 400), (450, 400))
Shot 'two-panes-dragged'
Click 520 400
Expect 'second' 'the line between the panes has moved'
Send '^p'
Expect 'second' 'the active pane stays'
Send '^p'
Expect 'names' 'the other pane comes back where it was'

# A drive that is taken away while both panes and a tab in the background are on it.
subst X: (Get-Item "$root/target folder").FullName
Send '^t'
GoTo 'X:\inside' 'inside'
Send '^1'
Expect 'names' 'the first tab'
GoTo 'X:\inside' 'inside'
Send '{F6}'
GoTo 'X:\' 'X:'
subst X: /D
Expect 'This PC' 'the drive is gone in one pane'
Send '{F6}'
Expect 'This PC' 'and in the other'
Start-Sleep 1
Shot 'drive-gone-twice'
Send '^9'
Expect 'This PC' 'a tab from the background whose drive is gone'
Send '^w'
Send '^1'
GoTo "$root\names" 'names'
Send '{F6}'
GoTo "$root\second" 'second'

# The title bar is ours, but it must behave like that of other windows.
$place = Place
Drag 700 20 @((710, 30), (730, 50), (740, 60))
Check ($place -ne (Place)) 'the window can be moved by its title bar'
$right = Width
Point ($right - 69) 18
Start-Sleep 1
# These machines show no menu of layouts, not even for Notepad, so that is only seen on a real PC.
Shot 'maximise-button'
Click ($right - 69) 18
Start-Sleep 1
Check ([Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'the button maximises'
Shot 'maximised'
$right = Width
# The very top of the screen belongs to the tabs.
Click 300 0
Expect 'Home' 'tab at the edge of the screen'
Point 700 18
foreach ($i in 1..2) { Button 2; Button 4 }
Start-Sleep 1
Check (-not [Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'a double click makes it smaller again'
Point 700 18
Button 8
Button 0x10
Start-Sleep 1
Shot 'window-menu'
Send '{ESC}'
$right = Width
Click ($right - 115) 18
Start-Sleep 1
Check ([Native.Mouse]::IsIconic($app.MainWindowHandle)) 'the button minimises'
[Native.Mouse]::ShowWindow($app.MainWindowHandle, 9) | Out-Null
[Native.Mouse]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
Start-Sleep 1
$place = Place
$corner = $place.Split(' ')
Drag 500 1 @((500, 10), (500, 30), (500, 41))
Check ((Place).Split(' ')[3] -eq $corner[3] -and (Place).Split(' ')[1] -gt $corner[1]) 'the top edge changes the height'

Send '^1'
Expect 'second' 'the tab with two panes'
$place = Place
Click ($right - 23) 18
if (-not $app.WaitForExit(5000)) { $app.Kill(); throw 'It did not close' }
if ($app.ExitCode -ne 0) { throw "It ended with code $($app.ExitCode)" }

# Normally it starts with the Home page, but with the window and the view of the last time.
# Resting on a button would bring up Windows' own little text, which counts as a window.
[Native.Mouse]::SetCursorPos(500, 500) | Out-Null
$tabs = Get-Content $settings -Raw
$tabs
Check ($tabs -match '(?m)^start home$' -and $tabs -match '(?m)^place Documents\t') 'the usual start and the usual folders are written down'
Start-App ''
Expect 'Home' 'a normal start'
Check ((Place) -eq $place) "the window of the last time at $place"
Shot 'normal-start'
Stop-App 'after a normal start'
$now = Get-Content $settings
Check (@($now -match '^tab ').Count -eq 1 -and @($now -match '^pane .*<home>$').Count -eq 1) 'one tab, with Home'
Check (@($now -match '^own list .*second').Count -eq 1) 'and the view that one of the folders had of its own'

# The settings are a window of their own, used here with the keys alone: the arrows choose a page, Tab goes from row to row.
function Settings { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) }
$pages = 'Look', 'Files', 'Order', 'Start', 'Windows', 'Menu', 'Mouse'
function Set-Row($page, $row, $keys, $picture) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    Send '^,'
    # The window is there a moment before it can be seen.
    while (((Settings) -eq 0 -or [Native.Mouse]::GetForegroundWindow() -ne (Settings)) -and $clock.ElapsedMilliseconds -lt 3000) { Start-Sleep -Milliseconds 20 }
    Check ((Settings) -ne 0 -and [Native.Mouse]::GetForegroundWindow() -eq (Settings)) "the settings open within $($clock.ElapsedMilliseconds) ms, page $page"
    Send '{HOME}'
    foreach ($i in 1..6) { if ($pages[$i - 1] -eq $page) { break }; Send '{DOWN}' }
    foreach ($i in 1..$row) { Send '{TAB}' }
    foreach ($key in $keys) { Send $key }
    if ($picture) { Shot $picture }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    while ((Settings) -ne 0 -and $clock.ElapsedMilliseconds -lt 5000) { Start-Sleep -Milliseconds 5 }
    $took = $clock.ElapsedMilliseconds
    Start-Sleep -Milliseconds 200
    Check ($took -lt 1000 -and [Native.Mouse]::GetForegroundWindow() -eq (Window)) "Esc closes them in $took ms, and our window is in front again"
}
# A file of version 0.3.0 says nothing about how to start. The choice is in the settings.
$tabs -replace '(?m)^(start|place) .*\n', '' | Set-Content $settings -NoNewline
Check (-not (Select-String -Path $settings -Pattern '^(start|place) ')) 'a file as version 0.3.0 wrote it'
Start-App ''
Expect 'Home' 'the old file means a normal start'
Check ((Place) -eq $place) 'but it still tells where the window was'
Set-Row 'Start' 1 @('{ENTER}', '{DOWN}', '{ENTER}') 'start-with-tabs'
GoTo "$root\names" 'names'
Stop-App 'after choosing the tabs'
Check (Select-String -Path $settings -Pattern '^start tabs$') 'the choice is remembered'
Start-App ''
Expect 'names' 'started with the tab of the last time'
Send '^t'
Set-Row 'Start' 1 @('{ENTER}', '{UP}', '{ENTER}')
Stop-App 'after choosing Home again'
Check (Select-String -Path $settings -Pattern '^start home$') 'and the other choice too'
Start-App "`"$root\second`""
Expect 'second' 'a folder on the command line'
Stop-App 'after a folder on the command line'
Check (@((Get-Content $settings) -match '^tab ').Count -eq 1) 'opens without Home beside it'

# With that choice everything comes back.
$tabs -replace '(?m)^start home$', 'start tabs' | Set-Content $settings -NoNewline
Start-App ''
Expect 'second' 'started where it ended'
Check ((Place) -eq $place) "the window is back at $place"
Send '{F6}'
Expect 'names' 'both panes are back'
Shot 'restored'
Send '^2'
Expect 'Home' 'the other tab too'
Stop-App 'after a restart'
$good = Get-Content $settings -Raw
Check ((Get-ChildItem (Split-Path $settings)).Count -eq 1) 'nothing but the settings file is left'

$good -replace 'normal', 'maximized' | Set-Content $settings -NoNewline
Start-App ''
Check ([Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'maximised again'
Send '{F6}'
Shot 'restored-maximised'
Stop-App 'maximised'

# A screen, a server and a folder that are no longer there.
@"
file-explorer settings 1
window 9000 -4000 1000 700 96 normal
hidden no
start tabs
shown 0
tab 0.5 0
pane grid name up - - - - \\10.255.255.1\share\folder
pane list name up - - - - C:\this\is\gone
"@ | Set-Content $settings
$clock = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process $exe "--settings `"$settings`"" -PassThru
while ($app.MainWindowHandle -eq 0 -and $clock.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 20; $app.Refresh() }
$windows[$app.Id] = $app.MainWindowHandle
Check ($clock.ElapsedMilliseconds -lt 2000) "a server that is gone does not delay the start ($($clock.ElapsedMilliseconds) ms)"
Start-Sleep 1
Expect 'folder' 'the tab is still about the server'
$corner = (Place).Split(' ') | ForEach-Object { [int]$_ }
Check ($corner[0] -ge 0 -and $corner[1] -ge 0 -and $corner[0] -lt 1000) 'the window is on a screen that exists'
Shot 'odd-start'
Send '{F6}'
Expect 'C:' 'the window is usable meanwhile, and the other pane went to the nearest folder that is there'
Stop-App 'while waiting for a server'

[IO.File]::WriteAllBytes($settings, [byte[]](1..200))
Start-App ''
Expect 'Home' 'a damaged file means the usual start'
Stop-App 'after a damaged file'

# What the settings change. Each choice is seen in the settings file, and most of them on the pictures.
Remove-Item $settings
New-Item -ItemType Directory "$root/sorted" | Out-Null
foreach ($n in 'one', 'two', 'three') { [IO.File]::WriteAllBytes("$root/sorted/$n.txt", [byte[]]::new(100 * $n.Length)) }
New-Item -ItemType Directory "$root/sorted/a folder", "$root/sorted/z folder" | Out-Null
[IO.File]::WriteAllText("$root/sorted/hidden.txt", 'x')
[IO.File]::SetAttributes("$root/sorted/hidden.txt", 'Hidden')
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Send 'quart'
$home2 = '{RIGHT}', '{RIGHT}', '{RIGHT}', '{RIGHT}', '{RIGHT}', '{RIGHT}'
Set-Row 'Look' 5 $home2 'settings-look'
Shot 'text-largest'
Set-Row 'Look' 5 @('{HOME}')
Shot 'text-smallest'
Set-Row 'Look' 5 @('{RIGHT}')
Set-Row 'Files' 1 @('{END}') 'settings-files'
Shot 'five-lines'
Set-Row 'Files' 1 @('{LEFT}')
# Hidden files, and an order of its own for one folder, while all others follow the settings.
GoTo "$root\sorted" 'sorted'
Set-Row 'Files' 3 @('{ENTER}')
Start-Sleep 1
Shot 'hidden-files'
Send '^h'
Send '%4'
Set-Row 'Order' 7 @('{RIGHT}', '{RIGHT}') 'settings-order'
Set-Row 'Order' 1 @('{RIGHT}')
Shot 'own-order'
GoTo "$names" 'names'
Shot 'usual-order'
# The first item becomes a favourite, which tells in the settings file what it is.
Send '{HOME}'
Send '^d'
Set-Row 'Mouse' 1 @('{ENTER}', '{END}', '{ENTER}') 'settings-mouse'
Stop-App 'after choosing in the settings'
$now = Get-Content $settings
$now
Check (@($now -match '^favourite file ').Count -eq 1) 'files come before folders, as chosen in the settings'
Check (@($now -match '^own .*sorted').Count -eq 1) 'the folder with an order of its own is written down'
Start-App "`"$root\sorted`""
Send '{HOME}'
Send '^d'
Set-Row 'Order' 9 @('{ENTER}')
Start-Sleep 1
Send '{HOME}'
Send '^d'
Shot 'own-order-gone'
Stop-App 'after forgetting it'
$now = Get-Content $settings
Check (@($now -match '^favourite file .*sorted.three').Count -eq 1) 'after a new start the folder still has its own order, the largest first'
Check (@($now -match '^favourite file .*sorted.one').Count -eq 1) 'without an order of its own it follows the settings'
Check (@($now -match '^own ').Count -eq 0) 'and nothing is kept'

# The view for all folders inside, and movement.
. ./scripts/try-moves.ps1

# Recent files on Home come from the list that Windows keeps, and only when asked for.
$recent = [Environment]::GetFolderPath('Recent')
$link = $shell.CreateShortcut("$recent\file-explorer-try.lnk")
$link.TargetPath = (Get-Item "$names/short.txt").FullName
$link.Save()
Remove-Item $settings
Start-App ''
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Send 'short'
Send '^d'
Set-Row 'Start' 2 @('{ENTER}') 'settings-start'
Start-Sleep 1
Shot 'recent-files'
Send 'short'
Send '^d'
Start-Sleep 1
Stop-App 'after recent files'
$now = @(Get-Content $settings)
Check (@($now -match '^favourite .*short\.txt').Count -eq 1) 'a recent file is there only when asked for'
Remove-Item "$recent\file-explorer-try.lnk"
# When Windows keeps no such list, the settings say so.
$tracks = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced'
$trackedBefore = (Get-ItemProperty $tracks).Start_TrackDocs
Set-ItemProperty $tracks Start_TrackDocs 0 -Type DWord
Start-App ''
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Set-Row 'Start' 2 @('{ENTER}') 'settings-start-no-list'
Start-Sleep 1
Shot 'recent-files-none'
Stop-App 'without a list of recent files'
if ($null -eq $trackedBefore) { Remove-ItemProperty $tracks Start_TrackDocs } else { Set-ItemProperty $tracks Start_TrackDocs $trackedBefore }

# The frosted themes, with a wallpaper that is hard to read on. The colours are those of the design at any place.
$env:FILE_EXPLORER_LOOK = $null
$wall = [Drawing.Bitmap]::new(1920, 1080)
$g = [Drawing.Graphics]::FromImage($wall)
$g.Clear([Drawing.Color]::White)
$g.FillRectangle([Drawing.Brushes]::DeepPink, 0, 0, 900, 600)
$g.Dispose()
$wall.Save("$root/wall.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
$wall.Dispose()
$env:FILE_EXPLORER_TEST_WALLPAPER = (Get-Item "$root/wall.jpg").FullName
foreach ($theme in 'frosted-dark', 'frosted-light') {
    "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nhidden no`nstart home`ntheme $theme`n" | Set-Content $settings -NoNewline
    Start-App "`"$names`""
    Send 'quart'
    foreach ($i in 1..60) { if (@(Get-Process comet).Count -eq 1) { break }; Start-Sleep -Milliseconds 100 }
    Start-Sleep 1
    Shot "look-$theme"
    # In the middle of the first tab's bar at the left, and far to the right.
    $picture = [Drawing.Bitmap]::new("$PWD/out/look-$theme.png")
    $lit, $far = $picture.GetPixel(330, 10), $picture.GetPixel(900, 640)
    $picture.Dispose()
    "the light of the wallpaper: $lit, far from it: $far"
    if ($theme -eq 'frosted-dark') {
        Check ($lit.R -gt $lit.G + 3) 'the colour of the wallpaper shines in from the top left'
        Check ([Math]::Abs($far.R - $far.G) -lt 12 -and $far.GetBrightness() -lt 0.2) 'and leaves the files dark'
    } else { Check ($far.GetBrightness() -gt 0.8) 'the light one is light' }
    Send '%{HOME}'
    Shot "look-$theme-home"
    Set-Row 'Look' 1 @() "settings-$theme"
    Stop-App "after $theme"
    Check (@((Get-Content $settings) -match '^wallpaper ').Count -eq 1) 'the light is kept for the next start'
}
# The one of the model, a very bright one, a very colourful one and one that is nearly white.
$rect = [Drawing.Rectangle]::new(0, 0, 1920, 1080)
foreach ($kind in 'bright', 'colourful', 'white') {
    $wall = [Drawing.Bitmap]::new(1920, 1080)
    $g = [Drawing.Graphics]::FromImage($wall)
    $first, $second = switch ($kind) { 'bright' { 'Yellow', 'Aqua' } 'colourful' { 'Red', 'Blue' } 'white' { 'White', 'WhiteSmoke' } }
    $brush = [Drawing.Drawing2D.LinearGradientBrush]::new($rect, [Drawing.Color]::FromName($first), [Drawing.Color]::FromName($second), 30)
    $g.FillRectangle($brush, $rect)
    if ($kind -eq 'colourful') {
        $i = 0
        foreach ($name in 'Lime', 'Magenta', 'Orange', 'Cyan', 'Red', 'Yellow', 'BlueViolet', 'HotPink') {
            $g.FillEllipse([Drawing.SolidBrush]::new([Drawing.Color]::FromName($name)), 230 * $i - 60, 90 * ($i % 3) + 300 * ($i % 2), 420, 420)
            $i++
        }
    }
    $g.Dispose()
    $wall.Save("$root/wall-$kind.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
    $wall.Dispose()
}
Copy-Item scripts/wallpaper.jpg "$root/wall-model.jpg"
foreach ($kind in 'model', 'bright', 'colourful', 'white') {
    $env:FILE_EXPLORER_TEST_WALLPAPER = (Get-Item "$root/wall-$kind.jpg").FullName
    foreach ($theme in 'frosted-dark', 'frosted-light') {
        "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nhidden no`nstart home`ntheme $theme`n" | Set-Content $settings -NoNewline
        Start-App "`"$names`""
        Send 'quart'
        foreach ($i in 1..60) { if (@(Get-Process comet).Count -eq 1) { break }; Start-Sleep -Milliseconds 100 }
        Start-Sleep 1
        Shot "wall-$kind-$theme"
        Stop-App "after $theme on $kind"
    }
}
Remove-Item env:FILE_EXPLORER_TEST_WALLPAPER
# A real new wallpaper while the program is open, set in both ways there are. Nobody touches the window meanwhile.
Add-Type -Path ./scripts/desktop.cs
$usualWall = [Desktop]::Now()
"the wallpaper of this machine: $usualWall"
foreach ($name in 'Red', 'Lime', 'Blue') {
    $wall = [Drawing.Bitmap]::new(1920, 1080)
    [Drawing.Graphics]::FromImage($wall).Clear([Drawing.Color]::FromName($name))
    $wall.Save("$root/new-$name.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
    $wall.Dispose()
}
[Desktop]::Set((Get-Item "$root/new-Red.jpg").FullName)
Start-Sleep 5
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nhidden no`nstart home`ntheme frosted-dark`n" | Set-Content $settings -NoNewline
Start-App "`"$names`""
function Light { $picture = [Drawing.Bitmap]::new(1, 1); [Drawing.Graphics]::FromImage($picture).CopyFromScreen(334, 14, 0, 0, $picture.Size); $c = $picture.GetPixel(0, 0); $picture.Dispose(); $c }
function Turns($to, $what) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do {
        $c = Light
        $rest = (@('R', 'G', 'B') | Where-Object { $_ -ne $to } | ForEach-Object { $c.$_ } | Measure-Object -Maximum).Maximum
        if ($c.$to -gt $rest + 6) { Check $true "$what after $($clock.ElapsedMilliseconds) ms"; return }
        Start-Sleep -Milliseconds 50
    } while ($clock.Elapsed.TotalSeconds -lt 12)
    "Windows says $([Desktop]::Now()), the light is $c"
    Check $false $what
}
Turns 'R' 'the light is that of the wallpaper that Windows shows'
[Desktop]::Set((Get-Item "$root/new-Lime.jpg").FullName)
Turns 'G' 'it follows a new wallpaper'
[Desktop]::SetNew((Get-Item "$root/new-Blue.jpg").FullName)
Turns 'B' 'and one that is set in the newer way'
# The same file with something else in it, as Windows itself does with the one it keeps.
Copy-Item "$root/new-Red.jpg" "$root/new-Blue.jpg"
[Desktop]::Set((Get-Item "$root/new-Blue.jpg").FullName)
Turns 'R' 'and a new picture with the old name'
Stop-App 'after new wallpapers'
if ($usualWall) { [Desktop]::Set($usualWall) }
$env:FILE_EXPLORER_LOOK = 'dark'

# Favourites, pinned with the key, with the star and from the menu, and shown on the Home page.
# The star is clicked where it is with much space between the items.
function Favourites { @((Get-Content $settings) -match '^favourite ') }
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Send 'quart'
Send '^d'
Send 'projects'
Send '^d'
Click 270 200
Point 308 140
Start-Sleep 1
Shot 'star'
Click 308 140
Click 335 97
Shot 'favourite-menu'
# It was one, thanks to the star. The menu takes it off, and the star brings it back.
Click 410 136
Point 270 200
Shot 'star-off'
Click 308 140
Send '{ESC}'
Send '%{HOME}'
Expect 'Home' 'to the favourites'
[Native.Mouse]::SetCursorPos(900, 600) | Out-Null
Start-Sleep 1
Shot 'favourites'
Send 'proj'
Send '{ENTER}'
Expect 'Projects 2026' 'a favourite folder opens'
Send '%{LEFT}'
Send 'quart'
Send '^d'
Send '^g'
Start-Sleep 1
Shot 'favourites-list'
Send '^g'
# A drive that comes or goes while a path is being typed leaves it alone.
Send '%{HOME}'
Expect 'Home' 'home before typing a path'
Set-Clipboard $names
Send '^l'
subst Y: (Get-Item "$root/target folder").FullName
Start-Sleep 1
Send '^v'
subst Y: /D
Start-Sleep 1
Send '{ENTER}'
Expect 'names' 'a drive that comes and one that goes do not end typing a path'
# One on a drive that is taken away, and one that is deleted.
subst X: (Get-Item "$root/target folder").FullName
GoTo 'X:\' 'X:'
Send 'inside'
Send '^d'
subst X: /D
Expect 'This PC' 'the drive of a favourite is gone'
[IO.File]::WriteAllText("$root/second/soon gone.txt", 'x')
GoTo "$root\second" 'second'
Send 'soon'
Send '^d'
Remove-Item "$root/second/soon gone.txt"
Send '%{HOME}'
Send 'inside'
Send '{ENTER}'
Expect 'Home' 'a favourite on a missing drive says so and stays here'
Shot 'favourite-not-connected'
Send 'soon'
Send '^d'
Stop-App 'after favourites'
$pinned = Favourites
$pinned
Check ($pinned.Count -eq 3 -and $pinned[0] -match '^favourite folder .*Projects 2026$' -and $pinned[1] -match 'own icon$' -and $pinned[2] -match 'X:.inside$') 'the right favourites are written down'

# Two windows that both change them.
Start-App "`"$names`""
$other = $app
Start-App "`"$names`""
Send 'short'
Send '^d'
Stop-App 'the second window'
$app = $other
[Native.Mouse]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
Start-Sleep 1
Send 'invoice'
Send '^d'
Stop-App 'the first window'
Check ((Favourites).Count -eq 5) 'neither window loses what the other pinned'
if (Compare-Object $before (Snapshot)) { throw 'Something in the test folder was changed' }
'ok: nothing was changed'

# Searching. What is found is opened, because the title of the window tells where that leads.
$tree = "$root/search"
$a, $e = [char]0xE0, [char]0xE9
$long = "\\?\$((Get-Item $root).FullName)\search\long"
foreach ($i in 1..6) { $long += "\a folder with a rather long name, number $i of six" }
foreach ($folder in "$tree/Perch$e no", "$tree/Relazione 2025", "$tree/Relazione 2026", "$tree/a/b/c/Citt$a nascosta",
    "$tree/a/b/c/Citt$a vecchia", "$tree/locked/secret place", "$tree/online/only elsewhere", "$long\deep target",
    "$tree/a/bad$([char]0xD800)name") {
    [IO.Directory]::CreateDirectory($folder) | Out-Null
}
foreach ($i in 1..30) { [IO.File]::WriteAllText("$tree/a/b/page $i of a long story about the sea and the wind.txt", 'x') }
[IO.File]::WriteAllText("$tree/perche si.txt", 'x')
New-Item -ItemType Junction "$tree/a/loop" -Target (Get-Item $tree).FullName | Out-Null
[IO.File]::SetAttributes("$tree/online", 'Directory, Offline')
icacls "$tree/locked" /deny "$($env:USERNAME):(RD)" | Out-Null
if ($LASTEXITCODE) { throw 'The locked folder could not be made' }
# Lists of folders tell the times of folders in them late, so each is asked for its own.
function TreeNow { Get-ChildItem $tree -Recurse -Force -ErrorAction Ignore | ForEach-Object { $_.Refresh(); "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } }
$treeBefore = TreeNow
# Slow machines need more than the usual minute and a half.
$pulse.at = [DateTime]::UtcNow.AddSeconds(150); $pulse.step = 'making many folders'
0..199 | ForEach-Object -ThrottleLimit 8 -Parallel {
    foreach ($year in 0..9) {
        $folder = "$using:root/deep/area $($_ % 10)/client $_/year $year"
        [IO.Directory]::CreateDirectory($folder) | Out-Null
        foreach ($n in 0..49) {
            $kind = if ($n -eq 7) { 'report' } else { 'document' }
            [IO.File]::Create("$folder/$kind $n of client $_ in year $year.txt").Dispose()
        }
    }
}
$pulse.at = [DateTime]::UtcNow
# What the title says about results.
function Found($words) { "$([char]0x201C)$words$([char]0x201D) in $($script:in)" }
function Find($words) { Send '^f'; Send $words }
function FindBelow($words) { Find $words; Send '{ENTER}'; Expect (Found $words) "search for $words"; Start-Sleep -Milliseconds 600 }
$in = 'search'
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
Start-App "`"$tree`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Find 'perche'
Shot 'filter'
Send '{DOWN}'
Send '{ENTER}'
Expect "Perch$e no" 'the filter finds letters with accents'
Send '%{LEFT}'
Expect 'search' 'back from there'
foreach ($words in 'rel*26', '2026 RELA', 'relazione?202?') {
    Find $words
    Send '{DOWN}'
    if ($words -match '\?') { Send '{RIGHT}' }
    Send '{ENTER}'
    Expect 'Relazione 2026' "the filter finds $words"
    Send '%{LEFT}'
    Expect 'search' 'back again'
}
Send '{ESC}'
Send 'relazione 2025'
Find 'nascosta'
Shot 'filter-nothing'
Send '{ESC}'
Send '{ENTER}'
Expect 'Relazione 2025' 'Esc brings back the folder with its selection'
Send '%{LEFT}'
Expect 'search' 'and back'
Find 'nuovo'
[IO.Directory]::CreateDirectory("$tree/nuovo arrivo") | Out-Null
Start-Sleep -Milliseconds 900
Send '{DOWN}'
Send '{ENTER}'
Expect 'nuovo arrivo' 'live updates while the folder is filtered'
Send '%{LEFT}'
Expect 'search' 'back from the new folder'
[IO.Directory]::Delete("$tree/nuovo arrivo")
Start-Sleep -Milliseconds 600

FindBelow 'citta'
Shot 'results'
Send '{DOWN}'
Send '{ENTER}'
Expect "Citt$a nascosta" 'a result opens'
Send '%{LEFT}'
Expect (Found 'citta') 'back to the results'
Send '^{ENTER}'
Expect 'c' 'the folder a result is in'
Send '{ENTER}'
Expect "Citt$a nascosta" 'with the result selected'
Send '%{LEFT}'
Send '%{LEFT}'
Expect (Found 'citta') 'to the results once more'
# Changing the words in the results searches again, and more words only pick from them.
Send '^f'
Send '{END}'
Send ' vecchia'
Start-Sleep -Milliseconds 700
Send '{DOWN}'
Send '{ENTER}'
Expect "Citt$a vecchia" 'more words pick from the results'
Send '%{LEFT}'
Expect (Found 'citta vecchia') 'and back to those'
Send '^f'
Send 'relazione'
Start-Sleep 1
Send '{DOWN}'
Send '{ENTER}'
Expect 'Relazione 2025' 'other words search again'
Send '%{LEFT}'
Send '{ESC}'
Expect 'search' 'Esc leaves the results'
Send '%{RIGHT}'
Expect (Found 'relazione') 'and forward leads to them again'
Send '{ESC}'

# Names and places that are difficult. Those that must not be opened stay unfound.
FindBelow 'deep target'
Shot 'results-long-path'
Send '{DOWN}'
Send '{ENTER}'
Expect 'deep target' 'a path of more than 260 characters'
Send '%{LEFT}'
Send '{ESC}'
FindBelow 'bad?name'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep -Milliseconds 500
$app.Refresh()
Check ($app.MainWindowTitle -like 'bad*name - Comet') 'a name that is not valid text'
Send '%{LEFT}'
Send '{ESC}'
foreach ($words in 'secret', 'elsewhere') {
    FindBelow $words
    Send '{DOWN}'
    Send '{ENTER}'
    Start-Sleep -Milliseconds 300
    Expect (Found $words) "nothing is found for $words"
    if ($words -eq 'secret') { Shot 'results-nothing' }
    Send '{ESC}'
}
FindBelow 'story'
Start-Sleep 1
Shot 'results-many'
Send '^g'
Send '{ESC}'

# With the mouse: the field, the button beside the box, the folder of a result, and the cross.
Click ((Width) - 119) 57
Send 'citta'
Click ((Width) - 50) 138
Expect (Found 'citta') 'the button for the subfolders'
Start-Sleep -Milliseconds 600
Point 293 219
Start-Sleep -Milliseconds 700
Shot 'results-list'
Click 293 219
Expect 'c' 'a click on the folder of a result'
Send '%{LEFT}'
Click ((Width) - 24) 57
Expect 'search' 'the cross ends the search'
Send '^g'

# Two panes, a tab left during a search, Home, and a drive that is taken away.
Send '^p'
FindBelow 'relazione'
Send '{F6}'
Expect 'search' 'the other pane is not searched'
Find 'perche'
Shot 'search-two-panes'
Send '{ESC}'
Send '^p'
GoTo "$root\deep" 'deep'
$in = 'deep'
Find '*'
Send '{ENTER}'
Send '^t'
Expect 'Home' 'a tab opened during a search'
Send '^1'
Expect (Found '*') 'and back'
Start-Sleep 2
Shot 'results-100000'
Send '{ESC}'
Expect 'deep' 'left the results'
Send '%{HOME}'
Expect 'Home' 'to the Home page'
Find 'docu'
Shot 'filter-home'
Send '{DOWN}'
Send '{ENTER}'
Expect 'Documents' 'the filter on the Home page'
subst X: (Get-Item "$root/deep").FullName
GoTo 'X:\' 'X:'
Find 'report'
Send '{ENTER}'
subst X: /D
Expect 'This PC' 'a drive that is taken away during a search'
Stop-App 'after searching'
Get-Content $settings
Check (-not (Select-String -Path $settings -Pattern 'citta|relazione|report|results')) 'the settings do not tell what was searched for'
$changes = Compare-Object $treeBefore (TreeNow)
$changes | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }
if ($changes) { throw 'Searching changed something' }
'ok: searching changed nothing'
icacls "$tree/locked" /remove:d $env:USERNAME | Out-Null

# Thumbnails. Every picture has a colour of its own, which is looked for on the screen.
$photos = "$root/photos"
New-Item -ItemType Directory $photos, "$root/many" -Force | Out-Null
$jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
$png = [Drawing.Imaging.ImageFormat]::Png
function Paint($file, $w, $h, $colour, $format, $alpha = 255, $text = '') {
    $depth = if ($alpha -lt 255) { [Drawing.Imaging.PixelFormat]::Format32bppArgb } else { [Drawing.Imaging.PixelFormat]::Format24bppRgb }
    $picture = [Drawing.Bitmap]::new($w, $h, $depth)
    $g = [Drawing.Graphics]::FromImage($picture)
    $g.Clear([Drawing.Color]::FromArgb($alpha, $colour[0], $colour[1], $colour[2]))
    if ($text) { $g.DrawString($text, [Drawing.Font]::new('Arial', $h / 4), [Drawing.Brushes]::White, 20, 20) }
    $g.Dispose()
    $picture.Save($file, $format)
    $picture.Dispose()
}
$colours = @{ landscape = 200, 30, 120; portrait = 30, 160, 60; panorama = 220, 150, 20; tiny = 40, 90, 230; online = 30, 200, 200; huge = 150, 60, 220; small = 120, 200, 40 }
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making pictures'
Paint "$photos/landscape.jpg" 3000 2000 $colours.landscape $jpeg
Paint "$photos/portrait.jpg" 2000 3000 $colours.portrait $jpeg
Paint "$photos/panorama with a name that needs several lines.png" 4000 600 $colours.panorama $png
Paint "$photos/tiny.png" 32 24 $colours.tiny $png
Paint "$photos/half see-through.png" 400 400 (255, 0, 0) $png 128
Paint "$photos/huge.jpg" 12000 9000 $colours.huge $jpeg
Paint "$photos/online only.jpg" 800 600 $colours.online $jpeg
[IO.File]::SetAttributes("$photos/online only.jpg", 'Offline')
# Of this one Windows has a small thumbnail from before.
Paint "$photos/online with a small thumbnail.jpg" 800 600 $colours.small $jpeg
Add-Type -Path ./scripts/native.cs
"a thumbnail of $([Thumbnail]::Make((Get-Item "$photos/online with a small thumbnail.jpg").FullName, 96)) pixels was made"
[IO.File]::SetAttributes("$photos/online with a small thumbnail.jpg", 'Offline')
[IO.File]::WriteAllBytes("$photos/damaged.jpg", [byte[]](1..255))
[IO.File]::WriteAllBytes("$photos/cut off.jpg", [IO.File]::ReadAllBytes("$photos/portrait.jpg")[0..4000])
[IO.File]::WriteAllBytes("$photos/empty.png", @())
'text' | Set-Content "$photos/notes.txt"
foreach ($n in 'video.mp4', 'document.pdf', 'letter.docx') { [IO.File]::WriteAllBytes("$photos/$n", [byte[]](1..100)) }
foreach ($n in 0..39) { Paint "$root/base$n.jpg" 1600 1200 ((60 + 4 * $n), (200 - 4 * $n), (($n * 37) % 200)) $jpeg 255 "$n" }
foreach ($n in 1..4000) { [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/many/IMG_20261222_$n.jpg") }
$pulse.at = [DateTime]::UtcNow

# What shows whether thumbnails are sharp: small text, fine lines, nature, and round edges on nothing.
. ./scripts/scenes.ps1
New-Item -ItemType Directory "$root/sharp" | Out-Null
[Scenes]::Page("$root/sharp/a screenshot.png", $png, 1920, 1080)
[Scenes]::Page("$root/sharp/a page.jpg", $jpeg, 2400, 1800)
[Scenes]::Page("$root/sharp/a small page.png", $png, 400, 300)
[Scenes]::Nature("$root/sharp/nature.jpg", $jpeg, 2400, 1800)
$round = [Drawing.Bitmap]::new(600, 600, [Drawing.Imaging.PixelFormat]::Format32bppArgb)
$g = [Drawing.Graphics]::FromImage($round)
$g.SmoothingMode = 'AntiAlias'
$g.FillEllipse([Drawing.Brushes]::White, 30, 30, 260, 260)
$g.FillEllipse([Drawing.Brushes]::Black, 310, 310, 260, 260)
$g.DrawEllipse([Drawing.Pen]::new([Drawing.Color]::Orange, 12), 320, 40, 240, 240)
$g.Dispose()
$round.Save("$root/sharp/round.png", $png)
$round.Dispose()

# Whether a colour is on the screen, waiting for it a while.
function Seen($colour, $seconds = 10, $from = 210) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "colour $colour"
    $until = [DateTime]::UtcNow.AddSeconds($seconds)
    do {
        $picture = [Drawing.Bitmap]::new(1000, 700)
        [Drawing.Graphics]::FromImage($picture).CopyFromScreen(4, 4, 0, 0, $picture.Size)
        # Larger than the steps, so that nothing on screen is missed.
        for ($y = 130; $y -lt 690; $y += 6) {
            for ($x = $from; $x -lt 980; $x += 6) {
                $c = $picture.GetPixel($x, $y)
                if ([Math]::Abs($c.R - $colour[0]) -lt 9 -and [Math]::Abs($c.G - $colour[1]) -lt 9 -and [Math]::Abs($c.B - $colour[2]) -lt 9) { return $true }
            }
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $until)
    $false
}
function Zoom($x, $y, $by) {
    Point $x $y
    [Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
    [Native.Mouse]::mouse_event(0x800, 0, 0, $by, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    [Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
# Smooth scrolling: whatever moves the page, only the item under the mouse is highlighted.
function Highlight {
    $picture = [Drawing.Bitmap]::new(1000, 700)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(4, 4, 0, 0, $picture.Size)
    $box = 9999, 9999, 0, 0
    $hovered = [Drawing.Color]::FromArgb(0x29, 0x29, 0x29).ToArgb()
    for ($y = 130; $y -lt 690; $y += 3) {
        for ($x = 215; $x -lt 975; $x += 3) {
            # Several dots beside each other, because the soft edge of a letter can have this grey too.
            if (-not (@(0, 1, 2, 3) | Where-Object { $picture.GetPixel($x + $_, $y).ToArgb() -ne $hovered })) {
                $box = [Math]::Min($box[0], $x), [Math]::Min($box[1], $y), [Math]::Max($box[2], $x), [Math]::Max($box[3], $y)
            }
        }
    }
    $box
}
function Follows($what) {
    Start-Sleep -Milliseconds 700
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    $m = [Drawing.Point]::Empty
    [Native.Mouse]::ClientToScreen($app.MainWindowHandle, [ref]$m) | Out-Null
    $x, $y = (500 + $m.X - 4), (400 + $m.Y - 4)
    $b = Highlight
    Check ($b[0] -le $x -and $b[2] -ge $x -and $b[1] -le $y -and $b[3] -ge $y -and $b[2] - $b[0] -lt 135 -and $b[3] - $b[1] -lt 135) "$what`: the highlight is at $b and the mouse at $x $y"
}
function Wheel($by) { [Native.Mouse]::mouse_event(0x800, 0, 0, $by, [UIntPtr]::Zero) }
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
Start-App "`"$root/big`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Point 500 380
Point 500 400
Follows 'before scrolling'
Wheel -120
Follows 'after one click of the wheel'
foreach ($i in 1..6) { Wheel -120; Start-Sleep -Milliseconds 50 }
Follows 'after several clicks'
Wheel -120; Start-Sleep -Milliseconds 60; Wheel 120; Wheel 120
Follows 'after turning around'
foreach ($i in 1..9) { Wheel -30; Start-Sleep -Milliseconds 15 }
Follows 'after a touchpad'
Send '{PGDN}'
Send '{PGDN}'
Follows 'after a key'
Send '^i'
Shot 'gliding'
Send '^i'
Click 977 600
Start-Sleep -Milliseconds 700
Check ((Highlight)[2] -eq 0) 'no item is highlighted while the mouse is on the scrollbar'
Point 500 400
Follows 'after the scrollbar'
Stop-App 'after scrolling'

# The processes that the program started for one purpose.
function Others($which) { Get-CimInstance Win32_Process -Filter "Name='comet.exe' AND ParentProcessId=$($app.Id)" | Where-Object CommandLine -Match $which }
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
$photosBefore = Get-ChildItem $photos | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
Start-App "`"$photos`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Send '{ESC}'
foreach ($n in 'portrait', 'landscape', 'panorama', 'tiny') { Check (Seen $colours[$n]) "a thumbnail of $n" }
Check (Seen (141, 14, 16)) 'half see-through lets the background through'
Shot 'photos-small'
Check (@(Others 'photo-helper').Count -eq 1) 'new thumbnails of photos are made in a process of their own'
Check (Seen $colours.huge 60) 'a thumbnail of a huge picture'
Check (-not (Seen $colours.online 1)) 'a file that is only online is not opened for its thumbnail'
Check (Seen $colours.small) 'but a small thumbnail that Windows has is shown'
Send '^i'
Zoom 400 200 120
Zoom 400 200 120
Start-Sleep 2
Shot 'photos-medium'
Send '^{+}'
Send '^{+}'
Start-Sleep 2
Shot 'photos-large'
Zoom 400 200 -120
# Nothing holds on to the pictures.
foreach ($file in Get-ChildItem $photos -File) { [IO.File]::Open($file.FullName, 'Open', 'Read', 'None').Dispose() }
'ok: every picture could be opened by one program alone'
if (Compare-Object $photosBefore (Get-ChildItem $photos | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" })) { throw 'The pictures were changed' }
# The same picture with other contents.
Send '^i'
Paint "$photos/huge.jpg" 900 600 (250, 250, 90) $jpeg
Send 'huge'
Check (Seen (250, 250, 90)) 'a changed picture gets a new thumbnail'
Send '^d'
Send '%{HOME}'
Check (Seen (250, 250, 90)) 'a favourite has a thumbnail on the Home page'
Shot 'favourite-photo'
# Leaving while thumbnails are being made: another tab, another size, a second pane, and a drive
# that disappears.
GoTo "$root\many" 'many'
Send '^t'
Expect 'Home' 'a tab opened while thumbnails are being made'
Send '^1'
Expect 'many' 'and back'
Send '^{-}'
Send '^p'
Send '^{+}'
Send '{END}'
Start-Sleep 2
Shot 'photos-two-panes'
Send '^p'
subst X: (Get-Item "$root/many").FullName
GoTo 'X:\' 'X:'
Send '{PGDN}'
subst X: /D
Expect 'This PC' 'a drive that disappears while thumbnails are being made'
# The memory is given back within some seconds, and everything still draws, also when coming back.
Start-Sleep 5
Send '^i'
Shot 'after-photos'
Send '^i'
GoTo $photos 'photos'
Check (Seen $colours.landscape) 'thumbnails come back after their memory was given back'
Stop-App 'after thumbnails'
Start-Sleep 1
Check (-not (Get-Process comet -ErrorAction Ignore)) 'the process for photos ends with the window'
# When that process crashes or hangs, Windows makes the thumbnails in the usual way.
foreach ($way in 'photos', 'photos-hang', 'photos-full') {
    $new = "$root/new $way"
    New-Item -ItemType Directory $new | Out-Null
    foreach ($n in 'landscape', 'portrait') { Paint "$new/$n.jpg" 2400 1600 $colours[$n] $jpeg }
    $env:FILE_EXPLORER_TEST_CRASH = $way
    Start-App "`"$new`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    [Native.Mouse]::SetCursorPos(900, 650) | Out-Null
    foreach ($n in 'landscape', 'portrait') { Check (Seen $colours[$n] 20) "a thumbnail of $n all the same ($way)" }
    Stop-App "after $way"
}
$env:FILE_EXPLORER_TEST_CRASH = $null
$text = Get-Content "$root/settings/crashes.txt" -Raw
$text
Check ($text -match 'photo helper \|  \| ended with code 0xc0000005' -and $text -notmatch 'landscape|portrait') 'the crash is noted, without names of files'
Check (@($text -split "`n" -match 'photo helper').Count -le 9) 'and it is not started again and again'
Remove-Item "$root/settings/crashes.txt"
# It goes when there is nothing to do.
$new = "$root/new idle"
New-Item -ItemType Directory $new | Out-Null
Paint "$new/landscape.jpg" 2400 1600 $colours.landscape $jpeg
Start-App "`"$new`""
Check (Seen $colours.landscape) 'one new thumbnail'
Start-Sleep 24
Check (@(Others 'photo-helper').Count -eq 0) 'the process for photos ends when there is nothing to do'
Paint "$new/portrait.jpg" 2400 1600 $colours.portrait $jpeg
Check (Seen $colours.portrait) 'and another one is started for the next'
Stop-App 'after resting'
. ./scripts/try-photos.ps1
. ./scripts/try-videos.ps1
. ./scripts/try-stay.ps1
. ./scripts/try-more.ps1
. ./scripts/try-in-place.ps1
. ./scripts/try-boxes.ps1
. ./scripts/try-weights.ps1
Get-Content $settings
Check (Select-String -Path $settings -Pattern '^pictures \d+$') 'the size of the tiles is remembered'
# The preview pane. In this window it is 290 wide, from 694.
$pane = "$root/pane"
$wrong = [Collections.Generic.List[string]]::new()
New-Item -ItemType Directory $pane, "$pane/a folder" | Out-Null
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making files for the preview pane'
function Picture($file, $w, $h, $first, $second, $turned) {
    $picture = [Drawing.Bitmap]::new($w, $h, [Drawing.Imaging.PixelFormat]::Format24bppRgb)
    $g = [Drawing.Graphics]::FromImage($picture)
    $g.Clear([Drawing.Color]::FromArgb($second[0], $second[1], $second[2]))
    $g.FillRectangle([Drawing.SolidBrush]::new([Drawing.Color]::FromArgb($first[0], $first[1], $first[2])), 0, 0, $w / 2, $h)
    $g.Dispose()
    if ($turned) {
        $note = [Activator]::CreateInstance([Drawing.Imaging.PropertyItem], $true)
        $note.Id = 0x112; $note.Type = 3; $note.Len = 2; $note.Value = [byte[]]($turned, 0)
        $picture.SetPropertyItem($note)
    }
    $picture.Save($file, $jpeg)
    $picture.Dispose()
}
# Pages of a colour each, with a number and small text.
function Pdf($file, $colours) {
    $parts = [Collections.Generic.List[string]]::new()
    $parts.Add('<</Type/Catalog/Pages 2 0 R>>')
    $kids = foreach ($n in 0..($colours.Count - 1)) { "$(4 + 2 * $n) 0 R" }
    $parts.Add("<</Type/Pages/Count $($colours.Count)/Kids[$($kids -join ' ')]>>")
    $parts.Add('<</Type/Font/Subtype/Type1/BaseFont/Helvetica>>')
    foreach ($n in 0..($colours.Count - 1)) {
        $c = $colours[$n] | ForEach-Object { ($_ / 255).ToString('0.0000', [cultureinfo]::InvariantCulture) }
        $lines = foreach ($l in 1..30) { "(Line $l of the page, in the size of an ordinary letter.) Tj T*" }
        $draw = "$c rg 0 0 595 842 re f 0 g BT /F 60 Tf 60 740 Td (Page $($n + 1)) Tj ET BT /F 11 Tf 14 TL 60 700 Td $($lines -join ' ') ET"
        $parts.Add("<</Type/Page/Parent 2 0 R/MediaBox[0 0 595 842]/Resources<</Font<</F 3 0 R>>>>/Contents $(5 + 2 * $n) 0 R>>")
        $parts.Add("<</Length $($draw.Length)>>stream`n$draw`nendstream")
    }
    $text = "%PDF-1.4`n"
    $places = foreach ($n in 1..$parts.Count) { $text.Length.ToString('0000000000'); $text += "$n 0 obj`n$($parts[$n - 1])`nendobj`n" }
    $start = $text.Length
    $text += "xref`n0 $($parts.Count + 1)`n0000000000 65535 f `n$(($places | ForEach-Object { "$_ 00000 n `n" }) -join '')"
    $text += "trailer<</Size $($parts.Count + 1)/Root 1 0 R>>`nstartxref`n$start`n%%EOF`n"
    [IO.File]::WriteAllText($file, $text, [Text.Encoding]::ASCII)
}
$left, $right = (200, 40, 60), (40, 70, 200)
Picture "$pane/photo.jpg" 4000 3000 $left $right 0
# The camera was turned: what is left in the file is at the top, and right is at the bottom.
[Scenes]::Nature("$pane/view.jpg", $jpeg, 4000, 3000)
Picture "$pane/upright.jpg" 4000 3000 (210, 120, 20) (20, 130, 130) 6
Picture "$pane/little.png" 40 30 (170, 20, 170) (170, 20, 170) 0
Picture "$pane/online.jpg" 800 600 (90, 180, 20) (90, 180, 20) 0
[IO.File]::SetAttributes("$pane/online.jpg", 'Offline')
[IO.File]::WriteAllBytes("$pane/broken.jpg", [byte[]](1..255))
$whole = [IO.File]::ReadAllBytes("$pane/photo.jpg")
[IO.File]::WriteAllBytes("$pane/cut.jpg", $whole[0..($whole.Length / 2)])
$sheets = (230, 190, 90), (90, 190, 230), (190, 230, 90), (230, 120, 190)
Pdf "$pane/document.pdf" ($sheets + (1..36 | ForEach-Object { , (250, 250, 250) }) + , (120, 90, 200))
[IO.File]::WriteAllBytes("$pane/nonsense.pdf", [byte[]](1..255))
Copy-Item scripts/files/* $pane
"First line`tof a text`r`n" + ((1..6000 | ForEach-Object { "$_. A line that is long enough to need more than one row in the pane, with Citt$([char]0xE0)." }) -join "`r`n") | Set-Content "$pane/text.txt"
[IO.File]::WriteAllText("$pane/old.txt", "Citt$([char]0xE0) pi$([char]0xF9) bella", [Text.Encoding]::Latin1)
[IO.File]::Create("$pane/empty.txt").Dispose()
[IO.File]::WriteAllBytes("$pane/data.xyz", [byte[]](0..255))
$sound = [IO.BinaryWriter]::new([IO.File]::Create("$pane/sound.wav"))
$sound.Write([Text.Encoding]::ASCII.GetBytes('RIFF')); $sound.Write(36 + 64000); $sound.Write([Text.Encoding]::ASCII.GetBytes('WAVEfmt '))
$sound.Write(16); $sound.Write([int16]1); $sound.Write([int16]1); $sound.Write(8000); $sound.Write(16000); $sound.Write([int16]2); $sound.Write([int16]16)
$sound.Write([Text.Encoding]::ASCII.GetBytes('data')); $sound.Write(64000)
foreach ($n in 0..31999) { $sound.Write([int16](3000 * [Math]::Sin($n / 3))) }
$sound.Dispose()
$paneBefore = Get-ChildItem $pane | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }

function Bench($name, $folder, $options) {
    # Some take longer than the 90 seconds after which nothing seems to happen any more.
    $pulse.at = [DateTime]::UtcNow.AddSeconds(45); $pulse.step = $name
    $where = if ($folder) { "`"$folder`"" }
    $p = Start-Process $exe "--bench `"$PWD/out/$name.txt`" $options $where" -PassThru
    if (-not $p.WaitForExit(120000)) { $p.Kill(); throw "Measuring $name did not finish" }
    $report = Get-Content "out/$name.txt" -Raw
    $report
    "::notice title=Measured on a GitHub machine without a graphics card, $name::$($report.Trim() -replace "`r?`n", '%0A')"
}
# Needs what is above to measure.
. ./scripts/try-columns.ps1
. ./scripts/try-bin.ps1
# The very first PDF on this machine, with the start of the helper. Its password asks for the same part of Windows.
New-Item -ItemType Directory "$root/first" | Out-Null
Copy-Item "$pane/password.pdf" "$root/first"
# In a window of the size that Windows chooses on this screen there is no room for the pane.
"file-explorer settings 1`nstart tabs`nshown 0`nwindow 4 4 1000 700 96 normal" | Set-Content "$root/pane.txt"
Bench 'bench-first-pdf' "$root/first" "--preview --settings `"$root/pane.txt`""
Check ((Get-Content out/bench-first-pdf.txt -Raw) -notmatch 'nothing shown') 'the pane was open while it was measured'
function InPane($colour, $seconds = 10) { Seen $colour $seconds 706 }
function Helpers { @(Others 'for-preview').Count }
# Whether another program could rename, replace or delete it: nobody may have it open.
function Free($file, $what) {
    foreach ($i in 1..40) {
        try { [IO.File]::Open($file, 'Open', 'Read', 'None').Dispose(); "ok: $what"; return } catch { Start-Sleep -Milliseconds 100 }
    }
    Check $false $what
}
# Waits for the line of text below what is known about a file, which ends at 380.
function Message($what) {
    $started = [DateTime]::UtcNow; $pulse.at = $started; $pulse.step = $what
    do {
        $picture = [Drawing.Bitmap]::new(200, 26)
        [Drawing.Graphics]::FromImage($picture).CopyFromScreen(722, 390, 0, 0, $picture.Size)
        foreach ($y in 0..25) { foreach ($x in 0..199) { if ($picture.GetPixel($x, $y).G -gt 110) { "ok: $what, $([int]([DateTime]::UtcNow - $started).TotalMilliseconds) ms after looking for it"; return } } }
        Start-Sleep -Milliseconds 50
    } while (([DateTime]::UtcNow - $started).TotalSeconds -lt 15)
    Check $false $what
}
# Waits until the bar of the player has begun to fill.
function Plays($what) {
    $started = [DateTime]::UtcNow; $pulse.at = $started; $pulse.step = $what
    do {
        $picture = [Drawing.Bitmap]::new(1, 24)
        [Drawing.Graphics]::FromImage($picture).CopyFromScreen(762, 291, 0, 0, $picture.Size)
        foreach ($y in 0..23) { $c = $picture.GetPixel(0, $y); if ($c.B - $c.R -gt 80) { "ok: $what"; return } }
        Start-Sleep -Milliseconds 50
    } while (([DateTime]::UtcNow - $started).TotalSeconds -lt 15)
    Check $false $what
}
function Pick($name) { Send '{ESC}'; Start-Sleep -Milliseconds 700; Send $name }
Remove-Item $settings
Start-App "`"$pane`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(640, 680) | Out-Null
Check ((Helpers) -eq 0) 'no helper runs while the pane is closed'
Pick 'photo'
Send '%p'
Check ((InPane $left) -and (InPane $right)) 'a photo in the preview pane'
Shot 'pane-photo'
$helper = Get-Process -Id @(Others 'for-preview')[0].ProcessId
Check ($helper -and [Rights]::Of($helper.Handle) -eq 0x1000 -and [Rights]::Of($app.Handle) -ge 0x2000) 'the helper may not change files'
Free "$pane/photo.jpg" 'the photo in the pane is not held on to'
Pick 'upright'
Check (InPane (210, 120, 20)) 'a photo of a turned camera'
Shot 'pane-upright'
$picture = [Drawing.Bitmap]::new("$PWD/out/pane-upright.png")
$rows = foreach ($y in 130..690) { $c = $picture.GetPixel(840, $y); if ($c.R -gt 195 -and $c.B -lt 40) { $y } }
$others = foreach ($y in 130..690) { $c = $picture.GetPixel(840, $y); if ($c.R -lt 40 -and $c.G -gt 115 -and $c.B -gt 115) { $y } }
$picture.Dispose()
Check ($rows.Count -gt 150 -and [Math]::Abs($rows.Count - $others.Count) -lt 6 -and $rows[-1] -lt $others[0]) "it is upright: rows $($rows[0]) to $($rows[-1]), then $($others[0]) to $($others[-1])"
Pick 'little'
Check (InPane (170, 20, 170)) 'a small picture'
Shot 'pane-little'
Pick 'online'
Check (-not (InPane (90, 180, 20) 2)) 'a picture that is only online is not opened'
Shot 'pane-online'
Pick 'broken'
Message 'a message for a damaged picture'
Shot 'pane-broken'
# The line about its type is there from the start, and Windows tells the words a moment later.
$picture = [Drawing.Bitmap]::new("$PWD/out/pane-broken.png")
$words = foreach ($y in 312..324) { foreach ($x in 816..900) { if ($picture.GetPixel($x, $y).G -gt 150) { 1 } } }
$picture.Dispose()
Check ($words.Count -gt 20) "the pane tells what type a file is: $($words.Count) dots"
Pick 'cut'
Check (InPane $left) 'the part of a picture that is there'
Shot 'pane-cut'
Pick 'text'
Start-Sleep 1
Shot 'pane-text'
Send '%{PGDN}'
Send '%{PGDN}'
Drag 730 320 @(@(800, 350), @(930, 420))
Shot 'pane-text-marked'
Send '^c'
$copied = "$(Get-Clipboard -Raw)"
Check ($copied.Length -gt 60 -and $copied -match 'A line that is long') "marked text can be copied: $($copied.Length) characters"
foreach ($n in 'empty', 'old', 'data', 'a folder') { Pick $n; Start-Sleep 1; Shot "pane-$($n -replace ' ', '-')" }
Pick 'password'
Message 'a message for a PDF with a password'
Shot 'pane-password'
Pick 'document'
Check (InPane $sheets[0] 20) 'the first page of a PDF'
Shot 'pane-pdf'
Point 840 400
foreach ($i in 1..6) { Wheel -120; Start-Sleep -Milliseconds 40 }
Check (InPane $sheets[1]) 'its second page after scrolling'
Start-Sleep 1
Shot 'pane-pdf-scrolled'
# To and fro, so that the first page is dropped twice before coming back.
foreach ($way in 'DN', 'DN', 'UP', 'DN', 'UP', 'UP', 'UP', 'UP') { Send "%{PG$way}" }
Check (InPane $sheets[0]) 'its first page again after scrolling to and fro'
Shot 'pane-pdf-back'
foreach ($i in 1..6) { Wheel -120; Start-Sleep -Milliseconds 40 }
Start-Sleep 1
$bar = (Width) - 10
Drag $bar 300 @(@($bar, 500), @($bar, 695))
Check (InPane (120, 90, 200)) 'its last page after dragging the scrollbar'
Shot 'pane-pdf-end'
Free "$pane/document.pdf" 'a document in the pane is not held on to'
[Native.Mouse]::SetCursorPos(640, 680) | Out-Null
# Wide and narrow.
$edge = (Width) - 290
Drag $edge 400 @(@(($edge - 80), 400), @(($edge - 200), 400))
Start-Sleep 1
Shot 'pane-wide'
Stop-App 'with a document in the pane'
Check (Select-String -Path $settings -Pattern '^preview open \d+$') 'that the pane is open and its width are remembered'
Start-Sleep 1
Check (-not (Get-Process comet -ErrorAction Ignore)) 'the helper ends with the window'
Start-App ''
[Native.Mouse]::SetCursorPos(400, 680) | Out-Null
Check ((Helpers) -eq 0) 'no helper runs while nothing is selected'
GoTo $pane 'pane'
Drag ($edge - 200) 400 @(@(($edge - 80), 400), @($edge, 400))
# A video plays only when asked to.
Pick 'video'
Start-Sleep 2
Shot 'pane-video'
Send ' '
Plays 'a video plays'
Shot 'pane-video-plays'
Send ' '
Start-Sleep 1
Shot 'pane-video-paused'
Click 820 299
Start-Sleep 1
Shot 'pane-video-sought'
Free "$pane/video.mp4" 'a paused video is not held on to'
Pick 'turned'
Start-Sleep 1
Send ' '
Start-Sleep 1
Shot 'pane-video-turned'
Pick 'sound'
Start-Sleep 1
Send ' '
Start-Sleep 1
Shot 'pane-sound'
# Something else happens to what is shown.
Pick 'little'
Check (InPane (170, 20, 170)) 'a small picture after a sound'
Picture "$pane/little.png" 200 150 (20, 220, 130) (20, 220, 130) 0
Check (InPane (20, 220, 130)) 'a picture that changes on disk changes in the pane'
Remove-Item "$pane/little.png"
Start-Sleep 2
Check (-not (InPane (20, 220, 130) 0)) 'a deleted picture leaves the pane'
$paneNow = Get-ChildItem $pane | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
if (Compare-Object ($paneBefore -notmatch '^little') $paneNow) { throw 'The files shown in the pane were changed' }
'ok: the files shown in the pane were not changed'
# A drive that is taken away while its video plays.
subst X: (Get-Item $pane).FullName
GoTo 'X:\' 'X:'
Pick 'video'
Start-Sleep 1
Send ' '
Plays 'a video on another drive plays'
subst X: /D
Expect 'This PC' 'a drive that disappears while its video plays'
GoTo $pane 'pane'
Pick 'photo'
Check (InPane $left) 'a photo after that'
# Two panes beside it need a window a little wider. Then a tab, and a narrow window.
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1020, 700, $true) | Out-Null
Send '^p'
Start-Sleep 1
Shot 'pane-two-panes'
Send '{F6}'
Check (InPane $left) 'the pane is about the other of two panes'
Send '^p'
Send '^t'
Start-Sleep 1
Check (-not (InPane $left 0)) 'the pane follows the tab'
Send '^w'
Check (InPane $left) 'and comes back'
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 420, 700, $true) | Out-Null
Start-Sleep 1
Shot 'pane-narrow'
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Check (InPane $left) 'the pane after the window was narrow'
Send '%p'
Start-Sleep 1
Check ((Helpers) -eq 0) 'closing the pane ends the helper'
Send '%p'
Check (InPane $left) 'opening it again starts another'
Others 'for-preview' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Pick 'upright'
Check (InPane (210, 120, 20)) 'a helper that was ended is replaced'
Send '%p'
Start-Sleep 1
Stop-App 'after the preview pane'
Start-App "`"$pane`""
Pick 'photo'
Send '%p'
Check ((InPane $left) -and (Helpers) -eq 1) 'a helper to be left behind'
Stop-Process -Id $app.Id -Force
Start-Sleep 1
Check (-not (Get-Process comet -ErrorAction Ignore)) 'the helper ends also when the window is ended from outside'

# A crash leaves a note beside the settings, without names of files.
$notes = "$root/settings/crashes.txt"
Check (-not (Test-Path $notes)) 'nothing has crashed so far'
$env:FILE_EXPLORER_TEST_CRASH = 'window'
$crashed = Start-Process $exe "--settings `"$settings`"" -PassThru
Check ($crashed.WaitForExit(30000) -and $crashed.ExitCode -ne 0) 'it crashes when told to'
foreach ($who in 'helper', 'codec') {
    $env:FILE_EXPLORER_TEST_CRASH = $who
    Remove-Item $settings -ErrorAction Ignore
    Start-App "`"$pane`""
    # Without settings the window has the size Windows gives it, which is too narrow for a preview on this screen.
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Pick 'photo'
    Send '%p'
    Start-Sleep 4
    Stop-App "after a crash of the helper ($who)"
}
$env:FILE_EXPLORER_TEST_CRASH = $null
$text = Get-Content $notes -Raw
$text
$lines = $text.Trim() -split "`n"
Check ($lines[0] -match "^$([regex]::Escape($version)) \| \d{4}-\d\d-\d\d \d\d:\d\d:\d\d UTC \| main \| src.win.store\.rs:\d+:\d+ \| made for a test with") 'a note about the window'
Check ($text -match 'preview helper \| src.win.store\.rs' -and $text -match 'preview helper \|  \| ended with code 0xc0000005') 'and about the helper'
Check ($text -notmatch 'someone|secret') 'without names of files'

# Sharpness, to look at. Then the same at 125%, as on the laptop: SPI_SETLOGICALDPIOVERRIDE is what
# older settings of Windows used, in steps from the usual scaling. Not every machine has it.
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
Start-App "`"$root/sharp`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Start-Sleep 3
Shot 'sharp-100'
# To tiles of 72.
foreach ($i in 1..2) { Send '^{+}' }
Start-Sleep 2
Shot 'sharp-100-72'
# The orange ring on nothing must not turn yellow at its soft edges.
$picture = [Drawing.Bitmap]::new("$PWD/out/sharp-100-72.png")
$orange = $yellow = 0
foreach ($y in 140..182) {
    foreach ($x in 786..830) {
        $c = $picture.GetPixel($x, $y)
        if ($c.R -gt 100 -and $c.B -lt 40) { if ($c.G -gt 0.77 * $c.R) { $yellow++ } else { $orange++ } }
    }
}
$picture.Dispose()
Check ($orange -gt 40 -and $yellow -eq 0) "a see-through picture keeps its colours: $orange orange and $yellow yellow pixels"
foreach ($i in 1..4) { Send '^{+}' }
Start-Sleep 2
Shot 'sharp-100-large'
foreach ($i in 1..4) { Send '^{-}' }
Send 'a page'
Send '%p'
Start-Sleep 2
Shot 'sharp-pane-100'
[Native.Screen]::SetThreadDpiAwarenessContext(-4) | Out-Null
[Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
Start-Sleep 3
$dpi = [Native.Screen]::GetDpiForWindow($app.MainWindowHandle)
"the window has $dpi dpi"
if ($dpi -ne 96) {
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Start-Sleep 2
    Shot 'sharp-125'
    GoTo $names 'names'
    Send 'quart'
    Start-Sleep 1
    Shot 'look-125'
    Ticks-At-125
    Set-Row 'Look' 1 @() 'look-125-settings'
    Send '%p'
    Send '^p'
    Send '%{HOME}'
    Start-Sleep 1
    Shot 'look-125-two-panes'
    Send '^p'
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
    Start-Sleep 3
    Check ([Native.Screen]::GetDpiForWindow($app.MainWindowHandle) -eq 96) 'back at the usual scaling'
}
Stop-App 'after looking at sharpness'
. ./scripts/try-icons.ps1

# The buttons, menus and tips of the new look, by mouse and by keyboard alone.
$wrong = $null
Remove-Item $settings
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Start-Sleep 1
Point 158 97
Start-Sleep 1
Shot 'look-tip'
# Menus appear in 0.15 seconds, which these catch.
Point 335 97
Button 2; Button 4
foreach ($i in 1..4) { Shot "look-appears-$i" }
Send '{ESC}'
Click 828 97
Shot 'look-sort'
# The second entry is "Changed", which puts the newest first. Below the orders, of which this folder with pictures
# has seven, the first one turns that around. Folders stay before files.
foreach ($key in 'HOME', 'DOWN', 'ENTER') { Send "{$key}" }
Send '{HOME}'
Send '{ENTER}'
Check ((Title) -ne 'Projects 2026') 'sorted from the menu, newest first'
Send '%{LEFT}'
Click 828 97
foreach ($key in 'HOME', 'DOWN', 'DOWN', 'DOWN', 'DOWN', 'DOWN', 'DOWN', 'DOWN', 'ENTER') { Send "{$key}" }
Send '{HOME}'
Send '{ENTER}'
Expect 'Projects 2026' 'sorted from the menu, oldest first'
Send '%{LEFT}'
Expect 'names' 'back to the sorted folder'
Click 828 97
Send '{ESC}'
Send '{ESC}'
Send '{F10}'
Send '{DOWN}'
Shot 'look-focus'
Send '{ESC}'
# From the files with Tab to the status line and on to the tabs, and Enter on the button for a new one.
Send '{F10}'
Send '{END}'
Shot 'look-focus-last'
Send '{ENTER}'
Start-Sleep 1
Shot 'look-preview'
Send '{ESC}'
Click 926 97
GoTo "$root\second" 'second'
Shot 'look-two-panes'
Click 926 97
Expect 'second' 'the button for two panes leaves the one in use'
GoTo $names 'names'
Point 270 200
Start-Sleep 1.6
Shot 'look-card'
Click ((Width) - 163) ((Height) - 14)
Shot 'look-list'
Click ((Width) - 191) ((Height) - 14)
Drag ((Width) - 131) ((Height) - 14) @(@(((Width) - 104), ((Height) - 14)), @(((Width) - 64), ((Height) - 14)))
Start-Sleep 1
Shot 'look-large'
Stop-App 'after the buttons'
Check (Select-String -Path $settings -Pattern '^sized [34]\d\d - .*names$') 'the slider makes the pictures of this folder larger, to any number'
Check (Select-String -Path $settings -Pattern '^pictures 48$') 'and of no other'
Check (Select-String -Path $settings -Pattern '^preview open') 'the keys opened the preview'

# The size of pictures: typed in the menu beside the slider, for the folders inside too, and taken back; the space between items.
Remove-Item $settings
New-Item -ItemType Directory "$root/sizes/one/two", "$root/spaces" | Out-Null
foreach ($n in 'TEST_0.8.5.md', 'IMG_20261224.jpg', 'IMG_1234.JPG', 'DSC00042.JPG', 'Screenshot.png', 'Fattura 12.pdf', 'README.md', 'notes.txt', 'WMWMWM.txt', 'Cargo.toml') { [IO.File]::WriteAllText("$root/spaces/$n", $n) }
Start-App "`"$root\sizes`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
function Size-Menu { Click ((Width) - 28) ((Height) - 14); Start-Sleep -Milliseconds 400 }
Size-Menu
Send '113'
Shot 'size-menu'
Send '{ENTER}'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^sized 113 - .*sizes$') 'a size can be typed'
Size-Menu
Send '300'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep 1
Shot 'size-question'
Send '{ENTER}'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^below-size 300 - .*sizes$') 'and used for the folders inside too'
GoTo "$root\sizes\one\two" 'two'
Size-Menu
Send '{DOWN}'
Send '{DOWN}'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^sized settings - .*two$') 'one of those can follow the settings again'
Size-Menu
Send '72'
Send '{DOWN}'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^pictures 72$') 'a size can be used for all folders'
Check (-not (Select-String -Path $settings -Pattern '^(sized|below-size) ')) 'and then none has its own'
# All of that goes back step by step, in another folder and long after the message is gone, and can be done again.
GoTo "$root\sizes" 'sizes'
Start-Sleep 9
Send '^z'
Start-Sleep 3.5
Check (-not (Select-String -Path $settings -Pattern '^pictures 72$')) 'Ctrl+Z takes back the size for all folders after the message is gone'
Check (Select-String -Path $settings -Pattern '^sized settings - .*two$') 'and folders have their own again'
Send '^z'
Send '^z'
Start-Sleep 3.5
Shot 'size-undone'
Check (-not (Select-String -Path $settings -Pattern '^below-size ')) 'the size for the folders inside goes back'
Check (Select-String -Path $settings -Pattern '^sized 113 - .*sizes$') 'and that of the outer folder with it'
Send '^z'
Start-Sleep 3.5
Check (-not (Select-String -Path $settings -Pattern '^sized ')) 'and the first one too'
Send '^y'
Send '^y'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^below-size 300 - .*sizes$') 'Ctrl+Y does it again'
Send '^y'
Send '^y'
Start-Sleep 3.5
Check (Select-String -Path $settings -Pattern '^pictures 72$') 'up to the last'
GoTo "$root\sizes\one\two" 'two'
Size-Menu
Send '48'
Send '{DOWN}'
Send '{DOWN}'
Send '{ENTER}'
GoTo "$root\spaces" 'spaces'
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Shot 'space-compact'
Set-Row 'Order' 4 @('{LEFT}') 'settings-sizes'
Shot 'space-normal'
Set-Row 'Order' 4 @('{LEFT}')
Shot 'space-wide'
Set-Row 'Order' 4 @('{RIGHT}')
Set-Row 'Order' 4 @('{RIGHT}')
Set-Row 'Order' 2 @('5', '1', '2', '{ENTER}')
Start-Sleep 2
Shot 'size-largest'
Set-Row 'Order' 2 @('{HOME}')
Send '^g'
Shot 'space-compact-list'
Stop-App 'after sizes and spaces'
Check (Select-String -Path $settings -Pattern '^space compact$') 'the space is written down'

# The length of a video on its thumbnail, and what the details tell about videos and pictures.
$wrong = [Collections.Generic.List[string]]::new()
"file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
Start-App "`"$pane`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(640, 680) | Out-Null
foreach ($i in 1..2) { Send '^{+}' }
Send 'document'
Check (Seen $sheets[0]) 'the first page of a PDF is its thumbnail'
Start-Sleep 4
Shot 'lengths'
Free "$pane/document.pdf" 'a PDF whose thumbnail was made is not held on to'
foreach ($n in 'video', 'photo.jpg') {
    # Resting on the last item that can be seen brings up its details.
    Find $n
    Point 285 220
    Start-Sleep 2.5
    Shot "details-$($n -replace '\..*')"
    Send '{ESC}'
}
Free "$pane/video.mp4" 'a video whose length was read is not held on to'
Start-Sleep 16
Check (@(Others 'for-details').Count -eq 0) 'the helper that reads lengths ends when there is nothing to do'
Stop-App 'after lengths'
$paneNow = Get-ChildItem $pane | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
if (Compare-Object ($paneBefore -notmatch '^little') $paneNow) { throw 'The files whose lengths were read were changed' }
$wrong = $null

# Dark, light and contrast follow Windows, also while the program runs.
Add-Type -Namespace Native -Name Tell -MemberDefinition '
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr a, string b, uint how, uint wait, out IntPtr answer);'
$personal = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
function Ground {
    $picture = [Drawing.Bitmap]::new(1, 1)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(812, 604, 0, 0, $picture.Size)
    $picture.GetPixel(0, 0).GetBrightness()
}
function Choose-Look($light) {
    if (-not (Test-Path $personal)) { New-Item $personal -Force | Out-Null }
    Set-ItemProperty $personal AppsUseLightTheme $light -Type DWord
    $answer = [IntPtr]::Zero
    [Native.Tell]::SendMessageTimeoutW([IntPtr]0xFFFF, 0x1A, 0, 'ImmersiveColorSet', 2, 2000, [ref]$answer) | Out-Null
    Start-Sleep 1.5
}
$lookBefore = (Get-ItemProperty $personal -ErrorAction Ignore).AppsUseLightTheme
$env:FILE_EXPLORER_LOOK = $null
Choose-Look 1
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Start-Sleep 1
Shot 'look-light'
Check ((Ground) -gt 0.9) 'light when Windows is light'
Choose-Look 0
Shot 'look-dark'
Check ((Ground) -lt 0.2) 'dark as soon as Windows is dark'
Choose-Look 1
Check ((Ground) -gt 0.9) 'and light again'
Stop-App 'after changing the look of Windows'
if ($null -ne $lookBefore) { Choose-Look $lookBefore }
foreach ($look in 'light', 'contrast') {
    $env:FILE_EXPLORER_LOOK = $look
    # Without the preview and large tiles of the pictures before.
    Remove-Item $settings -ErrorAction Ignore
    Start-App "`"$names`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    [Native.Mouse]::SetCursorPos(900, 650) | Out-Null
    Send 'projects'
    Point 377 200
    Start-Sleep 1.6
    Shot "look-$look-grid"
    Click 335 97
    Shot "look-$look-menu"
    Send '{ESC}'
    Send '^g'
    Shot "look-$look-list"
    Send 'quart'
    Send '{F2}'
    Start-Sleep -Milliseconds 300
    Shot "look-$look-rename"
    Send '{ESC}'
    Send '^g'
    Send '^p'
    GoTo $pane 'pane'
    Start-Sleep 1
    Shot "look-$look-two-panes"
    Send '^p'
    Send '%p'
    foreach ($n in 'photo', 'text') { Pick $n; Start-Sleep 2; Shot "look-$look-$n" }
    Send '%p'
    Send '%{HOME}'
    Start-Sleep 1
    Shot "look-$look-home"
    Stop-App "after the look $look"
}
$env:FILE_EXPLORER_LOOK = 'dark'
$wrong = [Collections.Generic.List[string]]::new()

Bench 'bench' "$root/big" '' | Tee-Object -Variable report
if ("$report" -notmatch 'items: 50000') { throw "Wrong number of items: $report" }
Bench 'bench-no-icons' "$root/big" '--no-icons'
# Hundreds of programs, each with an icon of its own.
Bench 'bench-programs' "$env:SystemRoot/System32" ''
$start = "file-explorer settings 1`nstart tabs`nshown 0`n"
$big = "pane grid name up - - - - $((Get-Item "$root/big").FullName)`n"
$start + ("tab 0.5 0`n$big" * 20) | Set-Content "$root/20.txt"
Bench 'bench-20-tabs' '' "--settings `"$root/20.txt`""
"${start}tab 0.5 0`n$big$big" | Set-Content "$root/two.txt"
Bench 'bench-two-panes' '' "--settings `"$root/two.txt`""
# Tiles of 128, with every thumbnail made for the first time, and then again from Windows' cache.
$many = "pane grid name up - - - - $((Get-Item "$root/many").FullName)`nsize 128`n"
"${start}tab 0.5 0`n$many" | Set-Content "$root/photos.txt"
Bench 'bench-photos' '' "--photos --settings `"$root/photos.txt`""
Bench 'bench-photos-again' '' "--photos --settings `"$root/photos.txt`""
# Tiles of 72, in a folder that is new to Windows.
New-Item -ItemType Directory "$root/more" | Out-Null
foreach ($n in 1..4000) { [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/more/IMG_20261223_$n.jpg") }
"${start}tab 0.5 0`npane grid name up - - - - $((Get-Item "$root/more").FullName)`nsize 72`n" | Set-Content "$root/photos-72.txt"
Bench 'bench-photos-72' '' "--photos --settings `"$root/photos-72.txt`""
Bench 'bench-photos-72-again' '' "--photos --settings `"$root/photos-72.txt`""
"${start}tab 0.5 0`n$many$many" | Set-Content "$root/photos-two.txt"
Bench 'bench-photos-two-panes' '' "--photos --settings `"$root/photos-two.txt`""
# Turning the wheel through photos that are new to Windows.
New-Item -ItemType Directory "$root/rolled" | Out-Null
foreach ($n in 1..1200) { [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/rolled/IMG_20261228_$n.jpg") }
"${start}tab 0.5 0`npane grid name up - - - - $((Get-Item "$root/rolled").FullName)`nsize 60`n" | Set-Content "$root/rolled.txt"
Bench 'bench-scroll-photos' '' "--scroll --settings `"$root/rolled.txt`""
# Photos that are new to Windows, alone and while a large folder is being counted at the same time, in turns.
foreach ($turn in 1..2) {
    foreach ($way in 'alone', 'counting') {
        New-Item -ItemType Directory "$root/busy" | Out-Null
        foreach ($n in 1..1200) { [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/busy/IMG_2026$turn$($way.Length)_$n.jpg") }
        "${start}tab 0.5 0`npane grid name up - - - - $((Get-Item "$root/busy").FullName)`nsize 128`n" | Set-Content "$root/busy.txt"
        # Over and over, so that it lasts as long as the photos.
        $env:FILE_EXPLORER_TEST_WEIGH = 'low 1000'
        $other = if ($way -eq 'counting') { Start-Process $exe "--bench `"$root/other.txt`" --weigh `"$env:SystemRoot`"" -PassThru }
        Remove-Item env:FILE_EXPLORER_TEST_WEIGH
        Bench "bench-busy-$way-$turn" '' "--photos --settings `"$root/busy.txt`""
        if ($other) { Check (-not $other.HasExited) 'it was still counting at the end'; if (-not $other.HasExited) { $other.Kill(); $other.WaitForExit() } }
        Remove-Item "$root/busy" -Recurse
    }
}
foreach ($folder in 'big', 'many') {
    Bench "bench-glide-$folder" "$root/$folder" '--glide'
}
# Going into a folder with photos and out of one with many folders, the preview, and tabs, without and with movement.
New-Item -ItemType Directory "$root/moves/a folder" | Out-Null
foreach ($n in 1..300) { New-Item -ItemType Directory "$root/moves/folder $n" | Out-Null; [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/moves/a folder/IMG_$n.jpg") }
# Wide enough for the preview.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nmovement comet`n" | Set-Content "$root/moves.txt"
Bench 'bench-moves' "$root/moves" "--moves --settings `"$root/moves.txt`"" | Tee-Object -Variable report
foreach ($what in 'a folder', 'the preview', 'a tab') { Check ("$report" -match "moves: ${what}: \d+ of [1-9]\d* refreshes") "$what moves and was measured" }
# The same in Glint's way, with the same folders.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nmovement glint`n" | Set-Content "$root/moves-glint.txt"
Bench 'bench-moves-glint' "$root/moves" "--moves --settings `"$root/moves-glint.txt`"" | Tee-Object -Variable report
foreach ($what in 'a folder', 'the preview', 'a tab', 'list and grid', 'a group', 'list and grid with groups') { Check ("$report" -match "moves: ${what}: \d+ of [1-9]\d* refreshes") "$what moves as in Glint and was measured" }
# With a first picture that takes long to draw, the beginning of the step can still be seen. The clock of 0.8.6 left 0.7 %.
$env:FILE_EXPLORER_TEST_SLOW_FIRST = 60
Bench 'bench-moves-slow' "$root/moves" "--moves --settings `"$root/moves.txt`"" | Tee-Object -Variable report
Remove-Item env:FILE_EXPLORER_TEST_SLOW_FIRST
Check ("$report" -match 'moves: a folder: [\d.]+ % of the size .* and ([\d.]+) % at least' -and [double]$Matches[1] -gt 1.5) "the beginning of the step into a folder is seen: $($Matches[1]) %"
# Typing in the box with 50,000 files, and then a few or all of 100,000 files in 2,211 folders.
# The slider for the size of pictures, where every row moves, and the time and memory that the largest size takes.
foreach ($folder in 'big', 'more') { Bench "bench-sizes-$folder" "$root/$folder" '--sizes' }
# And at 125%, as on the laptop, where the largest size is 640 pixels.
[Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
Start-Sleep 3
Bench 'bench-sizes-more-125' "$root/more" '--sizes'
[Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
Start-Sleep 3
# Everything selected, with a box in each tile and row.
Bench 'bench-selected' "$root/big" '--selected'
Bench 'bench-find-here' "$root/big" '--find "file 49"'
Bench 'bench-find-few' "$root/deep" '--find report'
Bench 'bench-find-all' "$root/deep" '--find *'
# Every kind of file in the preview pane, one after the other.
Remove-Item "$pane/online.jpg", "$pane/data.xyz", "$pane/empty.txt", "$pane/a folder", "$pane/broken.jpg"
Bench 'bench-preview' $pane "--preview --settings `"$root/pane.txt`"" | Tee-Object -Variable report
# The same videos in the way that is used with a graphics card, which these machines do not have.
$env:FILE_EXPLORER_TEST_CARD = 1
Get-ChildItem $pane -Exclude *.mp4, *.wav | Remove-Item
Bench 'bench-preview-card' $pane "--preview --settings `"$root/pane.txt`""
$env:FILE_EXPLORER_TEST_CARD = $null
"sound devices: $((Get-CimInstance Win32_SoundDevice).Name -join ', '), service $((Get-Service Audiosrv).Status)"
foreach ($line in 'photo.jpg: picture of 4000 x 3000', 'upright.jpg: picture of 3000 x 4000', 'document.pdf: document of 41 pages', 'text.txt: text of', 'password.pdf: icon') {
    Check ("$report" -match $line) "the pane shows $line"
}
# Videos with sound of Dolby and DTS. The Windows of these machines cannot decode it, like newer versions of Windows 11. It has something for it, but that
# only hands the sound on to a receiver.
$odd = New-Folder 'videos'
Copy-Item scripts/videos/* $odd
function Of($file) { if ("$report" -match "(?s)preview: $([regex]::Escape($file)): (?:(?!preview: \S).)*") { $Matches[0] } else { "nothing about $file" } }
Bench 'bench-videos' $odd "--preview --settings `"$root/pane.txt`"" | Tee-Object -Variable report
Check ((Of 'aac.mp4') -match 'plays after' -and (Of 'aac.mp4') -notmatch 'without its sound') 'the usual sound is not said to be missing'
foreach ($one in @('ac3.mp4', 'Dolby Digital'), @('ac3.mkv', 'Dolby Digital'), @('eac3.mp4', 'Dolby Digital Plus'), @('dts.mkv', 'DTS')) {
    Check ((Of $one[0]) -match "[1-9]\d* frames, [^\n]*without its sound \($([regex]::Escape($one[1]))\)") "$($one[0]) plays and says that its sound is missing: $(Of $one[0])"
}
Check ((Of 'hevc.mp4') -match 'does not play: icon \(.*HEVC') 'a video that cannot be played says what is missing'
Start-App "`"$odd`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Send '%p'
foreach ($name in 'ac3.mp4', 'hevc') {
    Pick $name
    Start-Sleep 1
    Send ' '
    # Until a video plays or is refused, these machines need more than two seconds.
    Start-Sleep 6
    Shot "pane-lacks-$($name -replace '\..*')"
    Send ' '
}
Send '%p'
Stop-App 'after videos without sound'
if ($wrong) { throw "Wrong in the preview pane: $($wrong -join '; ')" }
if ($wrongStay) { throw "Wrong with what stays or is read in advance: $($wrongStay -join '; ')" }
if ($wrongMore) { throw "Wrong with groups, Italian, or pictures in folders and in the preview: $($wrongMore -join '; ')" }
if ($wrongBoxes) { throw "Wrong with the boxes for selecting: $($wrongBoxes -join '; ')" }
if ($wrongColumns) { throw "Wrong with columns: $($wrongColumns -join '; ')" }
if ($wrongBin) { throw "Wrong on the page of the Recycle Bin: $($wrongBin -join '; ')" }
if ($wrongInPlace) { throw "Wrong in place of Windows Explorer: $($wrongInPlace -join '; ')" }
if ($wrongIcons) { throw "Wrong with folders and icons: $($wrongIcons -join '; ')" }
if ($wrongWeights) { throw "Wrong with the sizes of folders: $($wrongWeights -join '; ')" }
if ($wrongVideos) { throw "Wrong with slow thumbnails: $($wrongVideos -join '; ')" }
if ($wrongMoves) { throw "Wrong with views and movement: $($wrongMoves -join '; ')" }
if ($usual -ne ((Test-Path "$env:LOCALAPPDATA/Comet") -or (Test-Path "$env:LOCALAPPDATA/file-explorer"))) { throw 'The usual settings file was touched' }
# Deleting all those files can take minutes.
$pulse.at = [DateTime]::MaxValue
# First the junction alone, so that what it leads to is left as it is. Then the long paths, which
# need this way.
[IO.Directory]::Delete("$root/search/a/loop")
[IO.Directory]::Delete("$root/search", $true)
Remove-Item $root -Recurse -Force
