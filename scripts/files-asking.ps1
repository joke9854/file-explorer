# Only to learn something: Esc twice did not close our question before deleting for good, in about 150 times, although "Cancel" had
# the keys. This asks it many times. In turns, the window is looked at through UI Automation before the key, as the tests do, or not.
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
Start-Sized "`"$server`""
$files = [Windows.Forms.DataObject]::new()
$files.SetFileDropList([Collections.Specialized.StringCollection]@("$root\source\one.txt", "$root\source\two.txt"))
[Windows.Forms.Clipboard]::SetDataObject($files, $true)
In $stick
Send '^v'
Until { (Test-Path "$stick\one.txt") -and (Test-Path "$stick\two.txt") } 'copied to a place without a Recycle Bin'
Start-Sleep 1
$copied = Look $stick
$ways = 'not looked at', 'looked at before', 'looked at just before'
$stayed = @{}
$times = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalMinutes -lt 8.5) {
    $way = $ways[$times % 3]
    $times++
    Send '^z'
    foreach ($i in 1..50) { if ((Question) -ne 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -eq 0) { throw 'no question came' }
    if ($way -ne 'not looked at') { Dialogs | Out-Null }
    Start-Sleep -Milliseconds 500
    $front = [Native.Question]::GetForegroundWindow() -eq (Question)
    if ($way -eq 'looked at just before') { try { [Windows.Automation.AutomationElement]::FocusedElement.Current.Name | Out-Null } catch { } }
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    foreach ($i in 1..20) { if ((Question) -eq 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -ne 0) {
        $stayed[$way]++
        $down = @(1..254 | Where-Object { [Native.Question]::GetAsyncKeyState($_) -lt 0 })
        "stayed at time ${times}, ${way}, in front: $front, keys that are down: $down"
        [Native.Question]::Keys((Question))
        if ($stayed.Values.Count -and ($stayed.Values | Measure-Object -Sum).Sum -le 2) { Shot "asking-stays-$times"; Stuck }
        foreach ($key in '{ESC}', '{ESC}', '{TAB}', '{ESC}', '{ENTER}') {
            if ((Question) -eq 0) { break }
            # After Tab, Enter would be a yes.
            if ($key -eq '{ENTER}') { [Windows.Forms.SendKeys]::SendWait('{TAB}'); Start-Sleep -Milliseconds 300 }
            [Windows.Forms.SendKeys]::SendWait($key)
            Start-Sleep -Milliseconds 700
            "after ${key}: closed $((Question) -eq 0)"
        }
        if ((Question) -ne 0) { [Native.Question]::PostMessageW((Question), 0x10, 0, 0) | Out-Null; Start-Sleep 1; "after closing it another way: closed $((Question) -eq 0)" }
    }
    Start-Sleep -Milliseconds 300
}
foreach ($way in $ways) { "::notice title=Esc::${way}: stayed $([int]$stayed[$way]) of about $([int]($times / 3)) times" }
Check ((Look $stick) -eq $copied) 'nothing was deleted'
Stop-App 'after asking many times'
