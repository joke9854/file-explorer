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
function Files {
    $picture = [Drawing.Bitmap]::new(440, 300)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(230, 150, 0, 0, $picture.Size)
    $all = $picture.LockBits([Drawing.Rectangle]::new(0, 0, 440, 300), 'ReadOnly', 'Format32bppRgb')
    $bytes = [byte[]]::new($all.Stride * 300)
    [Runtime.InteropServices.Marshal]::Copy($all.Scan0, $bytes, 0, $bytes.Length)
    $picture.UnlockBits($all)
    $picture.Dispose()
    [Convert]::ToHexString([Security.Cryptography.SHA256]::HashData($bytes))
}
function Moves($what, $keys, $title, $does) {
    Send $keys
    if ($title) { Expect $title $what }
    $first = Files
    if ($does) { Shot "moving-$($what -replace ' ', '-')" }
    Start-Sleep 6
    Check (($first -ne (Files)) -eq $does) "$what$(if ($does) { ' moves' } else { ' does not move' })"
}
$env:FILE_EXPLORER_TEST_SLOW_MOVES = 20
foreach ($on in $true, $false) {
    # Only with much space do the two folders move to other places when the preview opens. With little they stay where they are.
    "file-explorer settings 1`nspace wide`n" | Set-Content $settings -NoNewline
    Start-App "`"$views`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    Point 600 640
    if (-not $on) { Set-Row 'Look' 6 @(' ') 'settings-movement'; Point 600 640 }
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
    Check (@(@(Get-Content $settings) -match "^movement $(if ($on) { 'yes' } else { 'no' })$").Count -eq 1) "the settings remember it: $on"
}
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

# What the mouse is on gets lighter and darker again little by little: at the end of the row of Home in the sidebar.
function Ground {
    $picture = [Drawing.Bitmap]::new(1, 1)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(204, 152, 0, 0, $picture.Size)
    $c = $picture.GetPixel(0, 0)
    $picture.Dispose()
    [int]$c.G
}
foreach ($on in $true, $false) {
    "file-explorer settings 1`nmovement $(if ($on) { 'yes' } else { 'no' })`n" | Set-Content $settings -NoNewline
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
