# Thrown away after the trial: how fast new thumbnails can be made, and in which way.
$ErrorActionPreference = 'Stop'
. ./scripts/scenes.ps1
$trial = "$PWD/target/release/examples/trial.exe"
$root = Join-Path ([IO.Path]::GetTempPath()) "trial-$PID"
New-Item -ItemType Directory "$root/base", out -Force | Out-Null
$jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
$clock = [Diagnostics.Stopwatch]::StartNew()
foreach ($n in 0..7) {
    if ($n % 2) { [Scenes]::Nature("$root/base/base_$n.jpg", $jpeg, 4000 + 8 * $n, 3000) }
    else { [Scenes]::Page("$root/base/base_$n.jpg", $jpeg, 4000 + 8 * $n, 3000) }
}
$base = @(Get-ChildItem "$root/base" | Sort-Object Name)
"made in $($clock.Elapsed.TotalSeconds) s: $(($base | ForEach-Object { [int]($_.Length / 1KB) }) -join ' ') KB; $([Environment]::ProcessorCount) processors"
function Fill($name, $count) {
    New-Item -ItemType Directory "$root/$name" | Out-Null
    foreach ($n in 0..($count - 1)) { [IO.File]::Copy($base[$n % $base.Count].FullName, "$root/$name/IMG $($n.ToString('0000'))_$($n % $base.Count).jpg") }
}
$ways = @('windows', 3), @('windows', 8), @('inside', 2), @('inside', 4), @('inside', 8), @('own', 2), @('own', 4), @('own', 8)
$lines = [Collections.Generic.List[string]]::new()
# The first one only warms up.
Fill 'warm' 20
$warm = & $trial make windows 3 "$root/warm"
$warm
if ($warm[0] -notmatch " 0 failed") { throw "Windows makes none" }
Remove-Item "$root/warm" -Recurse
foreach ($turn in 0..2) {
    foreach ($k in 0..($ways.Count - 1)) {
        $way = $ways[($turn * 3 + $k) % $ways.Count]
        Fill "turn" 120
        $told = & $trial make $way[0] $way[1] "$root/turn"
        $told
        $lines.Add($told[0])
        # What was made inside must be in the store of Windows too.
        if ($turn -eq 0) {
            $check = & $trial same "$root/base" "$root/turn" $(if ($way[0] -eq 'own') { 'own' } else { 'stored' })
            $check
            $lines.Add("  $($check[-1] -replace [regex]::Escape($root))")
        }
        Remove-Item "$root/turn" -Recurse
    }
}
# With fewer rights, as for a person who is no administrator: what do the processes of Windows have then?
Fill 'low' 30
runas /trustlevel:0x20000 "cmd /c $trial make windows 3 $root\low > $PWD\out\low.txt 2>&1"
Start-Sleep 15
Get-Content out/low.txt -ErrorAction Ignore | ForEach-Object { "usual rights: $_"; $lines.Add("usual rights: $_") }
# Ended in the middle of its work.
New-Item -ItemType Directory "$root/ends" | Out-Null
foreach ($i in 0..47) { Fill "ends/$($i.ToString('00'))" 40 }
$ended = & $trial end "$root/ends"
$ended
$lines.Add("$ended")
foreach ($how in 'stored', 'make', 'stored') {
    $all = foreach ($i in 0..47) { & $trial same "$root/base" "$root/ends/$($i.ToString('00'))" $how }
    $sum = 0, 0
    $all | ForEach-Object { if ($_ -match ' (\d+) missing, (\d+) of another size, difference (\d+)') { $sum[0] += [int]$Matches[1]; $sum[1] += [int]$Matches[2] + [int]([int]$Matches[3] -gt 0) } }
    $line = "after 48 ends, ${how}: $($sum[0]) of 1920 missing, $($sum[1]) folders with a wrong one"
    $line
    $lines.Add($line)
}
$all | Select-Object -First 5
Fill 'last' 40
$last = & $trial make windows 3 "$root/last"
$last
$lines.Add("afterwards $($last[0])")
"::notice title=Trial::$($lines -join '%0A')"
Remove-Item $root -Recurse -Force
