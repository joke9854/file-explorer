# How long the start with 50,000 files takes, many times, because it is either fast or slow and the middle of a few turns jumps by chance.
# Runs when a commit message contains [look starts <commit> <commit> …], with all 40 characters. These and the present version take turns.
$ErrorActionPreference = 'Stop'
$message = git log -1 --format=%B | Out-String
if ($message -notmatch '\[look starts((?: [0-9a-f]{40})+)\]') { throw 'No commits to compare with' }
$others = $Matches[1].Trim() -split ' '
New-Item -ItemType Directory out -Force | Out-Null
$programs = [ordered]@{}
function Keep($made, $name) {
    New-Item -ItemType Directory "starts/$name" -Force | Out-Null
    Copy-Item $made "starts/$name/comet.exe"
    $programs[$name] = "$PWD/starts/$name/comet.exe"
}
foreach ($other in $others) {
    $short = $other.Substring(0, 7)
    git fetch --depth 1 origin $other
    git worktree add "old-$short" FETCH_HEAD
    cargo build --release --locked --manifest-path "old-$short/Cargo.toml" --target-dir "old-$short/target"
    if ($LASTEXITCODE) { throw "$other could not be built" }
    Keep "old-$short/target/release/comet.exe" $short
}
cargo build --release --locked
if ($LASTEXITCODE) { throw 'This version could not be built' }
Keep 'target/release/comet.exe' 'now'
$folder = Join-Path ([IO.Path]::GetTempPath()) "starts-$PID"
New-Item -ItemType Directory $folder | Out-Null
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
"file-explorer settings 1`nspace wide`n" | Set-Content out/plain.txt -NoNewline
$names = @($programs.Keys)
$start, $read = @{}, @{}
$clock = [Diagnostics.Stopwatch]::StartNew()
foreach ($turn in 0..40) {
    # Rather fewer turns than none at all.
    if ($clock.Elapsed.TotalMinutes -gt 45) { "Stopped after $turn turns"; break }
    foreach ($place in 0..($names.Count - 1)) {
        $name = $names[($turn + $place) % $names.Count]
        $p = Start-Process $programs[$name] "--bench `"$PWD/out/turn.txt`" --settings `"$PWD/out/plain.txt`" `"$folder`"" -PassThru
        if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$name did not finish" }
        # The first turn only warms up.
        if ($turn -eq 0) { continue }
        $text = Get-Content out/turn.txt -Raw
        if ($text -notmatch 'start to first picture: ([\d.]+)') { throw "$name told nothing: $text" }
        $start[$name] += , [double]$Matches[1]
        if ($text -match 'reading the folder: ([\d.]+)') { $read[$name] += , [double]$Matches[1] }
    }
}
# Slow is what lies nearer to the slowest of the usual ones than to the fastest.
$all = @($names | ForEach-Object { $start[$_] } | Sort-Object)
$low, $high = $all[[int][Math]::Floor($all.Count * 0.05)], $all[[int][Math]::Floor($all.Count * 0.95)]
$between = ($low + $high) / 2
$lines = foreach ($name in $names) {
    $s = @($start[$name] | Sort-Object)
    $slow = @($s | Where-Object { $_ -gt $between }).Count
    "${name}: $slow of $($s.Count) slower than $between ms; mean $([Math]::Round(($s | Measure-Object -Average).Average, 1)), middle $($s[[int][Math]::Floor($s.Count / 2)]), fastest $($s[0]), slowest $($s[-1]); reading in the middle $(@($read[$name] | Sort-Object)[[int][Math]::Floor($s.Count / 2)])"
}
"::notice title=Starts with 50000 files, in ms::$($lines -join '%0A')"
$lines
foreach ($name in $names) { "all of ${name}: $($start[$name] -join ' ')" }
Remove-Item $folder -Recurse -Force
Remove-Item out/turn.txt, out/plain.txt
