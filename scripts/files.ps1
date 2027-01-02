# Tests everything that changes files: the module that does it, the window, dragging, the right-click menu, archives, who keeps a folder busy, the rows of our menu, or installing. All of it but the last
# happens in new folders for temporary files, and on a small extra drive that is only a file itself.
param([ValidateSet('module', 'window', 'drag', 'menu', 'archives', 'busy', 'rows', 'system', 'dark')] $part)
$ErrorActionPreference = 'Stop'
$exe = 'target/debug/comet.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-files-$PID"
New-Item -ItemType Directory $root, out -Force | Out-Null
# What was said so far is there even if this never ends.
Start-Transcript "out/said-$part.txt" | Out-Null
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
$dumps = 'HKLM:\SOFTWARE\Microsoft\Windows\Windows Error Reporting\LocalDumps\comet.exe'
New-Item $dumps -Force | Out-Null
Set-ItemProperty $dumps DumpFolder "$PWD\out" -Type ExpandString
Set-ItemProperty $dumps DumpType 1 -Type DWord
$wrong = [Collections.Generic.List[string]]::new()
try {
    Start-Sleep 2
    $env:FILE_EXPLORER_TEST_DRIVE = "${letter}:\"
    if ($part -eq 'module') {
        cargo test --locked --bin comet -- --nocapture --test-threads=1 win::files 2>&1 | Tee-Object out/files-tests.txt
        if ($LASTEXITCODE) { $wrong.Add('the tests of the module that changes files') }
        # Archives have times without saying where, and this machine is in the one place where that never shows.
        $zone = tzutil /g
        try {
            Set-TimeZone 'W. Europe Standard Time'
            cargo test --locked --bin comet -- --nocapture --test-threads=1 win::archiver 2>&1 | Tee-Object out/archives-tests.txt
            if ($LASTEXITCODE) { $wrong.Add('the tests of the process for archives') }
        } finally { tzutil /s $zone }
    } else {
        . "$PSScriptRoot/files-$part.ps1"
    }
} finally {
    if (Test-Path out/*.dmp) { Copy-Item target/debug/comet.exe, target/debug/comet.pdb out }
    if ($form -and -not $form.HasExited) { $form.Kill() }
    if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    if ($attached) { Disk "select vdisk file=`"$disk`"", 'detach vdisk' }
    Remove-Item $root -Recurse -Force
}
if ($wrong) { throw "Wrong: $($wrong -join '; ')" }
