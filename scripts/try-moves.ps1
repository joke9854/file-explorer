# One view for all folders inside, and what moves when folders, tabs and the preview are opened. Part of try.ps1.
$wrong = [Collections.Generic.List[string]]::new()
$views = "$root/views"
New-Item -ItemType Directory "$views/one/deep/deeper", "$views/two" | Out-Null
foreach ($n in 1..12) { [IO.File]::WriteAllText("$views/one/file $n.txt", 'x') }
$viewsBefore = Get-ChildItem $views -Recurse -Force | ForEach-Object { $_.Refresh(); "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
Remove-Item $settings
Start-App "`"$views`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
# The buttons for grid and list are at the right end of the line at the bottom.
function List { Click ((Width) - 172) ((Height) - 16) }
List
Shot 'view-list'
List
Start-Sleep -Milliseconds 600
Shot 'view-question'
# Nothing behind the question can be used meanwhile.
Send '%{UP}'
Expect 'views' 'the question keeps keys from the files behind it'
Send '{ENTER}'
Start-Sleep -Milliseconds 400
Shot 'view-changed'
Send '{HOME}'
Send '{ENTER}'
Expect 'one' 'a folder inside'
Shot 'view-inside'
Stop-App 'after changing all folders inside'
$now = @(Get-Content $settings)
Check (@($now -match '^below list .*views$').Count -eq 1) 'one line stands for all folders inside'
Check (@($now -match '^pane list .*views.one$').Count -eq 1) 'a folder inside shows as a list'
Start-App "`"$views\one\deep`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
GoTo "$views\two" 'two'
Stop-App 'after a new start'
Check (@(@(Get-Content $settings) -match '^pane list .*views.two$').Count -eq 1) 'also after a new start'
# The same with undoing, by the button in the message.
Remove-Item $settings
Start-App "`"$views`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
List
List
Start-Sleep -Milliseconds 600
Send '{ENTER}'
Start-Sleep -Milliseconds 400
Click ((Width) - 60) ((Height) - 65)
Shot 'view-undone'
Send '{HOME}'
Send '{ENTER}'
Expect 'one' 'a folder inside after undoing'
# With Esc only this folder changes. All of Windows is too much to count while someone waits.
GoTo $env:SystemRoot 'Windows'
List
List
Start-Sleep -Milliseconds 600
Shot 'view-question-large'
Send '{ESC}'
Stop-App 'after undoing'
$now = @(Get-Content $settings)
Check (@($now -match '^below ').Count -eq 0) 'nothing is left after undoing or Esc'
$viewsAfter = Get-ChildItem $views -Recurse -Force | ForEach-Object { $_.Refresh(); "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
Check ("$viewsBefore" -eq "$viewsAfter") 'the folders themselves were left alone'

# Movement, 20 times slower than usual, so that it can be seen on pictures. This compares two moments of the files.
function Files($x = 230) {
    $picture = [Drawing.Bitmap]::new(440, 300)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($x, 150, 0, 0, $picture.Size)
    $all = $picture.LockBits([Drawing.Rectangle]::new(0, 0, 440, 300), 'ReadOnly', 'Format32bppRgb')
    $bytes = [byte[]]::new($all.Stride * 300)
    [Runtime.InteropServices.Marshal]::Copy($all.Scan0, $bytes, 0, $bytes.Length)
    $picture.UnlockBits($all)
    $picture.Dispose()
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
}
function Moves($what, $keys, $title, $does, $lasts = 6, $x = 230) {
    Send $keys
    if ($title) { Expect $title $what }
    $first = Files $x
    if ($does) { Shot "moving-$($what -replace ' ', '-')" }
    Start-Sleep $lasts
    Check (($first -ne (Files $x)) -eq $does) "$what$(if ($does) { ' moves' } else { ' does not move' })"
}
$env:FILE_EXPLORER_TEST_SLOW_MOVES = 20
foreach ($on in $true, $false) {
    # Only with much space do the two folders move to other places when the preview opens. With little they stay where they are.
    "file-explorer settings 1`nspace wide`nmovement comet`n" | Set-Content $settings -NoNewline
    Start-App "`"$views`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Point 600 640
    if (-not $on) { Set-Row 'Look' 6 @('{HOME}') 'settings-movement'; Point 600 640 }
    # Once before, so that icons and everything else are there.
    Send '{HOME}'
    Send '{ENTER}'
    Start-Sleep 6
    Send '%{UP}'
    Start-Sleep 6
    Moves 'into a folder' '{ENTER}' 'one' $on
    Moves 'out of a folder' '%{UP}' 'views' $on
    Moves 'opening the preview' '%p' '' $on
    Moves 'closing the preview' '%p' '' $on
    Moves 'a new tab' '^t' 'Home' $on
    Moves 'the tab before' '^+{TAB}' 'views' $on
    # Keys count at once, for what is there now.
    Send '{HOME}{ENTER}'
    Send '{HOME}{ENTER}'
    Expect 'deep' 'keys work while something moves'
    Send '%{UP}'
    Send '%{UP}'
    Expect 'views' 'and back'
    # So does the mouse: the first folder, in its new place.
    Point 280 200
    Button 2; Button 4; Button 2; Button 4
    Expect 'one' 'a double click while something moves'
    foreach ($i in 1..4) { Send '^t' }
    Click 280 24
    Send '^w'
    if ($on) { Shot 'moving-a-closed-tab' }
    # One was there before.
    foreach ($i in 1..4) { Send '^w' }
    Expect 'one' 'tabs that are closed quickly'
    # The window gets another size on the way.
    Send '%{UP}'
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 900, 600, $true) | Out-Null
    Start-Sleep -Milliseconds 300
    if ($on) { Shot 'moving-another-size' }
    Stop-App "while something moves: $on"
    Check (@(@(Get-Content $settings) -match "^movement $(if ($on) { 'comet' } else { 'no' })$").Count -eq 1) "the settings remember it: $on"
}
# The way of Glint, chosen in the settings while the program runs. The slowest of it takes 340 ms, so 7 seconds here.
"file-explorer settings 1`nspace wide`nmovement comet`nloading own`n" | Set-Content $settings -NoNewline
Start-App "`"$views`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Point 600 640
Set-Row 'Look' 6 @('{END}') 'settings-movement-glint'
Point 600 640
Send '{HOME}'
Send '{ENTER}'
Start-Sleep 5
Send '%{UP}'
Start-Sleep 5
Moves 'glint into a folder' '{ENTER}' 'one' $true
# Tiles go along their rows.
[IO.File]::WriteAllText("$views/one/file 1b.txt", 'x')
Start-Sleep -Milliseconds 1200
$first = Files
Shot 'moving-glint-a-new-tile'
Start-Sleep 5
Check ($first -ne (Files)) 'the tiles glide for a new file'
[IO.File]::Delete("$views/one/file 1b.txt")
Start-Sleep -Milliseconds 1200
$first = Files
Shot 'moving-glint-a-tile-gone'
Start-Sleep 5
Check ($first -ne (Files)) 'the tiles glide when a file is gone'
Moves 'glint to the list' '^g' '' $true 9
Moves 'glint to the grid' '^g' '' $true 9
Moves 'glint larger pictures' '^{+}' '' $true
Send '^{-}'
Start-Sleep 6
Moves 'glint nothing smaller' '^{-}' '' $true
# The files are at their new places at once. Only the preview itself moves, at the right.
Moves 'glint opening the preview' '%p' '' $true 6 560
Moves 'glint closing the preview' '%p' '' $true 6 560
Moves 'glint a new tab' '^t' 'Home' $true
Moves 'glint the tab before' '^+{TAB}' 'one' $true
# A menu gets smaller and fades, and can be opened again at once. Until 0.8.9 the first Esc after Shift+F10 did nothing.
$closed = Files
Send '+{F10}'
Start-Sleep 5
Shot 'moving-glint-menu'
Check ($closed -ne (Files)) 'Shift+F10 opens the menu'
Send '{ESC}'
Shot 'moving-glint-menu-goes'
Start-Sleep 4
Check ($closed -eq (Files)) 'one Esc closes the menu'
Send '+{F10}'
Send '{ESC}'
Start-Sleep 4
Check ($closed -eq (Files)) 'also while it is still coming'
# The mouse makes the picture below it a little larger, and the button a little smaller.
Point 280 200
Start-Sleep 3
Shot 'moving-glint-mouse'
Button 2
Start-Sleep -Milliseconds 500
Shot 'moving-glint-pressed'
Button 4
Point 600 640
Start-Sleep 5
# Files of the test itself come and go in the list.
Send '^g'
Start-Sleep 9
$count = @(Get-ChildItem "$views/one").Count
[IO.File]::WriteAllText("$views/one/file 1b.txt", 'x')
Start-Sleep -Milliseconds 1200
$first = Files
Shot 'moving-glint-a-new-file'
Start-Sleep 5
Check ($first -ne (Files)) 'the rows glide for a new file'
[IO.File]::Delete("$views/one/file 1b.txt")
Start-Sleep -Milliseconds 1200
$first = Files
Shot 'moving-glint-a-file-gone'
Start-Sleep 5
Check ($first -ne (Files)) 'the rows glide when a file is gone'
Check (@(Get-ChildItem "$views/one").Count -eq $count) 'nothing else was changed there'
# Keys count at once here too.
Send '%{UP}'
Send '{HOME}{ENTER}'
Send '{HOME}{ENTER}'
Expect 'deep' 'keys work while something moves as in Glint'
Send '%{UP}'
Send '%{UP}'
Expect 'views' 'and back as in Glint'
# A question of our own, and a tab closed on the way.
List
List
Start-Sleep -Milliseconds 600
Shot 'moving-glint-question'
Start-Sleep 6
Send '{ESC}'
Shot 'moving-glint-question-goes'
foreach ($i in 1..4) { Send '^t' }
# One was there before.
foreach ($i in 1..5) { Send '^w' }
Expect 'views' 'tabs that are closed quickly as in Glint'
# The kind of movement is one row further down.
Set-Row 'Look' 7 @('{END}') 'settings-movement-springy'
Set-Row 'Look' 8 @('{END}') 'settings-loading'
Stop-App 'after moving as in Glint'
$now = @(Get-Content $settings)
foreach ($line in 'movement glint', 'tempo springy', 'loading glint') { Check ($now -contains $line) "the settings remember $line" }
# Without the animations of Windows nothing moves either.
Remove-Item $settings
[Native.Screen]::SystemParametersInfoW(0x1043, 0, [IntPtr]0, 3) | Out-Null
Start-App "`"$views`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Point 600 640
Send '{HOME}'
Send '{ENTER}'
Send '%{UP}'
Start-Sleep 2
Moves 'into a folder without animations' '{ENTER}' 'one' $false
# As the settings of Windows do it: kept for good (1), and everybody is told (2).
"animations on again: $([Native.Screen]::SystemParametersInfoW(0x1043, 0, [IntPtr]1, 3))"
Start-Sleep 1
Send '%{UP}'
Start-Sleep 6
Moves 'into a folder with animations again' '{ENTER}' 'one' $true
Stop-App 'after turning animations off and on'
$now = @(Get-Content $settings)
foreach ($line in 'movement glint', 'tempo usual', 'loading glint') { Check ($now -contains $line) "without a choice it is $line" }

# What the mouse is on gets lighter and darker again little by little: at the end of the row of Home in the sidebar.
function Ground {
    $picture = [Drawing.Bitmap]::new(1, 1)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(204, 152, 0, 0, $picture.Size)
    $c = $picture.GetPixel(0, 0)
    $picture.Dispose()
    [int]$c.G
}
foreach ($on in $true, $false) {
    "file-explorer settings 1`nmovement $(if ($on) { 'comet' } else { 'no' })`n" | Set-Content $settings -NoNewline
    Start-App "`"$views`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Point 600 640
    Start-Sleep 4
    $rest = Ground
    Point 100 146
    Start-Sleep -Milliseconds 300
    $comes = Ground
    Start-Sleep 3
    $full = Ground
    # It costs nothing any more.
    $app.Refresh(); $spent = $app.TotalProcessorTime
    Start-Sleep 3
    $app.Refresh(); $cost = ($app.TotalProcessorTime - $spent).TotalMilliseconds
    Point 600 640
    Start-Sleep -Milliseconds 700
    $goes = Ground
    Start-Sleep 4
    $end = Ground
    "below the mouse: $rest, $comes, $full, and after it $goes, $end; $cost ms of work in 3 seconds at rest"
    Check ($full -gt $rest + 5 -and $end -eq $rest) "the ground below the mouse, movement $on"
    if ($on) { Check ($comes -gt $rest -and $comes -lt $full -and $goes -gt $rest -and $goes -lt $full) 'it comes and goes little by little' }
    else { Check ($comes -eq $full -and $goes -eq $rest) 'it is there and gone at once' }
    Check ($cost -lt 100) 'nothing is drawn while the mouse rests'
    Stop-App "after the ground below the mouse, movement $on"
}
Remove-Item env:FILE_EXPLORER_TEST_SLOW_MOVES
$wrongMoves = $wrong
$wrong = $null
