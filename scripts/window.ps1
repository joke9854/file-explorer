# What the scripts that try the program share: keys, mouse, pictures and checks. The script that
# loads this sets $exe, the program, and $root, its own folder for everything it makes.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
# The checks know the colours of the dark look. One test takes this away and lets it follow Windows.
$env:FILE_EXPLORER_LOOK = 'dark'
Add-Type -Namespace Native -Name Mouse -MemberDefinition '
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window, int x, int y, int w, int h, bool draw);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern int GetWindowTextW(IntPtr window, System.Text.StringBuilder text, int most);
[DllImport("user32.dll")] public static extern bool IsWindowEnabled(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);' -ReferencedAssemblies System.Drawing.Primitives, System.Drawing

Add-Type -Namespace Native -Name Screen -MemberDefinition '
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
[DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint what, int number, IntPtr nothing, uint how);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);'

# Some of these machines have the animations of Windows turned off, which people usually have on.
[Native.Screen]::SystemParametersInfoW(0x1043, 0, [IntPtr]1, 3) | Out-Null

# Should a step hang, this tells whether the program or this script is to blame, and ends it.
$pulse = [hashtable]::Synchronized(@{ at = [DateTime]::UtcNow; step = 'start'; out = "$PWD/out" })
Start-ThreadJob -StreamingHost $Host -ArgumentList $pulse {
    param($pulse)
    while (([DateTime]::UtcNow - $pulse.at).TotalSeconds -lt 90) { Start-Sleep 1 }
    Write-Host "Wrong: hung after '$($pulse.step)'"
    foreach ($p in Get-Process comet -ErrorAction Ignore) {
        $threads = $p.Threads | ForEach-Object { "$($_.Id):$($_.ThreadState)/$(if ($_.ThreadState -eq 'Wait') { $_.WaitReason })/$([int]$_.TotalProcessorTime.TotalMilliseconds)ms" }
        Write-Host "Wrong: program answers: $($p.Responding), used $([int]$p.TotalProcessorTime.TotalMilliseconds) ms, threads $($threads -join ' ')"
    }
    $look = "${env:ProgramFiles(x86)}\Windows Kits\10\Debuggers\x64\cdb.exe"
    if (Test-Path $look) { foreach ($p in Get-Process comet -ErrorAction Ignore) { & $look -pv -p $p.Id -c '~*k 30; q' | Select-Object -Last 200 | Write-Host } }
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$($pulse.out)/hung.png")
    # Whatever is left would keep this from ending.
    Get-Process comet -ErrorAction Ignore | Stop-Process -Force
    if ($pulse.partner) { Stop-Process -Id $pulse.partner -Force }
    [Environment]::Exit(1)
} | Out-Null
function Send($keys) { $pulse.at = [DateTime]::UtcNow; $pulse.step = $keys; [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 400 }
function Point($x, $y) {
    $p = [Drawing.Point]::new($x, $y)
    [Native.Mouse]::ClientToScreen((Window), [ref]$p) | Out-Null
    [Native.Mouse]::SetCursorPos($p.X, $p.Y) | Out-Null
    Start-Sleep -Milliseconds 50
}
function Button($flag) { [Native.Mouse]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero) }
function Click($x, $y) { Point $x $y; Button 2; Button 4; Start-Sleep -Milliseconds 400 }
function MiddleClick($x, $y) { Point $x $y; Button 0x20; Button 0x40; Start-Sleep -Milliseconds 400 }
function Drag($x, $y, $to) { Point $x $y; Button 2; foreach ($p in $to) { Point $p[0] $p[1] }; Button 4; Start-Sleep -Milliseconds 400 }
# The third and fourth number are the right and lower edge.
function Place { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetWindowRect($app.MainWindowHandle, [ref]$r) | Out-Null; "$($r.X) $($r.Y) $($r.Width) $($r.Height)" }
function Height { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetClientRect($app.MainWindowHandle, [ref]$r) | Out-Null; $r.Height }
function Width { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetClientRect($app.MainWindowHandle, [ref]$r) | Out-Null; $r.Width }
function Check($good, $what) {
    if (-not $good) {
        Shot "failed$($wrong.Count)"
        if ($null -eq $wrong) { throw "Wrong: $what" }
        # The rest can still tell something, and one run takes long.
        $wrong.Add($what)
        "Wrong: $what"
        return
    }
    "ok: $what"
}
function Shot($name) {
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$PWD/out/$name.png")
}
# The title of the window that was there first. The windows in which Windows shows how far it is with
# copying belong to the program too.
$windows = @{}
function Window { $windows[$app.Id] }
function Title {
    $text = [Text.StringBuilder]::new(300)
    [Native.Mouse]::GetWindowTextW((Window), $text, 300) | Out-Null
    # Every window ends with the name of the program, which is left out here.
    if ("$text" -notlike '* - Comet') { return "without the name of the program: $text" }
    "$text".Substring(0, $text.Length - 8)
}
function Expect($title, $what) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    foreach ($i in 1..30) {
        $app.Refresh()
        if ($app.HasExited) { throw "It closed by itself during: $what" }
        if ((Title) -eq $title) { "ok: $what"; return }
        Start-Sleep -Milliseconds 100
    }
    Shot 'failed'
    throw "$what`: expected to be in '$title' but it is in '$(Title)'"
}

