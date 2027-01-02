# Shows whether our program keeps the folder busy from which it was started, and what Windows tells about who holds a folder.
# Only for GitHub's machines, with [look busy] in a commit message.
param([string]$Ask, [string]$To)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true' -and -not $Ask) { throw 'Only for the machines of GitHub.' }
Add-Type -Path "$PSScriptRoot/busy.cs"
function Tell($root) {
    foreach ($name in 'working', 'watched', 'open', 'open\a.txt', 'running', 'running\ping.exe', 'above', 'above\inside', 'nobody') {
        $path = "$root\$name"
        "$name | by the file: $([Busy]::ByFile($path)) | Restart Manager: $([Busy]::ByRestartManager($path))"
    }
    "working folders: $([Busy]::Working($root) -join ', ')"
}
if ($Ask) { try { Tell $Ask *> $To } catch { "$_" >> $To }; 'end' >> $To; return }

$root = Join-Path (Get-Item $env:TEMP).FullName "file-explorer-busy-$PID"
'working', 'watched', 'open', 'running', 'above\inside', 'nobody', 'many', 'ours', 'settings' | ForEach-Object { New-Item "$root\$_" -ItemType Directory | Out-Null }
$root = [IO.Path]::GetFullPath($root)
'a' > "$root\open\a.txt"
Copy-Item "$env:WINDIR\System32\PING.EXE" "$root\running\ping.exe"
$pwsh = (Get-Process -Id $PID).Path
$held = @(
    Start-Process cmd -ArgumentList '/k' -WorkingDirectory "$root\working" -PassThru
    Start-Process $pwsh -ArgumentList '-NoProfile', '-Command', "`"`$w = [IO.FileSystemWatcher]::new('$root\watched'); `$w.EnableRaisingEvents = `$true; Start-Sleep 3000`"" -WorkingDirectory C:\ -PassThru
    Start-Process $pwsh -ArgumentList '-NoProfile', '-Command', "`"`$f = [IO.File]::Open('$root\open\a.txt', 'Open', 'ReadWrite', 'None'); Start-Sleep 3000`"" -WorkingDirectory C:\ -PassThru
    Start-Process "$root\running\ping.exe" -ArgumentList '-n', 3000, 'localhost' -WorkingDirectory C:\ -PassThru
    Start-Process cmd -ArgumentList '/k' -WorkingDirectory "$root\above\inside" -PassThru
)
Start-Sleep 5
'##### Asked as an administrator'
Tell $root
'##### Asked with the rights of a usual person'
$to = "$root\usual.txt"
runas /trustlevel:0x20000 "`"$pwsh`" -NoProfile -File `"$PSCommandPath`" -Ask `"$root`" -To `"$to`""
foreach ($i in 1..60) { Start-Sleep 1; if ((Test-Path $to) -and (Get-Content $to -Tail 1) -eq 'end') { break } }
if (Test-Path $to) { Get-Content $to } else { 'no answer' }
'##### What can be done with each folder'
foreach ($name in 'working', 'watched', 'open', 'running', 'above', 'nobody') {
    $can = try { Rename-Item "$root\$name" "$name 2"; Rename-Item "$root\$name 2" $name; 'renamed' } catch { "$_" }
    "$name | $can"
}
'##### How long it takes'
foreach ($i in 1..5000) { [IO.File]::WriteAllText("$root\many\$i.txt", 'x') }
$many = [IO.Directory]::GetFiles("$root\many")
foreach ($i in 1..3) { [Busy]::Many($many) }
foreach ($some in 1, 100, 1000, 5000) {
    $since = [Diagnostics.Stopwatch]::StartNew()
    $said = [Busy]::ByRestartManager($many[0..($some - 1)])
    "Restart Manager, $some files: $($since.ElapsedMilliseconds) ms, $said"
}
$since = [Diagnostics.Stopwatch]::StartNew(); [Busy]::Working($root) | Out-Null; "all working folders: $($since.ElapsedMilliseconds) ms"

'##### Our program, started from a folder'
$program = Get-Item target/debug/comet.exe
foreach ($kind in 'window', 'waiting') {
    $more = if ($kind -eq 'waiting') { @('--wait') } else { @() }
    $app = Start-Process $program -ArgumentList ($more + '--settings', "`"$root\settings\$kind.txt`"") -WorkingDirectory "$root\ours" -PassThru
    Start-Sleep 6
    "$kind | by the file: $([Busy]::ByFile("$root\ours")) | working: $([Busy]::Working("$root\ours") -join ', ')"
    $can = try { Rename-Item "$root\ours" 'ours 2'; Rename-Item "$root\ours 2" 'ours'; 'renamed' } catch { "$_" }
    "$kind | the folder it was started from: $can"
    Get-Process comet -ErrorAction Ignore | Stop-Process -Force
    Start-Sleep 2
}
$held | Stop-Process -Force -ErrorAction Ignore
