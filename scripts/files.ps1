# Tests everything that changes files: the module that does it, or the window. All of it
# happens in new folders for temporary files, and on a small extra drive that is only a file itself.
param([ValidateSet('module', 'window')] $part)
$ErrorActionPreference = 'Stop'
$exe = 'target/debug/file-explorer.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-files-$PID"
New-Item -ItemType Directory $root, out -Force | Out-Null
$root = (Get-Item $root).FullName
$disk = "$root\small.vhd"
$letter = 'V'
if (Test-Path "${letter}:\") { throw "There is a drive $letter already" }
function Disk($lines) {
    $lines | Set-Content "$root\disk.txt"
    $said = diskpart /s "$root\disk.txt"
    if ($LASTEXITCODE) { throw "The small drive: $said" }
}
$attached = $false
Disk "create vdisk file=`"$disk`" maximum=100 type=expandable", 'attach vdisk', 'create partition primary',
    'format fs=ntfs quick label=small', "assign letter=$letter"
$attached = $true
$wrong = [Collections.Generic.List[string]]::new()
try {
    Start-Sleep 2
    $env:FILE_EXPLORER_TEST_DRIVE = "${letter}:\"
    if ($part -eq 'module') {
        cargo test --locked --bin file-explorer -- --nocapture --test-threads=1 win::files 2>&1 | Tee-Object out/files-tests.txt
        if ($LASTEXITCODE) { $wrong.Add('the tests of the module that changes files') }
    } else {
        . "$PSScriptRoot/files-window.ps1"
    }
} finally {
    if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    if ($attached) { Disk "select vdisk file=`"$disk`"", 'detach vdisk' }
    Remove-Item $root -Recurse -Force
}
if ($wrong) { throw "Wrong: $($wrong -join '; ')" }