$settings = "$root/settings/settings.txt"
$usual = (Test-Path "$env:LOCALAPPDATA/Comet") -or (Test-Path "$env:LOCALAPPDATA/file-explorer")
function Start-App($more) {
    $script:app = Start-Process $exe "--settings `"$settings`" $more" -PassThru
    foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    $windows[$app.Id] = $app.MainWindowHandle
    Start-Sleep 1
}
# What a program that does not end is waiting for.
function Stuck {
    $app.Refresh()
    "Its window is $(if ([Native.Mouse]::IsWindowVisible((Window))) { 'still there' } else { 'gone' }), and it has $($app.Threads.Count) threads:"
    $app.Threads | ForEach-Object { "  $($_.Id) $($_.ThreadState) $(try { $_.WaitReason } catch { }), $([int]$_.TotalProcessorTime.TotalMilliseconds) ms of work" }
    $look = "${env:ProgramFiles(x86)}\Windows Kits\10\Debuggers\x64\cdb.exe"
    if (Test-Path $look) { & $look -pv -p $app.Id -c '~*k 30; q' | Select-Object -Last 400 }
}
function Close { [Native.Mouse]::PostMessageW((Window), 0x10, 0, 0) | Out-Null }
function Stop-App($what) {
    Close
    # Twice the program had ended itself after counting in C:\Windows, its window was gone, and Windows still waited for a disk access
    # of its last thread. Nobody sees that, but how long it takes is told. As long as there is a window, it counts as before.
    if (-not $app.WaitForExit(5000)) {
        $gone = -not [Native.Mouse]::IsWindowVisible($windows[$app.Id])
        $threads = @(try { $app.Refresh(); $app.Threads } catch { }).Count
        $since = [Diagnostics.Stopwatch]::StartNew()
        if ($gone -and $threads -le 1 -and $app.WaitForExit(60000)) {
            "::warning::After its window was closed, the process took $([int](5 + $since.Elapsed.TotalSeconds)) seconds to end: $what"
        }
    }
    if (-not $app.HasExited) { Shot 'stuck'; Stuck | Out-Host; $app.Kill(); throw "It did not close: $what" }
    if ($app.ExitCode -ne 0) {
        # Windows writes down where it crashed.
        Start-Sleep 3
        Get-WinEvent -FilterHashtable @{ LogName = 'Application'; ProviderName = 'Application Error' } -MaxEvents 1 -ErrorAction Ignore | ForEach-Object { $_.Message }
        throw "It ended with code $($app.ExitCode): $what"
    }
}
function GoTo($path, $title) {
    Set-Clipboard $path
    Send '^l'
    Send '^v'
    Send '{ENTER}'
    Expect $title "go to $title"
}
