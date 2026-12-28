# Part of `try.ps1`: files in groups, everything in Italian, pictures that look out of a folder, and the next picture of the preview.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$red, $blue, $green, $orange = (210, 40, 30), (40, 60, 215), (30, 170, 70), (230, 130, 20)
function Date($file, $time) { [IO.File]::SetLastWriteTime($file, $time) }
function Choose-Group($downs) { Click 842 97; Send '{HOME}'; foreach ($i in 1..$downs) { Send '{DOWN}' }; Send '{ENTER}'; Start-Sleep -Milliseconds 500 }

# Groups, folded with the keys and with the mouse.
$grouped = New-Folder 'grouped'
Paint "$grouped/new.png" 900 700 $red $png
Paint "$grouped/older.png" 900 700 $blue $png
Paint "$grouped/oldest.png" 900 700 $green $png
Date "$grouped/older.png" ([DateTime]::new(2021, 5, 5))
Date "$grouped/oldest.png" ([DateTime]::new(2019, 5, 5))
Open-On $grouped 48
Check ((Seen $red) -and (Seen $blue) -and (Seen $green)) 'three pictures without groups'
Click 842 97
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
Click 842 97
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
foreach ($n in 1..5) { Shot "italian-settings-$n"; Send '{DOWN}' }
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
    foreach ($n in 1..3) { Shot "italian-125-settings-$n"; Send '{DOWN}' }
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

# Pictures that Windows knows look out of a folder.
$looks = New-Folder 'looks'
New-Item -ItemType Directory "$looks/known", "$looks/unknown" | Out-Null
Paint "$looks/known/1.png" 900 700 $red $png
Paint "$looks/known/2.png" 900 700 $blue $png
Paint "$looks/known/3.png" 900 700 $green $png
Paint "$looks/unknown/1.png" 900 700 $orange $png
foreach ($n in 1..3) { [Thumbnail]::Make((Get-Item "$looks/known/$n.png").FullName, 256) | Out-Null }
$last = Get-Item "$looks/unknown/1.png"
$inside = Get-ChildItem $looks -Recurse -File | ForEach-Object { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
# Without the line about the look it would count as a file of an old version, where every folder had a size of its own.
$large = "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npictures 96`nlook grid name up first`n"
$large | Set-Content $settings -NoNewline
Start-App "`"$looks`""
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Check (-not (Seen $red 1)) 'nothing looks out before the mouse is there'
Point 290 190
Check ((Seen $red 2) -and (Seen $blue 2) -and (Seen $green 2)) 'three pictures look out of the folder under the mouse'
Shot 'folder-pictures'
Point 700 640
Start-Sleep -Milliseconds 600
Check (-not (Seen $red 1)) 'they go when it leaves'
Shot 'folder-pictures-gone'
Point 450 190
Check (-not (Seen $orange 2)) 'what Windows has no thumbnail of does not look out'
Check ($null -eq [Thumbnail]::Points($last.FullName, $false)) 'and none is made for it'
Point 290 190
Start-Sleep -Milliseconds 500
$free = $true
try { [IO.Directory]::Move("$looks/known", "$looks/known again") } catch { $free = $false }
Check $free 'a folder with pictures looking out can be renamed'
[IO.Directory]::Move("$looks/known again", "$looks/known")
Stop-App 'after pictures that look out'
Check ((Get-ChildItem $looks -Recurse -File | ForEach-Object { "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } | Out-String) -eq ($inside | Out-String)) 'nothing in the folders has changed'
"${large}peek no`n" | Set-Content $settings -NoNewline
Start-App "`"$looks`""
Point 290 190
Check (-not (Seen $red 2)) 'nor do they look out when that is turned off'
Stop-App 'without pictures that look out'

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
$settingsBefore | Set-Content $settings -NoNewline
$wrongMore = $wrong
$wrong = $null
