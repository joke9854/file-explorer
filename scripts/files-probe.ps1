# For now: who gets the keys while Windows changes files, in 0.7.4 and in this version.
. "$PSScriptRoot/files-shared.ps1"
Add-Type -TypeDefinition '
using System; using System.Collections.Generic; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Watch {
    [StructLayout(LayoutKind.Sequential)] struct R { public int l, t, r, b; }
    [StructLayout(LayoutKind.Sequential)] struct G { public int size; public uint flags; public IntPtr active, focus, capture, menu, move, caret; public R rc; }
    delegate bool Each(IntPtr w, IntPtr p);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr p);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern bool IsWindowEnabled(IntPtr w);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out R r);
    [DllImport("user32.dll")] static extern int GetWindowLongW(IntPtr w, int n);
    [DllImport("user32.dll")] static extern IntPtr GetWindow(IntPtr w, uint how);
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint t, ref G g);
    [DllImport("dwmapi.dll")] static extern int DwmGetWindowAttribute(IntPtr w, int what, out int value, int size);
    static volatile bool on; static Thread thread; static List<string> found;
    static string Kind(IntPtr w) { var s = new StringBuilder(200); GetClassNameW(w, s, 200); return s.ToString(); }
    static string Say(IntPtr w) {
        if (w == IntPtr.Zero) return "nothing";
        uint p; uint t = GetWindowThreadProcessId(w, out p); R r; GetWindowRect(w, out r);
        int cloaked; DwmGetWindowAttribute(w, 14, out cloaked, 4);
        var s = new StringBuilder(200); GetWindowTextW(w, s, 200);
        return Kind(w) + " " + w.ToString("x") + " [" + s + "] thread " + t + (IsWindowVisible(w) ? " visible" : " hidden") + (IsWindowEnabled(w) ? "" : " disabled") + " cloaked " + cloaked
            + " " + r.l + "," + r.t + " " + (r.r - r.l) + "x" + (r.b - r.t) + " style " + GetWindowLongW(w, -16).ToString("x") + " ex " + GetWindowLongW(w, -20).ToString("x") + " owner " + GetWindow(w, 4).ToString("x");
    }
    public static void Start(uint process) {
        found = new List<string>(); on = true; var clock = Stopwatch.StartNew();
        thread = new Thread(() => {
            string last = "";
            while (on) {
                var f = GetForegroundWindow(); uint p; uint t = GetWindowThreadProcessId(f, out p);
                var g = new G(); g.size = Marshal.SizeOf(typeof(G)); GetGUIThreadInfo(t, ref g);
                var now = "front: " + Say(f) + ", focus " + Kind(g.focus);
                EnumWindows((w, x) => { uint q; GetWindowThreadProcessId(w, out q); if (q == process) { var k = Kind(w); if (k == "OperationStatusWindow" || k == "#32770") now += "\n        there: " + Say(w); } return true; }, IntPtr.Zero);
                if (now != last) { found.Add("    " + clock.ElapsedMilliseconds + " ms " + now); last = now; }
                Thread.Sleep(2);
            }
        });
        thread.Start();
    }
    public static string Stop() { on = false; thread.Join(); return String.Join("\n", found); }
}'
$list = { param($names) $c = [Collections.Specialized.StringCollection]::new(); foreach ($n in $names) { [void]$c.Add($n) }; [Windows.Forms.Clipboard]::SetFileDropList($c) }
foreach ($version in 'plain', 'show') {
    $env:FILE_EXPLORER_TRY = $version
    $settings = "$root\settings-$version\settings.txt"
    $play = "$root\$version"
    New-Item -ItemType Directory $play, "$play\crowd", "$root\from-$version\some" | Out-Null
    foreach ($n in 'named', 'spared', 'taken', 'used') { "text of $n" | Set-Content "$play\$n.txt" }
    'another' | Set-Content "$root\from-$version\taken.txt"
    foreach ($k in 1..1000) { [IO.File]::WriteAllText("$play\crowd\file $k.txt", "number $k") }
    foreach ($k in 1..2500) { [IO.File]::WriteAllText("$root\from-$version\some\file $k.txt", "number $k") }
    Start-Sized "`"$play`""
    Expect $version 'start'
    "=== $version is $(Window)"
    foreach ($wait in 0, 50, 100, 150, 200, 300, 400, 0, 50, 100, 150, 200, 300, 400) {
        In $play
        [Windows.Forms.Clipboard]::SetText('nothing')
        Send 'spared'
        [Windows.Forms.SendKeys]::SendWait('{DEL}')
        Start-Sleep -Milliseconds $wait
        [Windows.Forms.SendKeys]::SendWait('named')
        Start-Sleep -Milliseconds 900
        Send '^c'
        "${version}: keys $wait ms after Del chose: '$([Windows.Forms.Clipboard]::GetFileDropList() | Split-Path -Leaf)'"
        Send '^z'
        Until { Test-Path "$play\spared.txt" } 'back'
        Start-Sleep 1
    }
    function Watched($what, $do) {
        In $play
        [Watch]::Start($app.Id)
        & $do
        "--- ${version}: $what"
        [Watch]::Stop()
        Shot "probe-$version-$($what -replace ' ', '-')"
        Start-Sleep 1
    }
    Send 'spared'
    Watched 'deletes one' { Send '{DEL}'; Start-Sleep 2 }
    Watched 'undoes it' { Send '^z'; Start-Sleep 3 }
    Send 'crowd'
    Watched 'deletes many' { Send '{DEL}'; Start-Sleep 5 }
    & $list "$root\from-$version\some"
    Watched 'copies many' { Send '^v'; Start-Sleep 2; Shot "probe-$version-copying"; Start-Sleep 10 }
    & $list "$root\from-$version\taken.txt"
    Watched 'a name is taken' { Send '^v'; Start-Sleep 3; Shot "probe-$version-asks"; Send '{ESC}'; Start-Sleep 3 }
    & $list "$root\from-$version\some", "$root\from-$version\taken.txt"
    Remove-Item "$play\some" -Recurse -Force -ErrorAction Ignore
    Start-Sleep 1
    Watched 'copies many and a name is taken' { Send '^v'; Start-Sleep 12; Shot "probe-$version-asks-later"; Send '{ESC}'; Start-Sleep 3 }
    # Typing goes on while the progress comes into view.
    & $list "$root\from-$version\some"
    Remove-Item "$play\some" -Recurse -Force -ErrorAction Ignore
    Start-Sleep 1
    [Windows.Forms.SendKeys]::SendWait('^v')
    foreach ($i in 1..8) { Start-Sleep -Milliseconds 300; "${version}: $($i * 300) ms after pasting, ours is in front: $([Native.Mouse]::GetForegroundWindow() -eq (Window))" }
    Start-Sleep 10
    $use = [IO.File]::Open("$play\used.txt", 'Open', 'Read', 'None')
    Send 'used'
    Watched 'a file in use' { Send '{DEL}'; Start-Sleep 3; Shot "probe-$version-in-use"; Send '{ESC}'; Start-Sleep 3 }
    $use.Close()
    Send 'used'
    Watched 'deletes for good' { Send '+{DEL}'; Start-Sleep 3; Send '{ESC}'; Start-Sleep 3 }
    Close
    if (-not $app.WaitForExit(20000)) { $app.Kill() }
}
