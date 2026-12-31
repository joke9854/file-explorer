# Part of `try.ps1`: columns, order and groups by what is in the files themselves. The order on screen is told by what Ctrl+Shift+C
# takes of everything selected, which goes from top to bottom.
$wrongBefore = $wrong
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$media = New-Folder 'media'
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making media'
# A photo with the time at which it was taken, as cameras write it.
function Photo($file, $w, $h, $taken) {
    $picture = [Drawing.Bitmap]::new($w, $h)
    if ($taken) {
        # Nobody can make such an entry, so an empty one is taken and filled.
        $entry = [Runtime.CompilerServices.RuntimeHelpers]::GetUninitializedObject([Drawing.Imaging.PropertyItem])
        $entry.Id = 36867; $entry.Type = 2; $entry.Value = [Text.Encoding]::ASCII.GetBytes("$taken`0"); $entry.Len = $entry.Value.Length
        $picture.SetPropertyItem($entry)
    }
    $picture.Save($file, [Drawing.Imaging.ImageFormat]::Jpeg)
    $picture.Dispose()
}
Photo "$media/a.jpg" 300 200 '2024:07:15 23:30:00'
Photo "$media/b.jpg" 1200 900 '2019:01:02 08:05:00'
Photo "$media/c.jpg" 640 480 '2026:12:24 18:00:00'
Photo "$media/d.jpg" 100 100
# Silence of some seconds, 8000 numbers a second.
function Wave($file, $seconds) {
    $out = [IO.BinaryWriter]::new([IO.File]::Create($file))
    $ascii = [Text.Encoding]::ASCII
    $length = 16000 * $seconds
    $out.Write($ascii.GetBytes('RIFF')); $out.Write([int](36 + $length)); $out.Write($ascii.GetBytes('WAVEfmt '))
    $out.Write(16); $out.Write([int16]1); $out.Write([int16]1); $out.Write(8000); $out.Write(16000); $out.Write([int16]2); $out.Write([int16]16)
    $out.Write($ascii.GetBytes('data')); $out.Write([int]$length); $out.Write([byte[]]::new($length))
    $out.Dispose()
}
Wave "$media/e.wav" 75
Wave "$media/f.wav" 9
Wave "$media/g.wav" 130
# A song with its names in front (ID3 2.3), and silence in frames of 417 bytes: 128 kbit and 44100 numbers a second.
function Song($file, $artist, $album, $title) {
    $names = [Collections.Generic.List[byte]]::new()
    foreach ($pair in @('TPE1', $artist), @('TALB', $album), @('TIT2', $title)) {
        $text = [byte[]](1, 255, 254) + [Text.Encoding]::Unicode.GetBytes($pair[1])
        $names.AddRange([Text.Encoding]::ASCII.GetBytes($pair[0]))
        $names.AddRange([byte[]](0, 0, [Math]::Floor($text.Length / 256), ($text.Length % 256), 0, 0))
        $names.AddRange([byte[]]$text)
    }
    $all = [Collections.Generic.List[byte]]::new()
    $all.AddRange([byte[]](0x49, 0x44, 0x33, 3, 0, 0, 0, 0, [Math]::Floor($names.Count / 128), ($names.Count % 128)))
    $all.AddRange($names)
    $frame = [byte[]]::new(417); $frame[0] = 0xFF; $frame[1] = 0xFB; $frame[2] = 0x90; $frame[3] = 0xC4
    foreach ($n in 1..80) { $all.AddRange($frame) }
    [IO.File]::WriteAllBytes($file, $all.ToArray())
}
$accent = [char]0xE8
Song "$media/h.mp3" 'Zoe' 'Blue' 'Second'
Song "$media/i.mp3" "Caff$accent" 'Red' 'Third'
Song "$media/j.mp3" 'Mina' 'Alba' 'First'
'text' | Set-Content "$media/k.txt"
New-Item -ItemType Directory "$media/folder" | Out-Null
$here = (Get-Item $media).FullName
function Media-Now { @(Get-ChildItem $here -Recurse -Force | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }) -join "`n" }
$mediaBefore = Media-Now
function Readers { @(Others 'for-columns').Count }
function Set-Media($lines) { "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace wide`nlook list name up first`n$lines`n" | Set-Content $settings -NoNewline }
function Order-Now {
    Set-Clipboard 'nothing'
    Send '^a'
    Send '^+c'
    Start-Sleep -Milliseconds 300
    (@("$(Get-Clipboard -Raw)" -split "`r?`n" | Where-Object { $_ } | ForEach-Object { [IO.Path]::GetFileNameWithoutExtension($_.Trim('"')) }) -join ' ')
}
function In-Order($wanted, $what) {
    # Reading may take a moment, above all the first time.
    foreach ($i in 1..12) { $now = Order-Now; if ($now -eq $wanted) { break }; Start-Sleep -Milliseconds 500 }
    Check ($now -eq $wanted) "$what`: $now"
}
# What is not chosen is not read.
Set-Media ''
Start-App "`"$here`""
Start-Sleep 1
In-Order 'folder a b c d e f g h i j k' 'by name'
Check ((Readers) -eq 0) 'without such columns nothing is read from the files'
Point 700 133
Button 8; Button 16
Start-Sleep 1
Shot 'columns-menu'
Send '{ESC}'
Stop-App 'after the menu of the titles'

$wanted = [ordered]@{
    'taken up' = 'folder b a c d e f g h i j k'
    'taken down' = 'folder c a b'
    'dimensions up' = 'folder d a c b'
    'length down' = 'folder g e f'
    'artist up' = 'folder i j h'
    'album up' = 'folder j h i'
    'title up' = 'folder j h i'
}
foreach ($order in $wanted.Keys) {
    Set-Media "own - $order - $here`ncolumns name,size,length,dimensions,taken,artist,album,title $here"
    Start-App "`"$here`""
    Start-Sleep 1
    # Those without the value come last, whichever way it goes. How they stand among themselves is not looked at here.
    $first = $wanted[$order]
    $count = $first.Split(' ').Count
    foreach ($i in 1..20) { $now = Order-Now; if ((($now -split ' ')[0..($count - 1)] -join ' ') -eq $first) { break }; Start-Sleep -Milliseconds 500 }
    Check ((($now -split ' ')[0..($count - 1)] -join ' ') -eq $first) "in order by $order`: $now"
    if ($order -eq 'taken up') { Check ((Readers) -eq 1) 'one process reads them'; Shot 'columns-taken' }
    if ($order -eq 'artist up') { Shot 'columns-artist' }
    # Nobody keeps the files open.
    if ($order -eq 'length down') {
        Start-Sleep 2
        foreach ($name in 'e.wav', 'h.mp3', 'a.jpg') {
            $free = $true
            try { [IO.File]::Open("$here/$name", 'Open', 'ReadWrite', 'None').Dispose() } catch { $free = $false }
            Check $free "nobody holds on to $name after it was read"
        }
    }
    Stop-App "after the order by $order"
}
foreach ($way in @('dark', 'en', 'dimensions'), @('light', 'it', 'taken'), @('dark', 'it', 'length')) {
    $env:FILE_EXPLORER_TEST_LANGUAGE = $way[1]
    $env:FILE_EXPLORER_LOOK = $way[0]
    Set-Media "columns name,size,length,dimensions,taken $here`ngrouped $($way[2]) $here"
    Start-App "`"$here`""
    Start-Sleep 2
    Shot "columns-groups-$($way[2])-$($way[1])"
    Stop-App "after groups by $($way[2])"
}
Remove-Item env:FILE_EXPLORER_TEST_LANGUAGE -ErrorAction Ignore
$env:FILE_EXPLORER_LOOK = 'dark'

# While it is shown: a photo that comes, one that changes, and one that Comet did not read before it was gone.
Set-Media "own - taken up - $here`ncolumns name,size,taken $here"
Start-App "`"$here`""
In-Order 'folder b a c d e f g h i j k' 'before a photo comes'
Photo "$here/new.jpg" 50 50 '2020:05:05 10:00:00'
In-Order 'folder b new a c d e f g h i j k' 'a photo that comes is put in its place'
Photo "$here/new.jpg" 60 50 '2027:05:05 10:00:00'
In-Order 'folder b a c new d e f g h i j k' 'and one that changes in its new one'
Remove-Item "$here/new.jpg"
In-Order 'folder b a c d e f g h i j k' 'and one that goes is gone'
# The process ends in the middle, as a damaged file can make it: everything is still there, and it starts again.
Others 'for-columns' | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep -Milliseconds 500
Photo "$here/late.jpg" 50 50 '2020:05:05 10:00:00'
In-Order 'folder b late a c d e f g h i j k' 'after the process has ended, another one reads'
Remove-Item "$here/late.jpg"
Start-Sleep 17
Check ((Readers) -eq 0) 'the process ends when it has nothing to do'
Stop-App 'after photos that come and go'
Check ((Media-Now) -eq $mediaBefore) 'nothing about the files was changed by reading them'

# What is chosen in a folder is kept for it and only for it, also after it was renamed here.
Set-Media ''
$parent = New-Folder 'keeps columns'
New-Item -ItemType Directory "$parent/one", "$parent/two" | Out-Null
foreach ($n in 'one', 'two') { 'text' | Set-Content "$parent/$n/file.txt" }
$one = (Get-Item "$parent/one").FullName
Start-App "`"$one`""
# A list of 1000 wide has the lines after its titles at these places; the one of the name is moved.
Drag 728 133 @((700, 133), (600, 133), (560, 133))
Shot 'columns-dragged'
Stop-App 'after a column was moved'
$kept = @(Select-String -Path $settings -Pattern '^columns ')
Check ($kept.Count -eq 1 -and $kept[0].Line.EndsWith($one)) "only this folder is remembered: $($kept.Line -join ' | ')"

# Renamed by Comet, it takes them along.
Start-App "`"$one`""
Send '{BACKSPACE}'
Expect 'keeps columns' 'the folder above'
Send '{F2}'
Send '^a'
Send 'uno{ENTER}'
Start-Sleep 2
Stop-App 'after renaming a folder with columns of its own'
Check (Test-Path "$parent/uno") 'the folder was renamed'
$kept = @(Select-String -Path $settings -Pattern '^columns ')
Check ($kept.Count -eq 1 -and $kept[0].Line.EndsWith('uno')) "its columns went with it: $($kept.Line -join ' | ')"

# "Use these columns in all folders": the standard changes, the folder goes with it, and Ctrl+Z puts both back.
function Lines-Of($word) { @(Select-String -Path $settings -Pattern "^$word " | ForEach-Object Line) -join ' | ' }
$keptText = Get-Content $settings -Raw
$standard, $own = (Lines-Of 'standard'), (Lines-Of 'columns')
& {
    # Only here, because its functions have names that others use too.
    . "$PSScriptRoot/files-look.ps1"
    foreach ($back in $false, $true) {
        Start-App "`"$parent/uno`""
        Point 300 133
        Button 8; Start-Sleep -Milliseconds 60; Button 0x10
        Opens 'the menu of the titles'
        if (-not $back) { Shot 'columns-everywhere' }
        Choose 'Use these columns in all folders'
        if ($back) { Send '^z' }
        Start-Sleep 1
        Stop-App 'after using columns everywhere'
        $now, $left = (Lines-Of 'standard'), (Lines-Of 'columns')
        if ($back) { Check ($now -eq $standard -and $left -eq $own) "Ctrl+Z puts back the standard and what the folder had: $now | $left" }
        else { Check ($now -ne $standard -and $left -eq '') "the columns are the standard now: $now, before: $standard, left: $left" }
        # The second time begins as the first one did.
        if (-not $back) { $keptText | Set-Content $settings -NoNewline }
    }
}
Remove-Item env:FILE_EXPLORER_TEST_MENU -ErrorAction Ignore

