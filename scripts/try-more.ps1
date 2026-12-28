# Part of `try.ps1`: files in groups, everything in Italian, pictures that look out of a folder, and the next picture of the preview.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$red, $blue, $green, $orange = (210, 40, 30), (40, 60, 215), (30, 170, 70), (230, 130, 20)
function Date($file, $time) { [IO.File]::SetLastWriteTime($file, $time) }
function Choose-Group($downs) { Click 875 97; Send '{HOME}'; foreach ($i in 1..$downs) { Send '{DOWN}' }; Send '{ENTER}'; Start-Sleep -Milliseconds 500 }

# Groups, folded with the keys and with the mouse.
$grouped = New-Folder 'grouped'
Paint "$grouped/new.png" 900 700 $red $png
Paint "$grouped/older.png" 900 700 $blue $png
Paint "$grouped/oldest.png" 900 700 $green $png
Date "$grouped/older.png" ([DateTime]::new(2021, 5, 5))
Date "$grouped/oldest.png" ([DateTime]::new(2019, 5, 5))
Open-On $grouped 48
Check ((Seen $red) -and (Seen $blue) -and (Seen $green)) 'three pictures without groups'
Click 875 97
Shot 'group-menu'
Send '{ESC}'
Choose-Group 2
Check ((Seen $red) -and (Seen $blue) -and (Seen $green)) 'and in groups by date'
Shot 'groups'
# From the files back to the headings, where Enter folds the first group.
Send '{HOME}'
Send '+{TAB}'
Send '{ENTER}'
Start-Sleep 1
Shot 'group-folded'
Check (-not (Seen $red 1)) 'the files of a folded group are not shown'
Check ((Seen $blue) -and (Seen $green)) 'those of the others are'
# Nothing in a folded group is selected with the others.
Send '{ESC}'
Send '^a'
Shot 'group-folded-all-selected'
Send '{ESC}'
Send '%{UP}'
Start-Sleep 1
Send '%{LEFT}'
Expect 'grouped' 'back in the folder with groups'
Check ((Seen $blue) -and -not (Seen $red 1)) 'the group is still folded'
# In a search it is open, or something found would be hidden.
Send '^f'
Send 'new'
Check (Seen $red) 'what a search finds is not hidden'
Send '{ESC}'
Send '{ESC}'
Start-Sleep -Milliseconds 500
Check (-not (Seen $red 1)) 'and folded again after it'
Point 500 143
Button 2; Button 4
Check (Seen $red) 'a click on the heading opens it'
# A picture that comes while its group is folded. A double click counts once, so the next one must come later.
Start-Sleep 1
Button 2; Button 4
Start-Sleep -Milliseconds 600
Paint "$grouped/another.png" 900 700 $orange $png
Start-Sleep 2
Check (-not (Seen $orange 1)) 'a new file goes into its folded group'
Button 2; Button 4
Check (Seen $orange) 'and is there when it is opened'
Point 700 640
Send '^g'
Start-Sleep 1
Shot 'groups-list'
Send '^p'
Start-Sleep 1
Shot 'groups-two-panes'
Send '^p'
Send '^g'
Stop-App 'after files in groups'
$now = Get-Content $settings
Check (@($now -match '^grouped date .*grouped$').Count -eq 1) 'the folder keeps its groups'
Check (@($now -match '^groups none$').Count -eq 1) 'all others have none'
Start-App "`"$grouped`""
Start-Sleep 1
Shot 'groups-after-a-start'
Choose-Group 3
Shot 'groups-by-type'
Choose-Group 4
Shot 'groups-by-size'
Choose-Group 1
Shot 'groups-by-name'
Stop-App 'after all kinds of groups'
Check (@(@(Get-Content $settings) -match '^grouped name .*grouped$').Count -eq 1) 'by name in the end'

# Everything in Italian. Of the texts only this title can be read from outside. The rest is on the pictures.
$env:FILE_EXPLORER_TEST_LANGUAGE = 'it'
Open-On $names 48
Send '{HOME}'
Shot 'italian'
Click 875 97
Shot 'italian-groups'
Send '{ESC}'
Click 335 97
Shot 'italian-menu'
Send '{ESC}'
Send '^g'
Send '%p'
Start-Sleep 1
Shot 'italian-list-preview'
Send '%p'
Send '^g'
Send '^,'
Start-Sleep 1
$text = [Text.StringBuilder]::new(100)
[Native.Mouse]::GetWindowTextW((Settings), $text, 100) | Out-Null
Check ("$text" -eq 'Impostazioni - Comet') "the settings are in Italian: $text"
foreach ($n in 1..7) { Shot "italian-settings-$n"; Send '{DOWN}' }
Send '{ESC}'
Start-Sleep 1
Send '%{HOME}'
Start-Sleep 1
Shot 'italian-home'
# As on the laptop of the person: Italian and a scaling of 125%.
$sees = [Native.Screen]::SetThreadDpiAwarenessContext(-4)
[Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
Start-Sleep 3
if ([Native.Screen]::GetDpiForWindow($app.MainWindowHandle) -eq 120) {
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    GoTo "$names" 'names'
    Send '^g'
    Start-Sleep 1
    Shot 'italian-125-list'
    Send '^g'
    Send '^,'
    Start-Sleep 1
    foreach ($n in 1..5) { Shot "italian-125-settings-$n"; Send '{DOWN}' }
    Send '{ESC}'
    Start-Sleep 1
    Send '^p'
    Start-Sleep 1
    Shot 'italian-125-two-panes'
    Send '^p'
}
else { 'no other scaling here' }
[Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
Start-Sleep 3
[Native.Screen]::SetThreadDpiAwarenessContext($sees) | Out-Null
Stop-App 'after Italian'
Remove-Item env:FILE_EXPLORER_TEST_LANGUAGE

# The newest pictures in a folder are in its picture. Those that Windows knows come first, the others are made afterwards.
$looks = New-Folder 'looks'
$elsewhere = New-Folder 'elsewhere'
$purple = (150, 40, 200)
New-Item -ItemType Directory "$looks/known", "$looks/unknown" | Out-Null
Paint "$looks/known/1.png" 900 700 $red $png
Paint "$looks/known/2.png" 900 700 $blue $png
Paint "$looks/known/3.png" 900 700 $green $png
foreach ($n in 1..3) { Date "$looks/known/$n.png" ([DateTime]::new(2025, 5, $n)) }
Paint "$looks/unknown/1.png" 900 700 $orange $png
Paint "$elsewhere/1.png" 900 700 $purple $png
foreach ($n in 1..3) { [Thumbnail]::Make((Get-Item "$looks/known/$n.png").FullName, 256) | Out-Null }
New-Item -ItemType Junction "$looks/link" -Target $elsewhere | Out-Null
$inside = Get-ChildItem "$looks/known", "$looks/unknown", $elsewhere -File | ForEach-Object { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
# Without the line about the look it would count as a file of an old version, where every folder had a size of its own.
$large = "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npictures 128`nlook grid name up first`n"
function Open-Looks($more) {
    "$large$more" | Set-Content $settings -NoNewline
    Start-App "`"$looks`""
    [Native.Mouse]::SetCursorPos(900, 650) | Out-Null
}
Open-Looks "folders none`n"
Start-Sleep 2
Check (-not (Seen $green 1)) 'nothing is in folders when that is turned off'
Check ($null -eq [Thumbnail]::Points((Get-Item "$looks/unknown/1.png").FullName, $false)) 'and nothing is made for them'
Shot 'folders-none'
Stop-App 'without pictures in folders'
Open-Looks "peek no`n"
Check (-not (Seen $green 2)) 'nor when an older version had it turned off'
Stop-App 'with the choice of an older version'
Open-Looks "folders top`n"
Check (Seen $green 5) 'the newest picture is on top of its folder'
Check (Seen $orange 10) 'and one that Windows did not know is made'
Check (-not (Seen $purple 2)) 'nothing is looked at through a link'
Shot 'folders-top'
Point 300 200
Start-Sleep 1
Shot 'folders-top-raised'
$free = $true
try { [IO.Directory]::Move("$looks/known", "$looks/known again") } catch { $free = $false }
Check $free 'a folder whose pictures are shown can be renamed'
[IO.Directory]::Move("$looks/known again", "$looks/known")
Start-Sleep 1
Send '{HOME}'
Send '%p'
Start-Sleep 2
Shot 'folders-preview'
Send '%p'
Send '^g'
foreach ($i in 1..3) { Send '^{+}' }
Check (Seen $green 5) 'they are in the list too'
Shot 'folders-list'
Stop-App 'after pictures in folders'
Check (Select-String -Path $settings -Pattern '^sized - 60 .*$') 'this folder has a size of its own in the list'
Check (Select-String -Path $settings -Pattern '^pictures 128$') 'and that of the grid stays'
Open-Looks "folders fan`n"
Check ((Seen $green 5) -and (Seen $blue 5) -and (Seen $red 5)) 'three pictures are fanned out'
Shot 'folders-fan'
Stop-App 'after pictures fanned out'
Open-Looks "folders inside`nplaces lines`ntheme light`n"
Check (Seen $green 5) 'pictures are inside, as in Windows'
Shot 'folders-inside'
Stop-App 'after pictures inside'
Check ((Get-ChildItem "$looks/known", "$looks/unknown", $elsewhere -File | ForEach-Object { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } | Out-String) -eq ($inside | Out-String)) 'nothing in the folders has changed'
[IO.Directory]::Delete("$looks/link")

