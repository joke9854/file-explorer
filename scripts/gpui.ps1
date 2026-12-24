# Measures the GPUI window against the explorer, taking turns on the same machine. Both get the same
# folder with 50,000 names and the same size on the inside.
$ErrorActionPreference = 'Stop'
$root = Join-Path ([IO.Path]::GetTempPath()) 'gpui-compare'
$folder = "$root/names"
New-Item -ItemType Directory $folder, out -Force | Out-Null
$ours = "$PWD/ours/file-explorer.exe"
$theirs = "$PWD/theirs/gpui-test.exe"
$exe = $ours
. ./scripts/window.ps1
[Native.Screen]::SetThreadDpiAwarenessContext(-4) | Out-Null
1..50000 | ForEach-Object { [IO.File]::Create("$folder/file number $_ with a fairly long name.txt").Dispose() }
"file-explorer settings 1`nwindow 12 12 1000 660 96 normal`n" | Set-Content "$root/ours.txt" -NoNewline

function Open($program, $more) {
    $script:app = Start-Process $program $more -PassThru
    foreach ($i in 1..100) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    $windows[$app.Id] = $app.MainWindowHandle
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "$program $more"
}
# What Windows says about a program that rests.
function Look($name) {
    Start-Sleep 6
    $app.Refresh()
    $used = $app.TotalProcessorTime.TotalMilliseconds
    Start-Sleep 5
    $app.Refresh()
    $used = $app.TotalProcessorTime.TotalMilliseconds - $used
    $about = Get-CimInstance Win32_PerfRawData_PerfProc_Process -Filter "IDProcess=$($app.Id)"
    "{0}: memory {1:N1} MB, set aside {2:N1} MB, {3} threads, {4} handles, processor {5:N0} ms in 5 s of rest, inside {6} x {7}" -f $name,
        ($about.WorkingSetPrivate / 1MB), ($app.PrivateMemorySize64 / 1MB), $app.Threads.Count, $app.HandleCount, $used, (Width), (Height)
}
function End { Close; if (-not $app.WaitForExit(5000)) { 'It had to be stopped'; $app.Kill() } }

# The same size on the inside.
Open $ours "--settings `"$root/ours.txt`" `"$folder`""
$w = Width; $h = Height
End
Open $theirs "--plain --size 1000 660 `"$folder`""
$size = "--size $(1000 + $w - (Width)) $(660 + $h - (Height))"
End
"ours is $w x $h on the inside; GPUI gets $size"

$looks = foreach ($what in @(
        @('ours, 50000 files', $ours, "--settings `"$root/ours.txt`" `"$folder`""),
        @('GPUI, 50000 files', $theirs, "--plain $size `"$folder`""),
        @('ours, home page', $ours, "--settings `"$root/ours.txt`""),
        @('GPUI, no files', $theirs, "--plain --empty $size"),
        @('GPUI, made-up names', $theirs, $size))) {
    Open $what[1] $what[2]
    Look $what[0]
    Shot ($what[0] -replace '[ ,]+', '-')
    End
}
$looks
"program: ours {0:N1} MB, GPUI {1:N1} MB" -f ((Get-Item $ours).Length / 1MB), ((Get-Item $theirs).Length / 1MB)

$scenes = [ordered]@{
    'ours|50000 files' = @($ours, "--settings `"$root/ours.txt`" `"$folder`"")
    'GPUI|50000 files' = @($theirs, "$size `"$folder`"")
    'ours|nothing in it' = @($ours, "--settings `"$root/ours.txt`"")
    'GPUI|nothing in it' = @($theirs, "--empty $size")
}
$found = [ordered]@{}
foreach ($turn in 0..8) {
    $names = @($scenes.Keys)
    if ($turn % 2) { [Array]::Reverse($names) }
    foreach ($name in $names) {
        $pulse.at = [DateTime]::UtcNow; $pulse.step = "$turn $name"
        $file = "$PWD/out/turn.txt"
        $p = Start-Process $scenes[$name][0] "--bench `"$file`" $($scenes[$name][1])" -PassThru
        if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "$name did not finish" }
        if ($turn -eq 0) { "--- $name"; Get-Content $file; continue }
        $who, $scene = $name -split '\|'
        foreach ($line in Get-Content $file) {
            if ($line -match '^(start to first picture|ready to show it|grid: [\w ]+): ([\d.]+)') {
                $found["$scene|$($Matches[1])|$who"] += , [double]$Matches[2]
            }
            if ($line -match '^(grid: [\w ]+): .*, ([\d.]+) ms at 99%') {
                $found["$scene|$($Matches[1]) (99%)|$who"] += , [double]$Matches[2]
            }
        }
    }
}
$lines = foreach ($key in $found.Keys | Sort-Object) {
    $all = $found[$key] | Sort-Object
    "${key}: middle $($all[[int][Math]::Floor($all.Count / 2)]), from $($all[0]) to $($all[-1])"
}
$lines
@($looks) + $lines | Set-Content out/gpui.txt
"::notice title=GPUI and ours::$((@($looks) + $lines) -join '%0A')"
Remove-Item $root -Recurse -Force