# How long it takes with 10,000 photos: opening and scrolling without such columns, with them, and in order by one of them.
$pulse.at = [DateTime]::UtcNow.AddSeconds(120); $pulse.step = '10,000 photos'
$ten = New-Folder 'ten thousand'
$day = [DateTime]::new(2020, 1, 1)
foreach ($n in 0..19) { Photo "$root/taken$n.jpg" (400 + 10 * $n) 300 $day.AddDays(17 * $n).ToString('yyyy:MM:dd HH:mm:ss') }
foreach ($n in 1..10000) { [IO.File]::Copy("$root/taken$($n % 20).jpg", "$ten/IMG $($n.ToString('00000')).jpg") }
$tenPath = (Get-Item $ten).FullName
$start = "file-explorer settings 1`nstart tabs`nshown 0`nwindow 4 4 1000 700 96 normal`n"
$end = "tab 0.5 0`npane list name up - - - - $tenPath`n"
$ways = [ordered]@{
    'columns-none' = ''
    'columns-read' = "columns name,date,size,dimensions,taken $tenPath`n"
    'columns-order' = "own - taken up - $tenPath`ncolumns name,date,size,dimensions,taken $tenPath`n"
}
foreach ($turn in 1..2) {
    foreach ($way in $ways.Keys) {
        "$start$($ways[$way])$end" | Set-Content "$root/columns.txt" -NoNewline
        Bench "bench-$way-$turn" '' "--settings `"$root/columns.txt`"" | Tee-Object -Variable report
        if ($way -eq 'columns-order') { Check ("$report" -match 'Read for columns: 10000 files') 'all 10,000 photos were read for the order' }
        if ($way -eq 'columns-none') { Check ("$report" -notmatch 'Read for columns') 'and none without such columns' }
    }
}
$settingsBefore | Set-Content $settings -NoNewline
$wrongColumns = $wrong
$wrong = $wrongBefore
