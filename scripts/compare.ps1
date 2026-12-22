# Compares this version with the one in main, by taking turns on the same machine, because the
# speed of these machines varies. Runs when a commit message contains [compare].
$ErrorActionPreference = 'Stop'
git fetch --depth 1 origin main
git worktree add old FETCH_HEAD
cargo build --release --locked --manifest-path old/Cargo.toml --target-dir old/target
if ($LASTEXITCODE) { throw 'main could not be built' }
$folder = Join-Path ([IO.Path]::GetTempPath()) 'compare'
New-Item -ItemType Directory $folder, out -Force | Out-Null
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
# The same program twice shows how far apart two results are by chance alone.
Copy-Item old/target/release/file-explorer.exe old/target/release/again.exe
$programs = [ordered]@{
    main = 'old/target/release/file-explorer.exe'
    this = 'target/release/file-explorer.exe'
    'main again' = 'old/target/release/again.exe'
}
$names = @($programs.Keys)
$found = @{}
foreach ($turn in 0..12) {
    # Another one goes first each time, since the place in the row matters too.
    foreach ($place in 0..2) {
        $name = $names[($turn + $place) % 3]
        $file = "$PWD/out/turn.txt"
        $p = Start-Process $programs[$name] "--bench `"$file`" `"$folder`"" -PassThru
        if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$name did not finish" }
        # The first turn only warms up.
        if ($turn -eq 0) { continue }
        foreach ($line in Get-Content $file) {
            if ($line -match '^(start to first picture|reading the folder|\w+: drawing a frame|\w+: memory): ([\d.]+)') {
                $found["$($Matches[1])|$name"] += , [double]$Matches[2]
            }
        }
    }
}
function Middle($values) { ($values | Sort-Object)[[int][Math]::Floor($values.Count / 2)] }
$lines = foreach ($what in 'start to first picture', 'reading the folder', 'grid: drawing a frame', 'list: drawing a frame', 'grid: memory', 'list: memory') {
    "${what}: " + (($names | ForEach-Object { "$_ $(Middle $found["$what|$_"])" }) -join ', ')
}
foreach ($key in $found.Keys | Sort-Object) { "all of ${key}: $($found[$key] -join ' ')" }
$lines
"::notice title=Middle of 12 turns with 50000 files, in ms and MB::$($lines -join '%0A')"
Remove-Item $folder -Recurse -Force
Remove-Item out/turn.txt