# Pictures of the files themselves in the list.
"$($large)rows 44`n" -replace 'look grid', 'look list' | Set-Content $settings -NoNewline
Start-App "`"$looks\known`""
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Check ((Seen $green 5) -and (Seen $blue 5) -and (Seen $red 5)) 'the list shows pictures of files'
Shot 'list-pictures'
Stop-App 'after pictures in the list'

# Many folders with pictures: they come one after the other, and nothing waits for them.
$many = New-Folder 'many folders'
foreach ($n in 1..150) {
    $one = New-Item -ItemType Directory "$many/$n"
    foreach ($k in 1..2) { [IO.File]::Copy("$looks/known/$k.png", "$one/$k.png") }
}
"$large" | Set-Content $settings -NoNewline
$clock = [Diagnostics.Stopwatch]::StartNew()
$script:app = Start-Process $exe "--settings `"$settings`" `"$many`"" -PassThru
Check (Seen $blue 10) 'the first of many folders shows its pictures'
"::notice title=Pictures in folders::the first of 150 folders shows its pictures $($clock.ElapsedMilliseconds) ms after the start"
$app.Refresh()
$windows[$app.Id] = $app.MainWindowHandle
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Start-Sleep 3
Shot 'folders-many'
Send '{F12}'
Shot 'folders-many-figures'
Send '{F12}'
Stop-App 'after many folders'

