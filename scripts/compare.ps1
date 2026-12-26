# Compares this version with an earlier one, by taking turns on the same machine, because the
# speed of these machines varies. Runs when a commit message contains [compare], for the one in
# main, or [compare <commit>], with all 40 characters. [compare photos 72 <commit>] compares
# thumbnails in tiles of that size, which takes about 15 minutes.
$ErrorActionPreference = 'Stop'
$message = git log -1 --format=%B | Out-String
$other = if ($message -match '\[compare( photos \d+)? ([0-9a-f]{40})\]') { $Matches[2] } else { 'main' }
git fetch --depth 1 origin $other
git worktree add old FETCH_HEAD
# The older one counts late frames too, in the place where it tells those at 99%.
$source = 'old/src/win/mod.rs'
$text = Get-Content $source -Raw
$new = $text.Replace('v[v.len() * 99 / 100]', 'v.iter().filter(|&x| *x > v[v.len() / 2] + 8.0).count() as f64')
Set-Content $source $new -NoNewline
cargo build --release --locked --manifest-path old/Cargo.toml --target-dir old/target
if ($LASTEXITCODE) { throw "$other could not be built" }
$folder = Join-Path ([IO.Path]::GetTempPath()) 'compare'
New-Item -ItemType Directory $folder, out -Force | Out-Null
# Each program twice, which shows how far apart two results are by chance alone. All are fresh
# copies, in case it matters to Windows how often a program ran before.
$programs = [ordered]@{}
foreach ($name in 'before', 'now', 'before again', 'now again') {
    $from = if ($name -like 'before*') { 'old/target' } else { 'target' }
    $programs[$name] = "$PWD/compare/$($name -replace ' ', '-')/file-explorer.exe"
    New-Item -ItemType Directory (Split-Path $programs[$name]) -Force | Out-Null
    Copy-Item "$from/release/file-explorer.exe" $programs[$name]
}
$names = @($programs.Keys)
function Middle($values) { ($values | Sort-Object)[[int][Math]::Floor($values.Count / 2)] }
if ($message -match '\[compare photos (\d+)') {
    $size = $Matches[1]
    ./scripts/scenes.ps1
    $jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
    foreach ($n in 0..19) {
        [Scenes]::Page("$folder/page$n.jpg", $jpeg, 1600 + $n, 1200)
        [Scenes]::Nature("$folder/nature$n.jpg", $jpeg, 1600 + $n, 1200)
    }
    $base = Get-ChildItem $folder
    & {
        $found = @{}
        foreach ($turn in 0..2) {
            foreach ($place in 0..3) {
                $name = $names[($turn + $place) % 4]
                # A folder of its own, which Windows has no thumbnails of yet.
                $own = "$folder/$size $turn $place"
                New-Item -ItemType Directory $own | Out-Null
                foreach ($n in 1..500) { [IO.File]::Copy($base[$n % 40].FullName, "$own/IMG_$n.jpg") }
                "file-explorer settings 1`nstart tabs`nshown 0`ntab 0.5 0`npane grid name up - - - - $((Get-Item $own).FullName)`nsize $size`n" | Set-Content "$folder/photos.txt"
                foreach ($time in 'first', 'again') {
                    $file = "$PWD/out/turn.txt"
                    $p = Start-Process $programs[$name] "--bench `"$file`" --photos --settings `"$folder/photos.txt`"" -PassThru
                    if (-not $p.WaitForExit(90000)) { $p.Kill(); throw "$name did not finish" }
                    $text = Get-Content $file -Raw
                    $numbers = [ordered]@{
                        'a new screen, typical' = 'filled in ([\d.]+)'; 'a new screen, worst' = 'typical, ([\d.]+) ms worst\s+photos: scrolling'
                        'frames lacking one' = 'slowly, (\d+)'; 'memory at most' = 'before, ([\d.]+)'; 'memory after leaving' = 'at most, ([\d.]+) MB after leaving\s+photos: giving'
                    }
                    foreach ($what in $numbers.Keys) {
                        if ($text -notmatch $numbers[$what]) { throw "No '$what' in $text" }
                        $found["$time, $what|$name"] += , [double]$Matches[1]
                    }
                }
                Remove-Item $own -Recurse -Force
            }
        }
        $lines = foreach ($time in 'first', 'again') {
            foreach ($what in $numbers.Keys) {
                "$time, ${what}: " + (($names | ForEach-Object { "$_ $(Middle $found["$time, $what|$_"])" }) -join ', ')
            }
        }
        "::notice title=Photos in tiles of $size compared with $other, middle of 3 turns, in ms and MB::$($lines -join '%0A')"
        foreach ($key in $found.Keys | Sort-Object) { "all of $size, ${key}: $($found[$key] -join ' ')" }
    }
    Remove-Item $folder -Recurse -Force
    Remove-Item out/turn.txt
    exit 0
}
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
# As it is after the first time: the usual folders are known. Older versions skip those lines.
$known = foreach ($name in 'Desktop', 'Documents', 'Downloads', 'Pictures', 'Music', 'Videos') { "place $name`t$env:USERPROFILE\$name`n" }
"file-explorer settings 1`n$(-join $known)" | Set-Content out/known.txt -NoNewline
$tab = "tab 0.5 0`npane grid name up - - - - $env:SystemRoot`n"
"file-explorer settings 1`n$(-join $known)start tabs`nshown 0`n$($tab * 4)" | Set-Content out/tabs.txt -NoNewline
# A frosted theme against the plain one of the version before, which does not know the choice.
Add-Type -AssemblyName System.Drawing
$wall = [Drawing.Bitmap]::new(1920, 1080)
[Drawing.Graphics]::FromImage($wall).Clear([Drawing.Color]::DeepPink)
$wall.Save("$PWD/out/wall.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
$wall.Dispose()
$env:FILE_EXPLORER_TEST_WALLPAPER = "$PWD/out/wall.jpg"
"file-explorer settings 1`n$(-join $known)theme frosted-dark`n" | Set-Content out/frosted.txt -NoNewline
$scenes = [ordered]@{
    '50000 files' = "`"$folder`""; 'a normal start' = "--settings `"$PWD/out/known.txt`""; 'a start with four tabs' = "--settings `"$PWD/out/tabs.txt`""
    '50000 files, now frosted' = "--settings `"$PWD/out/frosted.txt`" `"$folder`""
}
$found = @{}
foreach ($turn in 0..12) {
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
                if ($line -match ': the slowest: ') { "$scene, ${name}, $line" }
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
    "::notice title=Compared with $other, middle of 12 turns, $scene, in ms and MB::$($lines -join '%0A')"
}
foreach ($key in $found.Keys | Sort-Object) { "all of ${key}: $($found[$key] -join ' ')" }
Remove-Item $folder -Recurse -Force
Remove-Item out/turn.txt, out/known.txt, out/tabs.txt, out/frosted.txt, out/wall.jpg
