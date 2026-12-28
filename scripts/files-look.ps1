# What the scripts share that use the right-click menu: what is in it, where that is, and clicks on it.
# Our own menu is drawn by the program, which tells what is in it when this is set.
$env:FILE_EXPLORER_TEST_MENU = '1'
Add-Type -TypeDefinition '
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public class Entry { public string Name; public int X, Y; public bool Ours, Can; }
public class Sheet { public int L, T, R, B; public bool Ours; }
public static class MenuLook {
    [StructLayout(LayoutKind.Sequential)] struct RECT { public int L, T, R, B; }
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowExW(IntPtr parent, IntPtr after, string kind, string title);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern IntPtr SendMessageTimeoutW(IntPtr w, uint m, IntPtr a, IntPtr b, uint how, uint time, out IntPtr result);
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr menu);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetMenuStringW(IntPtr menu, uint i, StringBuilder text, int most, uint how);
    [DllImport("user32.dll")] static extern bool GetMenuItemRect(IntPtr window, IntPtr menu, uint i, out RECT place);
    delegate bool Each(IntPtr w, IntPtr more);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr more);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder text, int most);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr w, StringBuilder text, int most);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr w, out RECT place);
    /// What our program says about its own menu: a line for each menu and each entry in it.
    static List<string[]> Ours() {
        var all = new List<string[]>();
        EnumWindows((w, more) => {
            var text = new StringBuilder(20000);
            GetClassNameW(w, text, 100);
            if (text.ToString() != "Static") return true;
            text.Clear();
            GetWindowTextW(w, text, 20000);
            if (!text.ToString().StartsWith("menu" + (char)9)) return true;
            foreach (var line in text.ToString().Split((char)10)) if (line != "") all.Add(line.Split((char)9));
            return false;
        }, IntPtr.Zero);
        return all;
    }
    /// All open menus, first ours.
    public static List<Sheet> Sheets() {
        var all = new List<Sheet>();
        foreach (var l in Ours()) if (l[0] == "menu") {
            int x = int.Parse(l[1]), y = int.Parse(l[2]);
            all.Add(new Sheet { L = x, T = y, R = x + int.Parse(l[3]), B = y + int.Parse(l[4]), Ours = true });
        }
        foreach (var w in Open()) {
            RECT r;
            if (GetWindowRect(w, out r)) all.Add(new Sheet { L = r.L, T = r.T, R = r.R, B = r.B });
        }
        return all;
    }
    static List<IntPtr> Open() {
        var all = new List<IntPtr>();
        for (var w = IntPtr.Zero; (w = FindWindowExW(IntPtr.Zero, w, "#32768", null)) != IntPtr.Zero; )
            if (IsWindowVisible(w)) all.Add(w);
        return all;
    }
    public static List<Entry> Entries() {
        var all = new List<Entry>();
        foreach (var l in Ours()) if (l[0] != "menu")
            all.Add(new Entry { Name = l[3], X = int.Parse(l[1]), Y = int.Parse(l[2]), Ours = true, Can = l[0] == "can" });
        foreach (var w in Open()) {
            IntPtr menu;
            // MN_GETHMENU
            if (SendMessageTimeoutW(w, 0x1E1, IntPtr.Zero, IntPtr.Zero, 2, 1000, out menu) == IntPtr.Zero) continue;
            for (uint i = 0; i < GetMenuItemCount(menu); i++) {
                var text = new StringBuilder(260);
                RECT r;
                if (GetMenuStringW(menu, i, text, 260, 0x400) == 0 || !GetMenuItemRect(IntPtr.Zero, menu, i, out r)) continue;
                all.Add(new Entry { Name = text.ToString().Replace("&", "").Split((char)9)[0], X = (r.L + r.R) / 2, Y = (r.T + r.B) / 2, Can = true });
            }
        }
        return all;
    }
}'
# The menus that are open. They may belong to either process.
function Menus { [MenuLook]::Sheets() }
function Entries { [MenuLook]::Entries() }
function Names { @(Entries | ForEach-Object Name) }
function Opens($what, $seconds = 15) {
    $began = Get-Date
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    while (((Get-Date) - $began).TotalSeconds -lt $seconds) {
        if (@(Entries).Count -gt 0) { "ok: $what, after $([int]((Get-Date) - $began).TotalMilliseconds) ms"; Start-Sleep -Milliseconds 300; return }
        Start-Sleep -Milliseconds 20
    }
    Check $false $what
}
function Right($name, $what) {
    Point $at[$name][0] $at[$name][1]
    Button 8
    Start-Sleep -Milliseconds 60
    Button 0x10
    Opens $what
}
# Clicks on an entry, as a person does.
function Choose($name) {
    foreach ($try in 1..20) {
        $e = Entries | Where-Object { $_.Name -eq $name -and $_.Can } | Select-Object -Last 1
        # What other programs have may still come and move it, and then a click does not count for a moment.
        Start-Sleep -Milliseconds 400
        $then = Entries | Where-Object { $_.Name -eq $name -and $_.Can } | Select-Object -Last 1
        if ($e -and $then -and $e.X -eq $then.X -and $e.Y -eq $then.Y) {
            [Native.Mouse]::SetCursorPos($e.X, $e.Y) | Out-Null
            Start-Sleep -Milliseconds 150
            Button 2; Button 4
            Start-Sleep -Milliseconds 600
            "ok: chose '$name'"
            return
        }
        Start-Sleep -Milliseconds 100
    }
    Check $false "there is no '$name' among: $((Names) -join ' | ')"
    Press 0x1B
}
# A key that is down for a moment, as on a keyboard.
function Press($key) {
    [Native.Mouse]::keybd_event($key, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 40
    [Native.Mouse]::keybd_event($key, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