# The sidebar: its order, its width, and the way back.
$large | Set-Content $settings -NoNewline
Start-App "`"$names`""
# Settings are written up to 3 seconds after a change. The comma keeps one line from becoming a mere text.
function Side { Start-Sleep 3.5; , @(@(Get-Content $settings) -match '^sidebar ') }
Drag 90 169 @((90, 180), (90, 230), (90, 262))
Start-Sleep -Milliseconds 100
Shot 'sidebar-slides'
Start-Sleep -Milliseconds 500
Shot 'sidebar-moved'
Check (@((Side) -match '^sidebar place ').Count -gt 3) 'the order of the places is kept'
$order = (Side) -join ' '
Point 90 262
Button 2
foreach ($y in 250, 220, 200) { Point 90 $y }
Shot 'sidebar-line'
Send '{ESC}'
Button 4
Check (((Side) -join ' ') -eq $order) 'Esc leaves the order as it was'
Drag 207 500 @((220, 500), (260, 500), (307, 500))
Start-Sleep -Milliseconds 500
Shot 'sidebar-wide'
Check ((Side) -match '^sidebar width 308$') 'and its width'
Point 90 169
[Native.Mouse]::mouse_event(0x8, 0, 0, 0, [UIntPtr]::Zero); [Native.Mouse]::mouse_event(0x10, 0, 0, 0, [UIntPtr]::Zero)
Start-Sleep -Milliseconds 500
Shot 'sidebar-menu'
# The last two entries give the usual order and width back.
Send '{END}'
Send '{ENTER}'
Start-Sleep -Milliseconds 500
Shot 'sidebar-order-reset'
Check (@((Side) -match '^sidebar place ').Count -eq 0) 'the usual order is back'
Point 308 500
Button 2; Button 4; Button 2; Button 4
Check ((Side).Count -eq 0) 'and with a double click the usual width'
Stop-App 'after arranging the sidebar'

# The next picture is there before it is asked for. This one takes long to read.
$row = New-Folder 'a row'
Paint "$row/1.png" 900 700 $red $png
Paint "$row/2.jpg" 12000 9000 $orange $jpeg
Paint "$row/3.png" 900 700 $blue $png
Open-On $row 48
Send '{HOME}'
Send '%p'
function PaneSeen($colour, $seconds) { Seen $colour $seconds 706 }
Check (PaneSeen $red 10) 'the first picture in the pane'
$clock = [Diagnostics.Stopwatch]::new()
Start-Sleep 5
[Windows.Forms.SendKeys]::SendWait('{RIGHT}')
$clock.Restart()
$there = PaneSeen $orange 10
"the next picture is there after $($clock.ElapsedMilliseconds) ms"
Check ($there -and $clock.ElapsedMilliseconds -lt 400) 'the next picture is there at once'
Start-Sleep 2
$free = $true
foreach ($file in Get-ChildItem $row) { try { [IO.File]::Open($file.FullName, 'Open', 'Read', 'None').Dispose() } catch { $free = $false } }
Check $free 'no picture in the row is held on to'
Send '{RIGHT}'
Check (PaneSeen $blue 2) 'and the one after it'
Send '{F12}'
Shot 'next-picture'
Send '{F12}'
Stop-App 'after the next picture'
# Settings of a version without a name are taken over, and stay as they are. The usual places are in a folder of this test meanwhile.
$local = $env:LOCALAPPDATA
$env:LOCALAPPDATA = New-Folder 'local'
New-Item -ItemType Directory "$env:LOCALAPPDATA/file-explorer" | Out-Null
$old = "$env:LOCALAPPDATA/file-explorer/settings.txt"
$own = "$env:LOCALAPPDATA/Comet/settings.txt"
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nhidden yes`nstart tabs`nshown 0`nfavourite folder $names`ntab 0.5 0`npane grid name up - - - - $((Get-Item $names).FullName)`n" | Set-Content $old -NoNewline
$was = Get-Content $old -Raw
$app = Start-Process $exe -PassThru
foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
$windows[$app.Id] = $app.MainWindowHandle
Expect 'names' 'the tab of an older version is there again'
Shot 'taken-over'
Stop-App 'after taking over'
$now = @(Get-Content $own)
Check (@($now -match '^favourite .*names$').Count -eq 1 -and @($now -match '^hidden yes$').Count -eq 1) 'so are its favourites and choices'
Check ((Get-Content $old -Raw) -eq $was) 'and the old file is as it was'
Check (@(Get-ChildItem $env:LOCALAPPDATA -Recurse -File).Count -eq 2) 'nothing else was written'
$env:LOCALAPPDATA = $local
# What Windows shows of the program: its name, its version and its icon.
$about = (Get-Item $exe).VersionInfo
Check ($about.ProductName -eq 'Comet' -and $about.FileDescription -eq 'Comet' -and $about.OriginalFilename -eq 'comet.exe') "the properties name it: $($about.ProductName), $($about.OriginalFilename)"
$icon = [Drawing.Icon]::ExtractAssociatedIcon((Get-Item $exe).FullName).ToBitmap()
$icon.Save("$PWD/out/icon.png")
$orange = 0
foreach ($x in 0..($icon.Width - 1)) { foreach ($y in 0..($icon.Height - 1)) { $c = $icon.GetPixel($x, $y); if ($c.A -gt 200 -and $c.R -gt 180 -and $c.R - $c.B -gt 80) { $orange++ } } }
Check ($orange -gt 150) "the program has its icon: $orange points of its colours"
# While the pictures of photos are on their way there is a grey tile. Then come the pictures, and the icon for what is no photo.
function Tiles {
    $picture = [Drawing.Bitmap]::new(1000, 700)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(4, 4, 0, 0, $picture.Size)
    $grey = [Drawing.Color]::FromArgb(0x33, 0x33, 0x33).ToArgb()
    # Such a run of the same grey is nowhere else among the files.
    $found = 0
    for ($y = 130; $y -lt 660; $y += 6) { for ($x = 230; $x -lt 960; $x += 40) {
        if (-not (0..9 | Where-Object { $picture.GetPixel($x + $_, $y).ToArgb() -ne $grey })) { $found++ }
    } }
    $picture.Dispose()
    $found
}
$quiet = (New-Item -ItemType Directory "$root/quiet").FullName
foreach ($n in 1..8) { [IO.File]::Copy("$root/base$n.jpg", "$quiet/photo $n.jpg") }
[IO.File]::WriteAllText("$quiet/no photo.jpg", 'x')
[IO.File]::WriteAllText("$quiet/text.txt", 'x')
# How it looks in all four themes. The checks below are for the dark one.
$env:FILE_EXPLORER_TEST_MAKERS = '0 0'
$env:FILE_EXPLORER_TEST_WALLPAPER = (Get-Item "$root/wall.jpg").FullName
$env:FILE_EXPLORER_LOOK = $null
foreach ($theme in 'dark', 'light', 'frosted-dark', 'frosted-light') {
    "file-explorer settings 1`nlook grid name up first`npictures 72`ntheme $theme`n" | Set-Content $settings -NoNewline
    Start-App "`"$quiet`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Point 600 640
    Start-Sleep 3
    Shot "quiet-theme-$theme"
    Stop-App "after the grey tiles in $theme"
}
$env:FILE_EXPLORER_LOOK = 'dark'
Remove-Item env:FILE_EXPLORER_TEST_WALLPAPER, env:FILE_EXPLORER_TEST_MAKERS
foreach ($makers in '0 0', '') {
    "file-explorer settings 1`nlook grid name up first`npictures 128`n" | Set-Content $settings -NoNewline
    if ($makers) { $env:FILE_EXPLORER_TEST_MAKERS = $makers }
    Start-App "`"$quiet`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Point 600 690
    Start-Sleep 6
    Shot "quiet-$(if ($makers) { 'before' } else { 'after' })"
    $found = Tiles
    if ($makers) { Check ($found -gt 60) "a grey tile stands for each photo on its way: $found" }
    else { Check ($found -eq 0) "none is left when the pictures are there, or cannot be: $found" }
    Stop-App 'after the grey tiles'
    Remove-Item env:FILE_EXPLORER_TEST_MAKERS -ErrorAction Ignore
}
$settingsBefore | Set-Content $settings -NoNewline
$wrongMore = $wrong
$wrong = $null
