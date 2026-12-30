# Compares this version with an earlier one, by taking turns on the same machine, because the
# speed of these machines varies. Runs when a commit message contains [compare], for the one in
# main, or [compare <commit>], with all 40 characters. [compare <commit> <older commit>] has both take turns. [compare photos 72 <commit>] compares
# thumbnails in tiles of that size, which takes about 15 minutes. [compare photos opening 72 <commit>] opens a folder of new photos,
# also once with "Movement" off, which shows how much of the time is only movement and fading. Both load pictures once more in Glint's way.
$ErrorActionPreference = 'Stop'
$message = git log -1 --format=%B | Out-String
$other = if ($message -match '\[compare( photos (?:opening )?\d+)? ([0-9a-f]{40})[\] ]') { $Matches[2] } else { 'main' }
$older = if ($message -match '\[compare [0-9a-f]{40} ([0-9a-f]{40})\]') { $Matches[1] }
function Build-Old($other, $into) {
    git fetch --depth 1 origin $other
    git worktree add $into FETCH_HEAD
    # The older one counts late frames too, in the place where it tells those at 99%.
    $source = "$into/src/win/mod.rs"
    $text = Get-Content $source -Raw
    $new = $text.Replace('v[v.len() * 99 / 100]', 'v.iter().filter(|&x| *x > v[v.len() / 2] + 8.0).count() as f64')
    # An older one drew once more for every thumbnail that arrives while the measurement scrolls, which real scrolling never does.
    if ($new -notmatch 'fn bench_scrolls') {
        $new = $new.Replace('with_app(|app| app.gliding()) == Some(true)', 'with_app(|app| app.gliding() || app.bench.as_ref().is_some_and(|b| b.frames.len() < BENCH_FRAMES && b.find.is_none() && b.preview.is_none())) == Some(true)')
    }
    Set-Content $source $new -NoNewline
    cargo build --release --locked --manifest-path $into/Cargo.toml --target-dir $into/target
    if ($LASTEXITCODE) { throw "$other could not be built" }
}
Build-Old $other 'old'
if ($older) { Build-Old $older 'older' }
$folder = Join-Path ([IO.Path]::GetTempPath()) 'compare'
New-Item -ItemType Directory $folder, out -Force | Out-Null
# Each program twice, which shows how far apart two results are by chance alone. All are fresh
# copies, in case it matters to Windows how often a program ran before.
$programs = [ordered]@{}
foreach ($name in @('before', 'now', 'before again', 'now again') + @(if ($older) { 'before that' })) {
    $from = if ($name -eq 'before that') { 'older/target' } elseif ($name -like 'before*') { 'old/target' } else { 'target' }
    $programs[$name] = "$PWD/compare/$($name -replace ' ', '-')/file-explorer.exe"
    New-Item -ItemType Directory (Split-Path $programs[$name]) -Force | Out-Null
    # Before 0.8.5 the program had another name.
    $made = "$from/release/comet.exe"
    if (-not (Test-Path $made)) { $made = "$from/release/file-explorer.exe" }
    Copy-Item $made $programs[$name]
}
$names = @('before', 'now', 'before again', 'now again')
function Middle($values) { ($values | Sort-Object)[[int][Math]::Floor($values.Count / 2)] }
if ($message -match '\[compare photos (opening )?(\d+)') {
    $size = $Matches[2]
    $opening = [bool]$Matches[1]
    . ./scripts/scenes.ps1
    Add-Type -Path ./scripts/native.cs
    $jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
    # As large as those of a phone.
    foreach ($n in 0..9) {
        [Scenes]::Page("$folder/page$n.jpg", $jpeg, 4000 + $n, 3000)
        [Scenes]::Nature("$folder/nature$n.jpg", $jpeg, 4000 + $n, 3000)
    }
    $base = Get-ChildItem $folder -File
    function Save-Screen($as) {
        $picture = [Drawing.Bitmap]::new(1010, 710)
        [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
        $picture.Save("$PWD/out/$as.png")
        $picture.Dispose()
    }
    # Once without the process that makes several at a time, which shows what comes from that.
    $programs['now, Windows alone'] = $programs['now again']
    $programs['now, as Comet'] = $programs['now again']
    $names = @('before', 'now', 'before again', 'now, Windows alone', 'now, as Comet')
    # Each has a square in the middle that nothing else on the screen looks like, so that thumbnails can be counted from outside,
    # the same way for every version. What `--bench` tells about photos says nothing here: it goes through the whole folder first.
    foreach ($file in $base) {
        $picture = [Drawing.Bitmap]::new($file.FullName)
        $marked = [Drawing.Bitmap]::new($picture)
        $picture.Dispose()
        $g = [Drawing.Graphics]::FromImage($marked)
        $g.FillRectangle([Drawing.SolidBrush]::new([Drawing.Color]::FromArgb(230, 20, 200)), 1200, 900, 1600, 1200)
        $g.Dispose()
        $marked.Save($file.FullName, $jpeg)
        $marked.Dispose()
    }
    Add-Type -Path ./scripts/screen.cs -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.Core, System.Private.Windows.GdiPlus -IgnoreWarnings -WarningAction Ignore
    function Fill($own, $time) {
        New-Item -ItemType Directory $own | Out-Null
        foreach ($n in 1..300) { [IO.File]::Copy($base[$n % $base.Count].FullName, "$own/IMG_$($n.ToString('000')).jpg") }
        # Windows must know none of them yet, or it would be measured how fast its store is.
        foreach ($n in 1, 150, 300) { if ($null -ne [Thumbnail]::Points((Get-Item "$own/IMG_$($n.ToString('000')).jpg").FullName, $false)) { throw 'A new photo has a thumbnail already' } }
        if ($time -eq 'half') { foreach ($n in 1..120) { if ($n % 2) { [Thumbnail]::Make((Get-Item "$own/IMG_$($n.ToString('000')).jpg").FullName, 256) | Out-Null } } }
    }
    # Since 0.8.5 a folder shows its newest photos before it is opened, which would make some of them early. So that is off in every version here: only opening counts.
    function Run-For($name, $own, $more, $do) {
        "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace wide`nstart tabs`nshown 0`ntab 0.5 0`npane grid name up - - - - $((Get-Item $own).FullName)`nsize $size`npictures $size`nmovement $(if ($name -like '*no movement') { 'no' } else { 'glint' })`n$(if ($name -like '*as Comet') { "loading own`n" } else { "loading glint`n" })folders none`n" | Set-Content "$folder/photos.txt"
        # Newer versions of PowerShell do not take a variable away that is set to nothing.
        Remove-Item env:FILE_EXPLORER_TEST_NO_PHOTOS -ErrorAction Ignore
        if ($name -like '*alone') { $env:FILE_EXPLORER_TEST_NO_PHOTOS = 1 }
        & $do (Start-Process $programs[$name] "$more --settings `"$folder/photos.txt`"" -PassThru)
    }
    $found = [ordered]@{}
    function Note($what, $name, $value) { if (-not $found.Contains($what)) { $found[$what] = @{} }; $found[$what][$name] += , [double]$value }
    if ($opening) { $programs['now, no movement'] = $programs['now again']; $names = @('before', 'now', 'before again', 'now, no movement', 'now, as Comet') }
    # The program is there already. A folder is opened in it, and then its end is shown.
    if ($opening) {
        Add-Type -AssemblyName System.Windows.Forms
        # When the last look was that found less than there is in the end, so whatever was there before does not matter. The first
        # screen shows 4 rows of 6. Those of the next row cannot be seen, but Windows can be asked whether it has them.
        function Watch($next) {
            $seen = [Collections.Generic.List[object]]::new()
            $left = [Collections.Generic.List[string]]::new([string[]]@($next))
            $stored = 0
            $changed = 0
            while ($clock.ElapsedMilliseconds -lt 15000) {
                $count = [Screen]::Count(4, 100, 1000, 560, 230, 20, 200)
                $now = $clock.ElapsedMilliseconds
                if (-not $seen.Count -or $count -ne $seen[-1][1]) { $changed = $now }
                $seen.Add(@($now, $count))
                while ($left.Count -and $null -ne [Thumbnail]::Points($left[0], $false)) { $left.RemoveAt(0); $stored = $clock.ElapsedMilliseconds }
                if ($count -gt 0 -and -not $left.Count -and $now - [Math]::Max($changed, $stored) -gt 2500) { break }
                Start-Sleep -Milliseconds 5
            }
            $all = $seen[-1][1]
            if ($all -lt 500) { throw "$name shows no thumbnails: $all" }
            if ($left.Count) { "Wrong: $name did not make those of the next row: $left" | Out-Host; $stored = 15000 }
            $late = 0
            foreach ($i in 0..($seen.Count - 1)) { if ($seen[$i][1] -lt 0.98 * $all) { $late = $i + 1 } }
            $there = $seen[$late][0]
            @($there, [Math]::Max($there, $stored))
        }
        foreach ($turn in 0..5) {
            foreach ($place in 0..4) {
                $name = $names[($turn + $place) % 5]
                $own = "$folder/$turn $place opening"
                New-Item -ItemType Directory $own | Out-Null
                Fill "$own/new" 'new'
                $inside = (Get-Item "$own/new").FullName
                $open = {
                    param($p)
                    Start-Sleep 3
                    [Windows.Forms.SendKeys]::SendWait('new')
                    Start-Sleep 1
                    if ([Screen]::Count(4, 100, 1000, 560, 230, 20, 200) -gt 0) { throw 'There are photos before the folder is opened' }
                    $clock = [Diagnostics.Stopwatch]::StartNew()
                    [Windows.Forms.SendKeys]::SendWait('{ENTER}')
                    $first = Watch (25..30 | ForEach-Object { "$inside\IMG_0$_.jpg" })
                    if ($turn -eq 1) { Save-Screen "opened-$($name -replace '[ ,]+', '-')" }
                    if ($null -ne [Thumbnail]::Points("$inside\IMG_299.jpg", $false)) { throw 'The end has thumbnails already' }
                    $clock.Restart()
                    [Windows.Forms.SendKeys]::SendWait('{END}')
                    $end = Watch @()
                    if ($turn -eq 1) { Save-Screen "end-$($name -replace '[ ,]+', '-')" }
                    # Out of it and in again, as when one goes through several folders.
                    [Windows.Forms.SendKeys]::SendWait('%{UP}')
                    Start-Sleep 3
                    if ([Screen]::Count(4, 100, 1000, 560, 230, 20, 200) -gt 0) { throw 'There are photos after leaving the folder' }
                    $p.Refresh()
                    $left = $p.PrivateMemorySize64 / 1MB
                    $clock.Restart()
                    [Windows.Forms.SendKeys]::SendWait('{ENTER}')
                    $again = Watch @()
                    $p.CloseMainWindow() | Out-Null
                    if (-not $p.WaitForExit(10000)) { $p.Kill(); throw "$name did not close" }
                    if ($turn -eq 0) { return }
                    Note 'folder opened: the first screen is there after' $name $first[0]
                    Note 'folder opened: the first screen and the next row are there after' $name $first[1]
                    Note 'End pressed: that screen is there after' $name $end[0]
                    Note 'the same folder opened again: the first screen is there after' $name $again[0]
                    Note 'memory 3 seconds after leaving it' $name ([Math]::Round($left, 1))
                }
                Run-For $name $own '' $open
                Remove-Item $own -Recurse -Force
            }
        }
    }
    foreach ($turn in 0..5) {
        if ($opening) { break }
        foreach ($place in 0..4) {
            $name = $names[($turn + $place) % 5]
            foreach ($time in 'new', 'half') {
                $own = "$folder/$turn $place $time"
                Fill $own $time
                $see = {
                    param($p)
                    $clock = [Diagnostics.Stopwatch]::StartNew()
                    $seen = [Collections.Generic.List[object]]::new()
                    # Until nothing has been added for a while.
                    while ($clock.ElapsedMilliseconds -lt 20000) {
                        $count = [Screen]::Count(4, 100, 1000, 560, 230, 20, 200)
                        $now = $clock.ElapsedMilliseconds
                        if (-not $seen.Count -or $count -gt $seen[-1][1]) { $seen.Add(@($now, $count)) }
                        if ($seen[-1][1] -gt 0 -and $now - $seen[-1][0] -gt 2500) { break }
                        Start-Sleep -Milliseconds 5
                    }
                    if ($turn -eq 1 -and $time -eq 'new') { Save-Screen "photos-$($name -replace '[ ,]+', '-')" }
                    $p.CloseMainWindow() | Out-Null
                    if (-not $p.WaitForExit(10000)) { $p.Kill(); throw "$name did not close" }
                    $all = $seen[-1][1]
                    if ($all -lt 500) { throw "$name shows no thumbnails: $all" }
                    # The first turn only warms up.
                    if ($turn -eq 0) { return }
                    foreach ($part in 0.45, 0.98) { Note "${time}: $([int](100 * $part))% of the thumbnails on the first screen are there after" $name ($seen | Where-Object { $_[1] -ge $part * $all } | Select-Object -First 1)[0] }
                    "$turn ${time}, ${name}: $(($seen | ForEach-Object { "$($_[0]):$($_[1])" }) -join ' ')"
                }
                Run-For $name $own '' $see
                Remove-Item $own -Recurse -Force
            }
            # Scrolling while new ones are made.
            $own = "$folder/$turn $place scroll"
            Fill $own 'new'
            $measure = {
                param($p)
                if (-not $p.WaitForExit(150000)) { $p.Kill(); throw "$name did not finish" }
                $text = Get-Content "$PWD/out/turn.txt" -Raw
                if ($turn -eq 0) { return }
                if ($text -match 'grid: late: (\d+) frames were slow to draw, (\d+)') { Note 'scrolling through new ones: frames slow to draw' $name $Matches[1]; Note 'scrolling through new ones: refreshes missed' $name $Matches[2] }
                else {
                    if ($text -match 'grid: drawing a frame: .* typical, ([\d.]+) ms at 99%') { Note 'scrolling through new ones: frames slow to draw' $name $Matches[1] }
                    if ($text -match 'grid: time between frames: .* typical, ([\d.]+) ms at 99%') { Note 'scrolling through new ones: refreshes missed' $name $Matches[1] }
                }
                if ($text -match 'before, ([\d.]+) MB at most, ([\d.]+)') { Note 'memory at most' $name $Matches[1]; Note 'memory after leaving' $name $Matches[2] }
                if ($text -match 'taking over a picture: ([\d.]+) ms each, ([\d.]+) ms') { Note 'taking over a picture' $name $Matches[1]; Note 'taking over pictures, at most before one frame' $name $Matches[2] }
                if ($text -match 'makes new ones: ([\d.]+)') { Note 'memory of the process for photos' $name $Matches[1] }
            }
            Run-For $name $own "--bench `"$PWD/out/turn.txt`" --photos" $measure
            Remove-Item $own -Recurse -Force
        }
    }
    $lines = foreach ($what in $found.Keys) { "${what}: " + (($names | Where-Object { $found[$what][$_] } | ForEach-Object { "$_ $(Middle $found[$what][$_])" }) -join ', ') }
    "::notice title=Photos in tiles of $size compared with $other, middle of 5 turns, in ms and MB::$($lines -join '%0A')"
    foreach ($what in $found.Keys) { foreach ($name in $names) { "all of $size, $what|${name}: $($found[$what][$name] -join ' ')" } }
    Remove-Item "$folder/*" -Recurse -Force
    Remove-Item out/turn.txt -ErrorAction Ignore
    Remove-Item env:FILE_EXPLORER_TEST_NO_PHOTOS -ErrorAction Ignore
    # Both in one run: [compare photos opening 72 <commit>] [compare <commit>].
    if ($message -notmatch '\[compare( [0-9a-f]{40}){0,2}\]') { exit 0 }
}
$names = @('before', 'now', $(if ($older) { 'before that' } else { 'before again' }), 'now again')
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
# As it is after the first time: the usual folders are known. Older versions skip those lines.
$known = foreach ($name in 'Desktop', 'Documents', 'Downloads', 'Pictures', 'Music', 'Videos') { "place $name`t$env:USERPROFILE\$name`n" }
"file-explorer settings 1`nspace wide`n$(-join $known)" | Set-Content out/known.txt -NoNewline
$tab = "tab 0.5 0`npane grid name up - - - - $env:SystemRoot`n"
"file-explorer settings 1`nspace wide`n$(-join $known)start tabs`nshown 0`n$($tab * 4)" | Set-Content out/tabs.txt -NoNewline
# A frosted theme against the plain one of the version before, which does not know the choice.
Add-Type -AssemblyName System.Drawing
$wall = [Drawing.Bitmap]::new(1920, 1080)
[Drawing.Graphics]::FromImage($wall).Clear([Drawing.Color]::DeepPink)
$wall.Save("$PWD/out/wall.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
$wall.Dispose()
$env:FILE_EXPLORER_TEST_WALLPAPER = "$PWD/out/wall.jpg"
"file-explorer settings 1`nspace wide`n$(-join $known)theme frosted-dark`n" | Set-Content out/frosted.txt -NoNewline
# What the coloured icons of places cost. Versions before 0.8.5 have only those in one colour and skip the line.
"file-explorer settings 1`nspace wide`n$(-join $known)places one`n" | Set-Content out/one.txt -NoNewline
$scenes = [ordered]@{
    '50000 files' = "`"$folder`""; 'a normal start' = "--settings `"$PWD/out/known.txt`""; 'a normal start, icons in one colour' = "--settings `"$PWD/out/one.txt`""; 'a start with four tabs' = "--settings `"$PWD/out/tabs.txt`""
    '50000 files, now frosted' = "--settings `"$PWD/out/frosted.txt`" `"$folder`""
}
$found = @{}
foreach ($turn in 0..8) {
    # Another one goes first each time, since the place in the row matters too.
    foreach ($place in 0..3) {
        $name = $names[($turn + $place) % 4]
        foreach ($scene in $scenes.Keys) {
            $file = "$PWD/out/turn.txt"
            $p = Start-Process $programs[$name] "--bench `"$file`" $($scenes[$scene])" -PassThru
            if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$name did not finish" }
            # The first turn only warms up.
            if ($turn -eq 0) { continue }
            foreach ($line in Get-Content $file) {
                if ($line -match '^(\w+: )drawing a frame: .* ([\d.]+) ms worst') {
                    $found["$scene|$($Matches[1])the slowest frame|$name"] += , [double]$Matches[2]
                }
                if ($line -match '^(\w+: )late: (\d+) frames were slow to draw, (\d+)') {
                    $found["$scene|$($Matches[1])slow to draw|$name"] += , [double]$Matches[2]
                    $found["$scene|$($Matches[1])refreshes missed|$name"] += , [double]$Matches[3]
                }
                elseif ($name -like 'before*' -and $line -match '^(\w+: )(drawing a frame|time between frames): .* typical, ([\d.]+) ms at 99%') {
                    $what = if ($Matches[2] -eq 'drawing a frame') { 'slow to draw' } else { 'refreshes missed' }
                    $found["$scene|$($Matches[1])$what|$name"] += , [double]$Matches[3]
                }
                if ($line -match ': the slowest: |^own drawings: ') { "$scene, ${name}, $line" }
                # Should this be stopped before the end, something is known at least.
                if ($line -match '^start to first picture: ([\d.]+)') { "$turn $scene, ${name}: $($Matches[1])" }
                if ($line -match '^(start to first picture|reading the folder|\w+: drawing a frame|\w+: time between frames|\w+: memory): ([\d.]+)') {
                    $found["$scene|$($Matches[1])|$name"] += , [double]$Matches[2]
                }
            }
        }
    }
}
foreach ($scene in $scenes.Keys) {
    $lines = foreach ($what in 'start to first picture', 'reading the folder', 'grid: drawing a frame', 'list: drawing a frame', 'grid: the slowest frame', 'list: the slowest frame', 'grid: slow to draw', 'list: slow to draw', 'grid: refreshes missed', 'list: refreshes missed', 'grid: time between frames', 'list: time between frames', 'grid: memory', 'list: memory') {
        "${what}: " + (($names | ForEach-Object { "$_ $(Middle $found["$scene|$what|$_"])" }) -join ', ')
    }
    "::notice title=Compared with $other, middle of 8 turns, $scene, in ms and MB::$($lines -join '%0A')"
}
foreach ($key in $found.Keys | Sort-Object) { "all of ${key}: $($found[$key] -join ' ')" }
Remove-Item $folder -Recurse -Force
Remove-Item out/turn.txt, out/known.txt, out/tabs.txt, out/one.txt, out/frosted.txt, out/wall.jpg
