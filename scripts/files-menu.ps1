# Uses the right-click menu in the real window and looks at the disk after each step. Loaded by files.ps1, which
# makes and removes the folder and the small drive.
. "$PSScriptRoot/files-shared.ps1"

# Our own menu is drawn by the program, which tells what is in it when this is set.
$env:FILE_EXPLORER_TEST_MENU = '1'
$play = "$root\play"
New-Item -ItemType Directory "$play\folder" | Out-Null
foreach ($n in 'apple', 'banana', 'cherry', 'damson') { "text of $n" | Set-Content "$play\$n.txt" }
# folder, apple, banana, cherry, damson
$at = @{ folder = 270, 190; apple = 377, 190; banana = 484, 190; cherry = 591, 190; damson = 698, 190; empty = 500, 450 }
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
Add-Type -TypeDefinition '
using System; using System.Runtime.InteropServices; using System.Text;
public static class Front {
    [StructLayout(LayoutKind.Sequential)] struct INFO { public int Size, Flags; public IntPtr Active, Focus, Capture, Menu, Move, Caret; public int L, T, R, B; }
    [DllImport("user32.dll")] static extern bool GetGUIThreadInfo(uint thread, ref INFO info);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern IntPtr FindWindowW(string kind, string title);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint process);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder text, int most);
    [StructLayout(LayoutKind.Sequential)] public struct EDGES { public int L, T, R, B; }
    [DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr w, out EDGES edges);
    [DllImport("user32.dll")] static extern IntPtr GetWindowDpiAwarenessContext(IntPtr w);
    [DllImport("user32.dll")] static extern bool AreDpiAwarenessContextsEqual(IntPtr a, IntPtr b);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr w);
    /// Whether the window that menus belong to is measured in the real dots of its screen, and what it takes their number for.
    public static string Scaling() {
        var owner = FindWindowW("file-explorer-menu", null);
        return AreDpiAwarenessContextsEqual(GetWindowDpiAwarenessContext(owner), new IntPtr(-4)) + " " + GetDpiForWindow(owner);
    }
    static string Name(IntPtr w) {
        if (w == IntPtr.Zero) return "none";
        var text = new StringBuilder(200); uint process;
        GetClassNameW(w, text, 200); GetWindowThreadProcessId(w, out process);
        return text + "/" + process;
    }
    static string Thread(uint thread) {
        var i = new INFO(); i.Size = Marshal.SizeOf(typeof(INFO));
        if (!GetGUIThreadInfo(thread, ref i)) return "unknown";
        return "flags " + i.Flags + " active " + Name(i.Active) + " focus " + Name(i.Focus) + " capture " + Name(i.Capture) + " menu " + Name(i.Menu);
    }
    public static string Tell() {
        var owner = FindWindowW("file-explorer-menu", null); uint process;
        var thread = owner == IntPtr.Zero ? 0 : GetWindowThreadProcessId(owner, out process);
        return "in front: " + Name(GetForegroundWindow()) + " | its thread: " + Thread(0) + " | the menu process: " + (thread == 0 ? "none" : Thread(thread));
    }
}'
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
# From ours to that of Windows.
function Whole($what) {
    Choose 'Menu of Windows'
    Until { $all = @(Menus); $all.Count -gt 0 -and -not $all[0].Ours } $what
    Start-Sleep -Milliseconds 300
}
# The menu has to open with its corner at the mouse, in the size of the screen, and its height is kept. The shadow and the
# round corner of a menu may be a few dots.
$sizes = @{}
function At-Mouse($name, $dpi) {
    foreach ($try in 1..2) {
        $by = $dpi / 96
        # High up in its tile. Windows moves a menu up that would not fit above the taskbar, and at 125% it only just fits.
        Point ($at.folder[0] * $by) (132 * $by)
        [long] $spot = 0
        [Native.Under]::GetCursorPos([ref]$spot) | Out-Null
        $x, $y = ($spot -band 0xFFFFFFFFL), ($spot -shr 32)
        Button 8; Start-Sleep -Milliseconds 60; Button 0x10
        Opens "$name, time $try"
        Shot "$name-$try"
        $e = (Menus)[0]
        Check $e.Ours 'it is ours'
        Check ([Math]::Abs($e.L - $x) -le 8 -and [Math]::Abs($e.T - $y) -le 8) "its corner at $($e.L), $($e.T) is where the mouse is, at $x, $y"
        # Without what other programs put into it, which differs.
        $sizes[$name] = $e.R - $e.L
        Whole "$name, that of Windows, time $try"
        $e = (Menus)[0]
        Check ([Math]::Abs($e.L - $x) -le 8 -and ($e.T - $y -le 8)) "that of Windows at $($e.L), $($e.T) is where the mouse was"
        Check ([Front]::Scaling() -eq "True $dpi") "it follows the screen: $([Front]::Scaling())"
        Press 0x1B
        Check (@(Menus).Count -eq 0) 'Esc closes it at this scaling'
        Start-Sleep -Milliseconds 400
    }
}
function Scale($on, $dpi) {
    [Native.Screen]::SystemParametersInfoW(0x9F, $on, 0, 1) | Out-Null
    Start-Sleep 3
    Check ([Native.Screen]::GetDpiForWindow((Window)) -eq $dpi) "the screen has $dpi dots per inch"
    [Native.Mouse]::MoveWindow((Window), 4, 4, 1000, 700, $true) | Out-Null
    Start-Sleep 1
}
function Makers { @(Get-CimInstance Win32_Process -Filter "Name = 'comet.exe'" | Where-Object { $_.CommandLine -like '*--menu-helper*' }) }
function Undo($what) { Start-Sleep -Milliseconds 800; Send '^z'; Same $play $all $what; Start-Sleep -Milliseconds 800 }
function Copied { ([Windows.Forms.Clipboard]::GetFileDropList() | Split-Path -Leaf) -join ',' }

