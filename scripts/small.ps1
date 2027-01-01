# How long copying, moving and deleting many small files takes, and which part of it is ours. Only for GitHub's machines: it turns
# the virus scanner of Windows on, and leaves files in the Recycle Bin.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub.' }
$env:FILE_EXPLORER_TEST_SMALL = 1
function Scanner { try { $s = Get-MpComputerStatus; "scanner: running $($s.AMServiceEnabled), looks at every file $($s.RealTimeProtectionEnabled)" } catch { "scanner: $_" } }
function Measure-Small($name) {
    "##### $name"
    Scanner
    cargo test --release --locked --bin comet small_files -- --ignored --nocapture 2>&1 | Tee-Object "small-$name.txt" | Where-Object { $_ -match '^==|round|panicked|processors|test result' }
    if ($LASTEXITCODE) { Get-Content "small-$name.txt" -Tail 30; throw "Measuring failed: $name" }
}
"drives: $((Get-PhysicalDisk | ForEach-Object { "$($_.FriendlyName) $($_.MediaType) $($_.BusType)" }) -join ', '); temporary files in $env:TEMP"
Measure-Small 'as-it-is'
try {
    Set-MpPreference -DisableRealtimeMonitoring $false
    Get-MpPreference | ForEach-Object { "left out by the scanner: $($_.ExclusionPath -join ', ') $($_.ExclusionProcess -join ', ')" }
    # The machine leaves out whole drives. On a usual PC nothing is.
    foreach ($path in (Get-MpPreference).ExclusionPath) { Remove-MpPreference -ExclusionPath $path }
    Start-Sleep 20
} catch { "The scanner could not be turned on: $_" }
Measure-Small 'with-scanner'
