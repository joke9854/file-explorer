# Tests everything that changes files: the module that does it, the window, dragging, or the right-click menu. All of it
# happens in new folders for temporary files, and on a small extra drive that is only a file itself.
param([ValidateSet('module', 'window', 'drag', 'menu')] $part)
$ErrorActionPreference = 'Stop'
$exe = 'target/debug/file-explorer.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-files-$PID"
New-Item -ItemType Directory $root, out -Force | Out-Null
# What was said so far is there even if this never ends.
Start-Transcript out/said.txt | Out-Null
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
# Should the program crash, this keeps what is needed to find out where.
$dumps = 'HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\file-explorer.exe'
New-Item $dumps -Force | Out-Null
Set-ItemProperty $dumps DumpFolder "$PWD\out" -Type ExpandString
Set-ItemProperty $dumps DumpType 1 -Type DWord
$wrong = [Collections.Generic.List[string]]::new()
try {
    Start-Sleep 2
    $env:FILE_EXPLORER_TEST_DRIVE = "${letter}:\"
    if ($part -eq 'module') {
        cargo test --locked --bin file-explorer -- --nocapture --test-threads=1 win::files 2>&1 | Tee-Object out/files-tests.txt
        if ($LASTEXITCODE) { $wrong.Add('the tests of the module that changes files') }
    } else {
        $probe = (git log -1 --format=%B | Out-String) -match '\[probe\]'
        . "$PSScriptRoot/files-$(if ($probe) { 'probe' } else { $part }).ps1"
    }
} finally {
    if (Test-Path out/*.dmp) { Copy-Item target/debug/file-explorer.exe, target/debug/file_explorer.pdb out }
    if ($form -and -not $form.HasExited) { $form.Kill() }
    if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    if ($attached) { Disk "select vdisk file=`"$disk`"", 'detach vdisk' }
    Remove-Item $root -Recurse -Force
}
if ($wrong) { throw "Wrong: $($wrong -join '; ')" }
