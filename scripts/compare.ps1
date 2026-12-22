# Compares this version with an earlier one, by taking turns on the same machine, because the
# speed of these machines varies. Runs when a commit message contains [compare], for the one in
# main, or [compare <commit>], with all 40 characters.
$ErrorActionPreference = 'Stop'
$other = if ((git log -1 --format=%B | Out-String) -match '\[compare ([0-9a-f]{40})\]') { $Matches[1] } else { 'main' }
git fetch --depth 1 origin $other
git worktree add old FETCH_HEAD
cargo build --release --locked --manifest-path old/Cargo.toml --target-dir old/target
if ($LASTEXITCODE) { throw "$other could not be built" }
$folder = Join-Path ([IO.Path]::GetTempPath()) 'compare'
New-Item -ItemType Directory $folder, out -Force | Out-Null
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
# As it is after the first time: the usual folders are known. Older versions skip those lines.
$known = foreach ($name in 'Desktop', 'Documents', 'Downloads', 'Pictures', 'Music', 'Videos') { "place $name`t$env:USERPROFILE\$name`n" }
"file-explorer settings 1`n$(-join $known)" | Set-Content out/known.txt -NoNewline
$scenes = [ordered]@{ '50000 files' = "`"$folder`""; 'a normal start' = "--settings `"$PWD/out/known.txt`"" }
# Each program twice, which shows how far apart two results are by chance alone. All are fresh
# copies: one that ran many times before was not treated the same by Windows.
$programs = [ordered]@{}
foreach ($name in 'before', 'now', 'before again', 'now again') {
    $from = if ($name -like 'before*') { 'old/target' } else { 'target' }
    $programs[$name] = "$PWD/compare/$($name -replace ' ', '-')/file-explorer.exe"
    New-Item -ItemType Directory (Split-Path $programs[$name]) -Force | Out-Null
    Copy-Item "$from/release/file-explorer.exe" $programs[$name]
}
$names = @($programs.Keys)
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
                if ($line -match '^(start to first picture|reading the folder|\w+: drawing a frame|\w+: memory): ([\d.]+)') {
                    $found["$scene|$($Matches[1])|$name"] += , [double]$Matches[2]
                }
            }
        }
    }
}
function Middle($values) { ($values | Sort-Object)[[int][Math]::Floor($values.Count / 2)] }
foreach ($scene in $scenes.Keys) {
    $lines = foreach ($what in 'start to first picture', 'reading the folder', 'grid: drawing a frame', 'list: drawing a frame', 'grid: memory', 'list: memory') {
        "${what}: " + (($names | ForEach-Object { "$_ $(Middle $found["$scene|$what|$_"])" }) -join ', ')
    }
    "::notice title=Compared with $other, middle of 12 turns, $scene, in ms and MB::$($lines -join '%0A')"
}
foreach ($key in $found.Keys | Sort-Object) { "all of ${key}: $($found[$key] -join ' ')" }
Remove-Item $folder -Recurse -Force
Remove-Item out/turn.txt, out/known.txt
