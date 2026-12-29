# Part of `try.ps1`: how large folders are.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw

# The number itself, to the byte: hidden files count, what is behind a link or only online does not.
$weighed = New-Folder 'weighed'
New-Item -ItemType Directory "$weighed/first/inside", "$weighed/second", "$weighed/hidden", "$weighed/closed", "$root/behind a link" | Out-Null
function Bytes($file, $count) { [IO.File]::WriteAllBytes($file, [byte[]]::new($count)) }
Bytes "$weighed/first/inside/a.bin" 3000000
Bytes "$weighed/first/b.bin" 70000
Bytes "$weighed/second/c.bin" 900000
Bytes "$weighed/hidden/d.bin" 5000
Bytes "$weighed/secret.bin" 200
Bytes "$weighed/plain.bin" 11
Bytes "$weighed/online.bin" 777777
Bytes "$weighed/closed/e.bin" 400000
Bytes "$root/behind a link/f.bin" 8000000
[IO.File]::SetAttributes("$weighed/hidden", 'Hidden, Directory')
[IO.File]::SetAttributes("$weighed/secret.bin", 'Hidden, System')
[IO.File]::SetAttributes("$weighed/online.bin", 'Offline')
New-Item -ItemType Junction "$weighed/link" -Target "$root/behind a link" | Out-Null
New-Item -ItemType SymbolicLink "$weighed/link of a file" -Target "$root/behind a link/f.bin" | Out-Null
function Weigh($name, $folder) {
    $pulse.at = [DateTime]::UtcNow.AddSeconds(200); $pulse.step = $name
    $p = Start-Process $exe "--bench `"$PWD/out/$name.txt`" --weigh `"$folder`"" -PassThru
    if (-not $p.WaitForExit(280000)) { $p.Kill(); Check $false "counting for $name ends"; return }
    $pulse.at = [DateTime]::UtcNow
    $script:weighed_as = Get-Content "out/$name.txt" -Raw
    $weighed_as
    "::notice title=Measured on a GitHub machine without a graphics card, $name::$($weighed_as.Trim() -replace "`r?`n", '%0A')"
}
Weigh 'weigh-open' $weighed
$right = 3000000 + 70000 + 900000 + 5000 + 200 + 11 + 400000
Check ($weighed_as -match " $right bytes " -and $weighed_as -notmatch 'may not be read') "a folder has exactly $right bytes"
# What is hidden is not named unless hidden files are shown, only its sum: in between here, and larger than all others below.
Check ($weighed_as -match 'files not shown: first 3070000, second 900000, closed 400000, Hidden files 5200, plain.bin 11\s') 'hidden things are one part together'
Check ($weighed_as -match 'files shown: first 3070000, second 900000, closed 400000, hidden 5000, secret.bin 200, plain.bin 11\s') 'and have their names while hidden files are shown'
$veiled = New-Folder 'veiled'
New-Item -ItemType Directory "$veiled/cache", "$veiled/seen" | Out-Null
Bytes "$veiled/cache/g.bin" 6000000
Bytes "$veiled/pages.bin" 2000000
Bytes "$veiled/seen/h.bin" 7000000
Bytes "$veiled/note.bin" 300000
[IO.File]::SetAttributes("$veiled/cache", 'Hidden, Directory')
[IO.File]::SetAttributes("$veiled/pages.bin", 'Hidden')
Weigh 'weigh-veiled' $veiled
Check ($weighed_as -match 'files not shown: Hidden files 8000000, seen 7000000, note.bin 300000\s') 'also when they are the most'
Check ($weighed_as -match 'files shown: seen 7000000, cache 6000000, pages.bin 2000000, note.bin 300000\s') 'and one by one while they are shown'
icacls "$weighed\closed" /deny "$($env:USERNAME):(RX)" | Out-Null
try {
    Weigh 'weigh-closed' $weighed
    Check ($weighed_as -match " $($right - 400000) bytes " -and $weighed_as -match 'may not be read') 'what may not be read is left out, and that is known'

    # In the window: the open folder, a selected one, and the card, with bars, in Italian and light too.
    foreach ($way in @('dark', 'en', 'no'), @('light', 'it', 'yes')) {
        $env:FILE_EXPLORER_TEST_LANGUAGE = $way[1]
        $env:FILE_EXPLORER_LOOK = $way[0]
        "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`nbars $($way[2])`nspace wide`npictures 48`n" | Set-Content $settings -NoNewline
        Start-App "`"$weighed`""
        Point 600 640
        Start-Sleep 2
        Shot "weights-open-$($way[1])"
        Send '{HOME}'
        Send '{RIGHT}'
        Point 270 160
        Start-Sleep 2
        Shot "weights-selected-$($way[1])"
        Stop-App "after folder sizes in $($way[1])"
    }
} finally { icacls "$weighed\closed" /remove:d $env:USERNAME | Out-Null }
$env:FILE_EXPLORER_TEST_LANGUAGE = $null
Remove-Item env:FILE_EXPLORER_TEST_LANGUAGE -ErrorAction Ignore
$env:FILE_EXPLORER_LOOK = 'dark'

# Ctrl+H changes the list at once.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`nbars yes`n" | Set-Content $settings -NoNewline
Start-App "`"$veiled`""
Point 600 640
Start-Sleep 2
Shot 'weights-hidden-off'
Send '^h'
Start-Sleep -Milliseconds 300
Shot 'weights-hidden-on'
Send '^h'
Start-Sleep -Milliseconds 300
Shot 'weights-hidden-off-again'
Stop-App 'after showing hidden files beside folder sizes'

# A large folder: the ring turns, and everything rests when nobody looks or when it is done.
function Uses($what, $seconds = 3) {
    $app.Refresh(); $was = $app.TotalProcessorTime
    Start-Sleep $seconds
    $app.Refresh(); $uses = [Math]::Round(($app.TotalProcessorTime - $was).TotalMilliseconds / $seconds)
    "::notice title=Folder sizes::${what}: $uses ms of processor time per second"
    $script:uses = $uses
}
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`n" | Set-Content $settings -NoNewline
Start-App "`"$env:SystemRoot`""
Point 600 640
Start-Sleep 1
Shot 'weights-counting'
Uses 'while C:\Windows is counted'
Shot 'weights-counting-later'
[Native.Mouse]::PostMessageW((Window), 0x112, 0xF020, 0) | Out-Null
Start-Sleep 1
Uses 'minimised in the middle of it'
Check ($uses -lt 40) 'nothing is counted when the window cannot be seen'
[Native.Mouse]::PostMessageW((Window), 0x112, 0xF120, 0) | Out-Null
Start-Sleep 1
Send '%p'
Start-Sleep 1
Uses 'without the preview'
Check ($uses -lt 40) 'nor without the preview'
Stop-App 'in the middle of counting'

$twelve = New-Folder 'twelve'
foreach ($n in 1..12) { Bytes "$twelve/number $n.bin" (100000 * $n) }
# What the preview asked for goes on to its end while the person is in another tab.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`n" | Set-Content $settings -NoNewline
Start-App "`"$twelve`""
Point 600 640
GoTo $env:SystemRoot 'Windows'
# A folder that was left at once is not counted.
Start-Sleep -Milliseconds 600
Send '^t'
Expect 'Home' 'another tab while something is counted'
# Counting waits while the disk is busy, so one quiet second is not the end yet.
$goesOn = $false
$quiet = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt 90) {
    $pulse.at = [DateTime]::UtcNow
    Uses 'in another tab while a folder is counted' 1
    if ($uses -ge 40) { $goesOn = $true; $quiet = 0 } else { $quiet++; if ($quiet -ge 4) { break } }
}
Check ($goesOn -and $quiet -ge 4) "counting goes on in another tab, and ends: after $([int]$clock.Elapsed.TotalSeconds) seconds"
Send '^w'
Start-Sleep -Milliseconds 300
Shot 'weights-back'
Uses 'back in the tab of the counted folder'
Check ($uses -lt 40) 'back there, nothing is counted again'
Stop-App 'after counting in another tab'

# More than five of the largest things, with the keys alone. Closed again, it looks as before.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`nbars yes`n" | Set-Content $settings -NoNewline
Start-App "`"$twelve`""
Point 600 640
Start-Sleep 2
Send '{TAB}'
function Pane-Now($name) {
    Start-Sleep -Milliseconds 500
    Shot $name
    $all = [Drawing.Bitmap]::new("$PWD/out/$name.png")
    $text = [Text.StringBuilder]::new()
    foreach ($y in 130..650) { foreach ($x in 706, 720, 740, 800, 900) { [void]$text.Append($all.GetPixel($x, $y).ToArgb()) } }
    $all.Dispose()
    "$text"
}
$five = Pane-Now 'weights-five'
Send '{ENTER}'
$more = Pane-Now 'weights-more'
Send '{ENTER}'
$less = Pane-Now 'weights-less'
Check ($five -ne $more) 'Enter on the button shows more of the largest things'
Check ($five -eq $less) 'and Enter again shows five'
Stop-App 'after showing more of the largest things'

# While it is counted, others can rename it, and the number follows what changes.
$wide = New-Folder 'wide'
foreach ($n in 1..3000) { New-Item -ItemType Directory "$wide/part $n" | Out-Null; Bytes "$wide/part $n/x.bin" 1000 }
$pulse.at = [DateTime]::UtcNow
Start-App "`"$root`""
Send 'wide'
$tries = 0; $worked = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.ElapsedMilliseconds -lt 3000) {
    $tries++
    $from, $to = if (Test-Path $wide) { $wide, "$wide-away" } else { "$wide-away", $wide }
    try { [IO.Directory]::Move($from, $to); $worked++ } catch { }
    Start-Sleep -Milliseconds 20
}
Check ($worked -gt 0) "a folder that is being counted can be renamed by others: $worked of $tries times"
# The open folder has changed all the time, so it is counted once more.
foreach ($i in 1..15) {
    $pulse.at = [DateTime]::UtcNow
    Uses 'after counting' 2
    if ($uses -lt 40) { break }
}
Check ($uses -lt 40) 'it rests when it is done'
Stop-App 'after renaming what is counted'
# Neither the switch in the menu nor the one in the settings leaves anything behind that turns.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`nweigh no`n" | Set-Content $settings -NoNewline
Start-App "`"$weighed`""
Start-Sleep 1
Shot 'weights-off'
Set-Row 'Files' 2 @('{ENTER}')
Set-Row 'Mouse' 3 @('{ENTER}') 'settings-bars'
Start-Sleep 1
Shot 'weights-on-with-bars'
Stop-App 'after switching folder sizes on'
Check (Select-String -Path $settings -Pattern '^weigh yes$') 'the switch for folder sizes is remembered'
Check (Select-String -Path $settings -Pattern '^bars yes$') 'and that for the bars'
# Without the line for hidden files. The size stays.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`npreview open`n" | Set-Content $settings -NoNewline
Start-App "`"$veiled`""
Point 600 640
Start-Sleep 1
Set-Row 'Files' 4 @('{ENTER}') 'settings-hidden-line'
Start-Sleep 1
Shot 'weights-no-line'
Stop-App 'after switching the line for hidden files off'
Check (Select-String -Path $settings -Pattern '^hidden-line no$') 'the switch for the line of hidden files is remembered'
# How long it takes: Windows itself, with low and with usual priority.
Weigh 'weigh-windows' $env:SystemRoot
Weigh 'weigh-deep' "$root/deep"
# Folders that nothing has read before, much like each other, in turns with low and usual priority.
$n = 0
foreach ($folder in Get-ChildItem 'C:/hostedtoolcache/windows/Python' -Directory -ErrorAction Ignore | Select-Object -First 6) {
    $env:FILE_EXPLORER_TEST_WEIGH = "$(if ($n % 2) { 'usual' } else { 'low' }) 1"
    Weigh "weigh-new-$n" $folder.FullName
    $n++
}
Remove-Item env:FILE_EXPLORER_TEST_WEIGH -ErrorAction Ignore

$settingsBefore | Set-Content $settings -NoNewline
$wrongWeights = $wrong
$wrong = $null
