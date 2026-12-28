# Measures compressing: this version and an older one in turns, with 7-Zip by hand beside them.
$ErrorActionPreference = 'Stop'
$old = 'fa17f2e31b9bb9636689d14cc453764726f782d4'
git fetch --depth 1 origin $old
$there = Join-Path ([IO.Path]::GetTempPath()) 'comet-old'
git worktree add --detach $there $old
if ($LASTEXITCODE) { throw 'The older version is not there' }
New-Item -ItemType Directory $there/src/win/archiver/tests -Force | Out-Null
Copy-Item src/win/archiver/tests/packing.rs $there/src/win/archiver/tests/
Add-Content $there/src/win/archiver/tests.rs "`nmod packing;"
$lines = foreach ($who in 'now', '0.8.6', 'now', '0.8.6') {
    $env:PACKING = $who
    Push-Location $(if ($who -eq 'now') { '.' } else { $there })
    $said = cargo test --release --locked how_long_packing_takes -- --ignored --nocapture
    $good = $LASTEXITCODE -eq 0
    Pop-Location
    if (-not $good) { $said; throw "Measuring $who failed" }
    @($said) -match 'PACKING\|' -replace '^.*PACKING\|'
}
if (-not $lines) { throw 'Nothing was measured' }
$report = $lines | ConvertFrom-Csv -Delimiter '|' -Header what, who, took, size | Group-Object what, who | ForEach-Object {
    $all = @($_.Group.took | ForEach-Object { [double]::Parse($_, [Globalization.CultureInfo]::InvariantCulture) } | Sort-Object)
    $middle = ($all[[Math]::Floor(($all.Count - 1) / 2)] + $all[[Math]::Floor($all.Count / 2)]) / 2
    "$($_.Group[0].what): $($_.Group[0].who): {0:0.0} s ({1:0.0} to {2:0.0}), $($_.Group[0].size) MB" -f $middle, $all[0], $all[-1]
}
$report
"::notice title=Compressing::$($report -join '%0A')"
