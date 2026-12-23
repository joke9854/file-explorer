# What the scripts that try the program share: keys, mouse, pictures and checks. The script that
# loads this sets $exe, the program, and $root, its own folder for everything it makes.
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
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
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);' -ReferencedAssemblies System.Drawing.Primitives, System.Drawing

Add-Type -Namespace Native -Name Screen -MemberDefinition '
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
[DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint what, int number, IntPtr nothing, uint how);
[DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr window);'

# Should a step hang, this tells whether the program or this script is to blame, and ends it.
$pulse = [hashtable]::Synchronized(@{ at = [DateTime]::UtcNow; step = 'start'; out = "$PWD/out" })
Start-ThreadJob -StreamingHost $Host -ArgumentList $pulse {
    param($pulse)
    while (([DateTime]::UtcNow - $pulse.at).TotalSeconds -lt 90) { Start-Sleep 1 }
    Write-Host "Wrong: hung after '$($pulse.step)'"
    foreach ($p in Get-Process file-explorer -ErrorAction Ignore) {
        $threads = $p.Threads | ForEach-Object { "$($_.Id):$($_.ThreadState)/$(if ($_.ThreadState -eq 'Wait') { $_.WaitReason })/$([int]$_.TotalProcessorTime.TotalMilliseconds)ms" }
        Write-Host "Wrong: program answers: $($p.Responding), used $([int]$p.TotalProcessorTime.TotalMilliseconds) ms, threads $($threads -join ' ')"
    }
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$($pulse.out)/hung.png")
    [Environment]::Exit(1)
} | Out-Null
function Send($keys) { $pulse.at = [DateTime]::UtcNow; $pulse.step = $keys; [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 400 }
function Point($x, $y) {
    $p = [Drawing.Point]::new($x, $y)
    [Native.Mouse]::ClientToScreen($app.MainWindowHandle, [ref]$p) | Out-Null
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
function Expect($title, $what) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    foreach ($i in 1..30) {
        $app.Refresh()
        if ($app.HasExited) { throw "It closed by itself during: $what" }
        if ($app.MainWindowTitle -eq $title) { "ok: $what"; return }
        Start-Sleep -Milliseconds 100
    }
    Shot 'failed'
    throw "$what`: expected to be in '$title' but it is in '$($app.MainWindowTitle)'"
}

$settings = "$root/settings/settings.txt"
$usual = Test-Path "$env:LOCALAPPDATA/file-explorer"
function Start-App($more) {
    $script:app = Start-Process $exe "--settings `"$settings`" $more" -PassThru
    foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    Start-Sleep 1
}
function Stop-App($what) {
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(5000)) { $app.Kill(); throw "It did not close: $what" }
    if ($app.ExitCode -ne 0) { throw "It ended with code $($app.ExitCode): $what" }
}
function GoTo($path, $title) {
    Set-Clipboard $path
    Send '^l'
    Send '^v'
    Send '{ENTER}'
    Expect $title "go to $title"
}
