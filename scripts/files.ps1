# Tests everything that changes files: first the module that does it, then the window. All of it
# happens in new folders for temporary files, and on a small extra drive that is only a file itself.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-files-$PID"
New-Item -ItemType Directory $root, out -Force | Out-Null
$disk = "$root\small.vhd"
$letter = 'V'
if (Test-Path "${letter}:\") { throw "There is a drive $letter already" }
function DiskPart($lines) {
    $lines | Set-Content "$root\disk.txt"
    $said = diskpart /s "$root\disk.txt"
    if ($LASTEXITCODE) { throw "The small drive: $said" }
}
DiskPart "create vdisk file=`"$disk`" maximum=100 type=expandable", 'attach vdisk', 'create partition primary',
    'format fs=ntfs quick label=small', "assign letter=$letter"
try {
    Start-Sleep 2
    $env:FILE_EXPLORER_TEST_DRIVE = "${letter}:\"
    cargo test --locked --bin file-explorer -- --nocapture --test-threads=1 win::files 2>&1 | Tee-Object out/files-tests.txt
    if ($LASTEXITCODE) { throw 'The tests of the module that changes files failed' }
} finally {
    DiskPart "select vdisk file=`"$disk`"", 'detach vdisk'
    Remove-Item $root -Recurse -Force
}