$settings = "$root\settings\settings.txt"
Start-Sized "`"$play`""
Expect 'play' 'start'
$all = Look $play
Check ((Makers).Count -eq 0) 'nothing is started for the menu before it is needed'

[Front]::Tell()
Right 'apple' 'the first menu of a file'
[Front]::Tell()
Shot 'menu-file'
$names = Names
"A file: $($names -join ' | ')"
foreach ($n in 'Cut', 'Copy', 'Delete', 'Rename', 'Properties') { Check (@($names | Where-Object { $_ -like "$n*" }).Count -gt 0) "it has '$n'" }
Check ((Makers).Count -eq 1) 'it is made by another process'
Makers | ForEach-Object { "That takes $([int]((Get-Process -Id $_.ProcessId).PrivateMemorySize64 / 1MB)) MB of memory" }
Press 0x1B
Check (@(Menus).Count -eq 0) 'Esc closes this one too'
Start-Sleep 1
[Front]::Tell()
Check (@(Menus).Count -eq 0 -and (Look $play) -eq $all) 'Esc closes it and changes nothing'
Check ([Native.Mouse]::GetForegroundWindow() -eq (Window)) 'our window is in front again'
Right 'folder' 'the second menu, of a folder'
Shot 'menu-folder'
"A folder: $((Names) -join ' | ')"
[Front]::Tell()
# Beside the menu.
Click 800 450
Start-Sleep -Milliseconds 500
[Front]::Tell()
Check (@(Menus).Count -eq 0) 'a click elsewhere closes it'

# Our own entries.
In $play
Right 'apple' 'for deleting'
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") } 'deleted'
Undo 'our own undo brings it back'
Click 377 190
[Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
Click 591 190
[Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
Right 'cherry' 'for two files'
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") -and -not (Test-Path "$play\cherry.txt") } 'both deleted'
Check (Test-Path "$play\banana.txt") 'and not the one between'
Undo 'both are back'
Right 'banana' 'for deleting permanently'
[Native.Mouse]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
Choose 'Delete'
[Native.Mouse]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero)
Asked 'with Shift it asks first'
Send '{ENTER}'
Start-Sleep 1
Check ((Look $play) -eq $all) 'and Enter means no'
Right 'banana' 'for renaming'
Choose 'Rename'
Send 'plum{ENTER}'
Until { Test-Path "$play\plum.txt" } 'renamed'
Undo 'the old name is back'
Right 'banana' 'for copying'
Choose 'Copy'
Until { (Copied) -eq 'banana.txt' } 'copied'
Right 'folder' 'for pasting into a folder'
Choose 'Paste'
Until { Test-Path "$play\folder\banana.txt" } 'pasted into the folder'
Undo 'and gone again'
Right 'cherry' 'for cutting'
Choose 'Cut'
Until { (Copied) -eq 'cherry.txt' } 'cut'
Check ((Look $play) -eq $all) 'which moves nothing yet'
Right 'empty' 'the menu of the folder itself'
Shot 'menu-inside'
"The folder itself: $((Names) -join ' | ')"
Press 0x1B
Check (@(Menus).Count -eq 0) 'Esc closes this one too'
Right 'banana' 'for copying again'
Choose 'Copy'
Until { (Copied) -eq 'banana.txt' } 'copied again'
Right 'empty' 'for pasting here'
Choose 'Paste'
Until { @(Get-ChildItem $play -Filter 'banana*').Count -eq 2 } 'pasted here'
Undo 'and gone again too'

# New things: a folder is ours, the rest is done by Windows.
Right 'empty' 'for a new folder'
Choose 'New'
Start-Sleep 1
Shot 'menu-new'
Choose 'New folder'
Send 'fresh{ENTER}'
Until { Test-Path "$play\fresh" } 'a new folder with its name'
Start-Sleep -Milliseconds 800
Send '^z'
Send '^z'
Same $play $all 'undone'
Start-Sleep 1

# What other programs have, and what Windows has for us.
Right 'apple' 'for a look at other programs'
Until { @((Names) -eq '7-Zip').Count -eq 1 } '7-Zip is shown directly'
Shot 'menu-programs'
Choose 'More programs'
Shot 'menu-more-programs'
"More programs: $((Names) -join ' | ')"
Check (@((Names) -eq 'Restore previous versions').Count -eq 1) 'what Windows adds is there too'
Press 0x1B
Check (@(Menus).Count -eq 1) 'Esc closes the inner menu first'
Choose '7-Zip'
Until { @((Names) -like 'Add to *apple.zip*').Count -eq 1 } 'its own menu opens'
Shot 'menu-inner'
Choose (@((Names) -like 'Add to *apple.zip*')[0])
Until { Test-Path "$play\apple.zip" } 'and an entry in it does its work'
Until { try { [IO.File]::Open("$play\apple.zip", 'Open', 'Read', 'None').Dispose(); $true } catch { $false } } 'and is done with it'
Remove-Item "$play\apple.zip"
Same $play $all 'all is as it was'
Start-Sleep 1
# What is shown directly is chosen in the settings.
function Settings { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) }
Right 'apple' 'for choosing the programs'
Choose 'More programs'
Choose 'Choose what is shown…'
Until { (Settings) -ne 0 -and [Native.Mouse]::GetForegroundWindow() -eq (Settings) } 'the settings open'
Start-Sleep 1
Shot 'menu-settings'
# From the names of the pages to the first row, which says how many are shown directly.
Send '{TAB}'
Send '{HOME}'
Shot 'menu-settings-none'
Send '{ESC}'
Start-Sleep 3.5
$lines = @(Get-Content $settings) -match '^program '
$lines
Check ($lines.Count -gt 1 -and @($lines -match '^program direct').Count -eq 0) 'none is shown directly any more'
Check (@($lines -match 'apple').Count -eq 0) 'names of files are not written down'
Right 'apple' 'without programs of its own'
Start-Sleep 1
Check (@((Names) -eq '7-Zip').Count -eq 0) '7-Zip is not shown directly'
Choose 'More programs'
Check (@((Names) -eq '7-Zip').Count -eq 1) 'but under More programs'
Shot 'menu-none-directly'
Press 0x1B
Press 0x1B
Check (@(Menus).Count -eq 0) 'Esc twice closes both'
Right 'apple' 'for another program'
Choose 'Open with'
Start-Sleep 1
Shot 'menu-open-with'
"Open with: $((Names) -join ' | ')"
$before = @(Get-Process notepad -ErrorAction Ignore).Id
Choose 'Notepad'
Until { @(Get-Process notepad -ErrorAction Ignore | Where-Object Id -notin $before).Count -gt 0 } 'the program opens'
Start-Sleep 2
Shot 'menu-notepad'
Get-Process notepad -ErrorAction Ignore | Where-Object Id -notin $before | Stop-Process -Force
Start-Sleep 1
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Right 'cherry' 'for the path'
Choose 'Copy as path'
Until { [Windows.Forms.Clipboard]::GetText() -eq "`"$((Get-Item $play).FullName)\cherry.txt`"" } 'the path is on the clipboard'
Right 'folder' 'for a new tab'
Choose 'Open in new tab'
Expect 'play' 'a new tab opens beside this one'
Shot 'menu-new-tab'
Point 330 20
Button 8; Button 0x10
Opens 'the menu of a tab'
Shot 'menu-tab'
Choose 'Close this tab'
Check (@(Menus).Count -eq 0) 'it is closed'
Shot 'menu-tab-closed'
# That of Windows is one click away, and what it shares with ours is still done by us.
Right 'banana' 'for the menu of Windows'
Whole 'it opens'
Shot 'menu-whole'
"That of Windows: $((Names) -join ' | ')"
Choose 'Delete'
Until { -not (Test-Path "$play\banana.txt") } 'deleted from there'
Undo 'and undone by us'
Right 'apple' 'for sharing'
Choose 'Share'
Start-Sleep 3
Shot 'menu-share'
Send '{ESC}'
Start-Sleep 1
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Same $play $all 'nothing has changed'

