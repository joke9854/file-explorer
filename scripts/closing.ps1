# At times the process takes seconds to end after its window was closed while the folders inside of C:\Windows were being counted.
# This does the same again and again, each time as if the PC had just started, and tells which thread Windows waits for and what
# that one does. Runs only when a commit message contains [look close].
$ErrorActionPreference = 'Stop'
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = (Resolve-Path target/release/comet.exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "closing-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/views/one/deep", "$root/settings", "$root/many", out -Force | Out-Null
. "$PSScriptRoot/window.ps1"
Add-Type -Path "$PSScriptRoot/closing.cs"
"calls: list $([Cold]::Number('NtQueryDirectoryFile')) and $([Cold]::Number('NtQueryDirectoryFileEx')), open $([Cold]::Number('NtOpenFile')) and $([Cold]::Number('NtCreateFile')), close $([Cold]::Number('NtClose')), read $([Cold]::Number('NtReadFile')), device $([Cold]::Number('NtDeviceIoControlFile')), attributes $([Cold]::Number('NtQueryFullAttributesFile')), end $([Cold]::Number('NtTerminateProcess'))"
function List { Click ((Width) - 172) ((Height) - 16) }
$clock = [Diagnostics.Stopwatch]::StartNew()
foreach ($i in 1..14) {
    # Without counting in the last ones: only going there.
    $counting = $i -le 10
    Remove-Item $settings -ErrorAction Ignore
    Start-App "`"$root\views`""
    [Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
    $forgot = [Cold]::Forget()
    GoTo $env:SystemRoot 'Windows' | Out-Null
    $asked = Get-Date
    if ($counting) { List; List }
    Start-Sleep -Milliseconds 600
    Send '{ESC}'
    $app.Refresh()
    $open = @($app.Threads | ForEach-Object { try { "$($_.Id) from $([int]($_.StartTime - $asked).TotalMilliseconds) ms, $([Cold]::LastCall($_.Id))" } catch { } })
    $began = [Diagnostics.Stopwatch]::StartNew()
    $closed = Get-Date
    Close
    $said = $false
    while (-not $app.WaitForExit(400)) {
        if ($began.Elapsed.TotalSeconds -gt 90) { $app.Kill(); 'It never ended'; break }
        if ($said -and $began.ElapsedMilliseconds % 2000 -gt 450) { continue }
        if (-not $said) { "before closing:"; $open | ForEach-Object { "    $_" } }
        $said = $true
        $app.Refresh()
        try { $app.Threads | ForEach-Object { "  after $($began.ElapsedMilliseconds) ms: thread $($_.Id), $($_.ThreadState) $(try { $_.WaitReason } catch { }), $([Cold]::LastCall($_.Id))" } } catch { "  $_" }
    }
    "${i}: counting $counting, forgot $forgot, closed $([int]($closed - $asked).TotalMilliseconds) ms after asking, ended after $($began.ElapsedMilliseconds) ms"
}
# The same reading without Comet.
foreach ($i in 1..3) {
    [Cold]::Forget() | Out-Null
    "reading C:\Windows, $i"
    # Or the watch in window.ps1 takes this for a program that hangs.
    $pulse.at = [DateTime]::UtcNow.AddMinutes(2)
    [Cold]::Walk($env:SystemRoot, 40, 300) | Select-Object -Last 40 | ForEach-Object { "  $_" }
}
# How much memory the compact space costs in the list, after the grid.
foreach ($n in 1..4600) { [IO.File]::WriteAllText("$root/many/Holiday in the mountains $n.txt", '') }
foreach ($turn in 1..2) {
    foreach ($space in 'wide', 'compact') {
        $pulse.at = [DateTime]::UtcNow
        "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace $space`n" | Set-Content "$root/$space.txt" -NoNewline
        $p = Start-Process $exe "--bench `"$root/$space.out`" --settings `"$root/$space.txt`" `"$root/many`"" -PassThru
        $p.WaitForExit(120000) | Out-Null
        "space $space`: $((Get-Content "$root/$space.out") -match 'memory' -join ', ')"
    }
}
