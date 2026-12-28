# Once the window did not end within five seconds after it was closed while the folders inside of C:\Windows were being counted.
# This does the same again and again and tells how long it takes. Runs only when a commit message contains [look close].
$ErrorActionPreference = 'Stop'
$env:CARGO_PROFILE_RELEASE_STRIP = 'false'
$env:CARGO_PROFILE_RELEASE_DEBUG = '1'
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$env:_NT_SYMBOL_PATH = "srv*$env:TEMP\symbols*https://msdl.microsoft.com/download/symbols;$PWD\target\release"
$exe = (Resolve-Path target/release/comet.exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "closing-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/views/one/deep", "$root/settings", out -Force | Out-Null
. "$PSScriptRoot/window.ps1"
function List { Click ((Width) - 138) ((Height) - 16) }
# Exactly what was done then. Without the first half, and without counting, 40 of 40 ended within 80 ms.
foreach ($i in 1..25) {
    Remove-Item $settings -ErrorAction Ignore
    Start-App "`"$root\views`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    List
    List
    Start-Sleep -Milliseconds 600
    Send '{ENTER}'
    Start-Sleep -Milliseconds 400
    Click ((Width) - 60) ((Height) - 65)
    Send '{HOME}'
    Send '{ENTER}'
    GoTo $env:SystemRoot 'Windows' | Out-Null
    List
    List
    Start-Sleep -Milliseconds 600
    Send '{ESC}'
    $began = [Diagnostics.Stopwatch]::StartNew()
    Close
    if (-not $app.WaitForExit(2000)) { "${i}: slow"; Stuck }
    if (-not $app.WaitForExit(60000)) { $app.Kill(); 'It never ended' }
    "${i}: ended after $($began.ElapsedMilliseconds) ms"
}