# The keyboard.
Send 'damson'
Send '+{F10}'
Opens 'from the keyboard'
Shot 'menu-keyboard'
Choose 'Delete'
Until { -not (Test-Path "$play\damson.txt") } 'it is about the selected file'
Undo 'back'

# A folder opens here, a file where Windows opens it.
Right 'folder' 'for opening'
Choose 'Open'
Expect 'folder' 'a folder opens in our window'
Send '%{LEFT}'
Expect 'play' 'back again'

Right 'folder' 'for choosing with keys'
# The pictures at the top are one step.
Press 0x28
Press 0x28
Press 0x0D
Expect 'folder' 'the entry below the pictures, chosen with the keyboard'
Send '%{LEFT}'
Expect 'play' 'back once more'
Right 'empty' 'for a new text'
Choose 'New'
Start-Sleep 1
Choose 'Text Document'
Until { Test-Path "$play\New Text Document.txt" } 'Windows makes a new text'
Start-Sleep 1
Shot 'menu-new-text'
Remove-Item "$play\New Text Document.txt"
Same $play $all 'all is as it was'
Start-Sleep 1

# An entry of Windows, with a window that has to stay.
Right 'apple' 'for the properties'
Choose 'Properties'
Until { [Native.Mouse]::FindWindowW('#32770', 'apple Properties') -ne 0 } 'the properties of the file'
Shot 'menu-properties'
Stop-App 'while an entry still has a window'
Start-Sleep 12
$sheet = [Native.Mouse]::FindWindowW('#32770', 'apple Properties')
Check ($sheet -ne 0) 'that window stays when ours is closed'
[Native.Mouse]::PostMessageW($sheet, 0x10, 0, 0) | Out-Null
Until { (Makers).Count -eq 0 } 'then the other process ends by itself' 25

