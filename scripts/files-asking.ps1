# Only to learn something: once in about 100 times Esc did not close our question before deleting for good, although "Cancel" had the
# keys, and a second Esc did not either. This asks it many times, and lets go of Ctrl sooner or later after Ctrl+Z. First without what
# should help, then with it.
. "$PSScriptRoot/files-shared.ps1"
Add-Type -Namespace Native -Name Question -MemberDefinition '
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();
[DllImport("user32.dll")] public static extern short GetAsyncKeyState(int key);
[StructLayout(LayoutKind.Sequential)] public struct Info { public int size, flags; public IntPtr active, focus, capture, menu, move, caret; public int left, top, right, bottom; }
[DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref Info info);
[DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);
[DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr window, System.Text.StringBuilder text, int most);
[DllImport("user32.dll")] public static extern bool PostMessageW(IntPtr window, uint message, IntPtr w, IntPtr l);
[DllImport("user32.dll")] static extern short GetKeyState(int key);
[DllImport("user32.dll")] static extern bool AttachThreadInput(uint mine, uint other, bool on);
[DllImport("kernel32.dll")] static extern uint GetCurrentThreadId();
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, IntPtr more);
public static string Down(IntPtr window) {
    uint process; uint thread = GetWindowThreadProcessId(window, out process), mine = GetCurrentThreadId();
    GetKeyState(0);
    bool ok = AttachThreadInput(mine, thread, true);
    string found = ok + ":";
    for (int key = 1; key < 255; key++) if (GetKeyState(key) < 0) found += " " + key.ToString("x");
    if (ok) AttachThreadInput(mine, thread, false);
    return found;
}
static string Kind(IntPtr window) { var s = new System.Text.StringBuilder(100); GetClassNameW(window, s, 100); return window + " " + s; }
public static string Keys(IntPtr window) {
    uint process; uint thread = GetWindowThreadProcessId(window, out process);
    var i = new Info(); i.size = Marshal.SizeOf(i); bool ok = GetGUIThreadInfo(thread, ref i);
    return ok + " thread " + thread.ToString("x") + " flags " + i.flags + " active " + Kind(i.active) + ", focus " + Kind(i.focus) + ", capture " + Kind(i.capture) + ", menu " + Kind(i.menu) + ", window " + Kind(window);
}'
function Question { $w = [Native.Question]::FindWindowW('#32770', 'Delete permanently'); if ($w -ne 0 -and [Native.Question]::IsWindowVisible($w)) { $w } else { 0 } }
$settings = "$root\settings.txt"
$stick = "$root\stick"
$server = "\\localhost\$($stick[0])`$$($stick.Substring(2))"
New-Item -ItemType Directory $stick, "$root\source" | Out-Null
foreach ($n in 'one', 'two') { "source $n" | Set-Content "$root\source\$n.txt" }
$env:FILE_EXPLORER_TEST_STUCK_KEYS = 1
Start-Sized "`"$server`""
$files = [Windows.Forms.DataObject]::new()
$files.SetFileDropList([Collections.Specialized.StringCollection]@("$root\source\one.txt", "$root\source\two.txt"))
[Windows.Forms.Clipboard]::SetDataObject($files, $true)
In $stick
Send '^v'
Until { (Test-Path "$stick\one.txt") -and (Test-Path "$stick\two.txt") } 'copied to a place without a Recycle Bin'
Start-Sleep 1
$copied = Look $stick
$ways = 'without help', 'with help'
$stayed = @{}
$asked = @{}
$times = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
$way = $ways[0]
while ($clock.Elapsed.TotalMinutes -lt 8.4) {
    if ($way -eq $ways[0] -and $clock.Elapsed.TotalMinutes -gt 4.2) {
        # Files of a copy can only be taken away again by the window that made it.
        Stop-App 'half way'
        Remove-Item env:FILE_EXPLORER_TEST_STUCK_KEYS
        Remove-Item "$stick\one.txt", "$stick\two.txt"
        Start-Sized "`"$server`""
        [Windows.Forms.Clipboard]::SetDataObject($files, $true)
        In $stick
        Send '^v'
        Until { (Test-Path "$stick\one.txt") -and (Test-Path "$stick\two.txt") } 'copied once more'
        Start-Sleep 1
        $copied = Look $stick
        $way = $ways[1]
        $times = 0
    }
    $after = ($times * 10) % 400
    $times++
    $asked[$way] = $times
    $pulse.at = [DateTime]::UtcNow
    [Native.Question]::keybd_event(0x11, 0, 0, 0)
    [Native.Question]::keybd_event(0x5A, 0, 0, 0)
    [Native.Question]::keybd_event(0x5A, 0, 2, 0)
    Start-Sleep -Milliseconds $after
    [Native.Question]::keybd_event(0x11, 0, 2, 0)
    foreach ($i in 1..50) { if ((Question) -ne 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -eq 0) { throw 'no question came' }
    Start-Sleep -Milliseconds 500
    $front = [Native.Question]::GetForegroundWindow() -eq (Question)
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    foreach ($i in 1..20) { if ((Question) -eq 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -ne 0) {
        $stayed[$way]++
        $down = @(1..254 | Where-Object { [Native.Question]::GetAsyncKeyState($_) -lt 0 })
        "stayed at time ${times}, ${way}, Ctrl let go after $after ms, in front: $front, keys that are down: $down"
        [Native.Question]::Keys((Question))
        "keys that are down for its thread: $([Native.Question]::Down((Question)))"
        # Shift, Alt and Ctrl once more, so that letting them go is noticed. The one that helps is the one that was stuck.
        foreach ($key in 0x10, 0x12, 0x11) {
            if ((Question) -eq 0) { break }
            [Native.Question]::keybd_event($key, 0, 0, 0)
            [Native.Question]::keybd_event($key, 0, 2, 0)
            Start-Sleep -Milliseconds 200
            $down = [Native.Question]::Down((Question))
            [Windows.Forms.SendKeys]::SendWait('{ESC}')
            Start-Sleep -Milliseconds 700
            "after key ${key}: down then: $down, Esc closes it: $((Question) -eq 0)"
        }
        if ((Question) -ne 0) { [Native.Question]::PostMessageW((Question), 0x10, 0, 0) | Out-Null; Start-Sleep 1; "after closing it another way: closed $((Question) -eq 0)" }
    }
    Start-Sleep -Milliseconds 300
}
foreach ($way in $ways) { "::notice title=Esc::${way}: stayed $([int]$stayed[$way]) of $($asked[$way]) times" }
Check ((Look $stick) -eq $copied) 'nothing was deleted'
Stop-App 'after asking many times'
