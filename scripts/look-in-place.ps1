# Only what the page "Windows" of the settings does, with catching Win+E: `try-in-place.ps1` by itself, which is a few minutes in place of the
# better part of an hour. Runs only when a commit message contains [look keys]. The usual tests run it as well.
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub' }
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = 'target/release/comet.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "in-place-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
$names = "$root/names"
New-Item -ItemType Directory "$root/settings", $names, out -Force | Out-Null
foreach ($n in 'one.txt', 'two.txt') { [IO.File]::WriteAllText("$names/$n", $n) }
. "$PSScriptRoot/window.ps1"
function Settings { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) }
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Start-Sleep 2
Stop-App 'so that there are settings'
. ./scripts/try-in-place.ps1
if ($wrongInPlace) { throw "Wrong: $($wrongInPlace -join '; ')" }