# When the other process fails, there is a simple menu.
Start-Sized "`"$play`""
Expect 'play' 'start again'
Right 'apple' 'the menu once more'
Makers | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep 1
Check (-not $app.HasExited -and @(Menus).Count -eq 1) 'the window and its menu go on when the other process ends'
Until { (Makers).Count -eq 1 } 'a new one takes its place'
Whole 'and can show the menu of Windows'
Press 0x1B
Check (@(Menus).Count -eq 0) 'Esc closes this one too'
Start-Sleep -Milliseconds 500
Stop-App 'at the end'
# A menu that is open must not outlive the window.
Start-Sized "`"$play`""
Expect 'play' 'start for a menu that is left open'
Right 'apple' 'a menu that is left open'
Stop-App 'with an open menu'
Until { @(Menus).Count -eq 0 } 'the menu closes with the window'
Until { (Makers).Count -eq 0 } 'the processes from before are gone' 25
# At another scaling, as on a laptop: with a process that was there before, back again, and one that starts with it.
[Native.Screen]::SetThreadDpiAwarenessContext(-4) | Out-Null
Start-Sized "`"$play`""
Expect 'play' 'start for other scalings'
At-Mouse 'menu-100' 96
$kept = (Makers).ProcessId
try {
    Scale 1 120
    At-Mouse 'menu-125' 120
    Check ((Makers).ProcessId -eq $kept) 'still the same process'
    Scale 0 96
    At-Mouse 'menu-100-again' 96
    Stop-App 'after the first scalings'
    Until { (Makers).Count -eq 0 } 'the process for it ends' 25
    [Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
    Start-Sleep 3
    Start-Sized "`"$play`""
    Expect 'play' 'start at 125%'
    At-Mouse 'menu-125-new' 120
    Point (272 * 1.25) (155 * 1.25)
    Button 8; Start-Sleep -Milliseconds 60; Button 0x10
    Opens 'for the properties at 125%'
    Choose 'Properties'
    Until { [Native.Mouse]::FindWindowW('#32770', 'folder Properties') -ne 0 } 'the properties at 125%'
    $sheet = [Native.Mouse]::FindWindowW('#32770', 'folder Properties')
    Start-Sleep 1
    Shot 'menu-125-properties'
    Check ([Native.Screen]::GetDpiForWindow($sheet) -eq 120) 'they are sharp too'
    [Native.Mouse]::PostMessageW($sheet, 0x10, 0, 0) | Out-Null
    Scale 0 96
    At-Mouse 'menu-100-new' 96
    Stop-App 'after the scalings'
} finally {
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
}
"The widths: $(($sizes.GetEnumerator() | Sort-Object Name | ForEach-Object { "$($_.Name) $($_.Value)" }) -join ', ')"
foreach ($large in 'menu-125', 'menu-125-new') { Check ($sizes[$large] -gt 1.15 * $sizes['menu-100']) "$large is as much larger as the screen asks" }
Check ([Math]::Abs($sizes['menu-100-again'] - $sizes['menu-100']) -le 4 -and [Math]::Abs($sizes['menu-100-new'] - $sizes['menu-100']) -le 4) 'and has its usual size at 100% again'
$env:FILE_EXPLORER_TEST_CRASH = 'menu'
Start-Sized "`"$play`""
Remove-Item Env:FILE_EXPLORER_TEST_CRASH
Expect 'play' 'start with a menu that always fails'
Right 'apple' 'ours without the other process'
Shot 'menu-alone'
Whole 'the simple menu'
Shot 'menu-simple'
Check ((Names) -join ',' -eq 'Open,Cut,Copy,Delete,Rename') "its entries: $((Names) -join ',')"
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") } 'and it works too'
Undo 'with undo'
Stop-App 'after the simple menu'
Until { (Makers).Count -eq 0 } 'nothing is left running' 25
