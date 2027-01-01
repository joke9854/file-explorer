# Part of `try.ps1`: being used in place of Windows Explorer. First below a key made for this. What Windows does with the entries can
# only be seen in the real places, so that part runs only on the machines of GitHub, which are thrown away afterwards.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$key = 'Software\CometTry'
$full = (Get-Item $exe).FullName
function Registry($where) { @($where | ForEach-Object { reg query "HKCU\$_" /s 2>$null } | Where-Object { $_ }) }
function Waiting { [Native.Mouse]::FindWindowW('CometWaiting', [NullString]::Value) }
function Until($what, [scriptblock]$is, $seconds = 8) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    $clock = [Diagnostics.Stopwatch]::StartNew()
    while (-not (& $is) -and $clock.Elapsed.TotalSeconds -lt $seconds) { Start-Sleep -Milliseconds 50 }
    Check (& $is) "$what ($($clock.ElapsedMilliseconds) ms)"
}
# Opens the page and goes to a row. The settings stay open.
function Open-Page($row) {
    [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
    Send '^,'
    Until 'the settings are open' { (Settings) -ne 0 -and [Native.Mouse]::GetForegroundWindow() -eq (Settings) }
    Send '{HOME}'
    foreach ($i in 1..4) { Send '{DOWN}' }
    foreach ($i in 1..$row) { Send '{TAB}' }
}
function Close-Page { Send '{ESC}'; Until 'the settings are closed' { (Settings) -eq 0 } }
function Bin-Command($where) { (Get-ItemProperty -LiteralPath "HKCU:\$where\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}\shell\comet\command" -ErrorAction Ignore).'(default)' }
function Command($where) { (Get-ItemProperty -LiteralPath "HKCU:\$where\Classes\Directory\shell\comet\command" -ErrorAction Ignore).'(default)' }

$env:FILE_EXPLORER_TEST_REGISTRY = $key
Start-App "`"$names`""
Open-Page 1
Send ' '
$asks = { [Native.Mouse]::FindWindowW('FileExplorerQuestion', [NullString]::Value) }
Until 'before the program is named to Windows, there is a question' { (& $asks) -ne 0 -and [Native.Mouse]::GetForegroundWindow() -eq (& $asks) }
Shot 'in-place-question'
Send '{ESC}'
Start-Sleep 1
Check ((Registry $key).Count -eq 0) 'Esc changes nothing'
Send ' '
Send '{ENTER}'
Start-Sleep 1
Check ((Registry $key).Count -eq 0) 'nor does Enter at first'
Check ([Native.Mouse]::GetForegroundWindow() -eq (Settings)) 'and the settings are in front again'
Send ' '
Send '{LEFT}'
Send '{ENTER}'
Until 'after a yes everything is written' { (Command $key) -eq "`"$full`" --folder `"%1`"" -and (Get-ItemProperty "HKCU:\$key\Microsoft\Windows\CurrentVersion\Run" -ErrorAction Ignore).Comet }
Until 'and the program waits beside the clock' { (Waiting) -ne 0 }
Start-Sleep 1
Shot 'in-place-on'
foreach ($i in 1..7) { Send '{TAB}' }
Shot 'in-place-on-below'
# Turning off what waits beside the clock turns off starting with Windows as well.
Send ' '
Until 'it no longer waits' { (Waiting) -eq 0 }
Check (-not (Get-ItemProperty "HKCU:\$key\Microsoft\Windows\CurrentVersion\Run" -ErrorAction Ignore).Comet) 'nor does it start with Windows'
# The row about catching Win+E cannot be reached any more, because nothing waits.
foreach ($i in 1..2) { Send '+{TAB}' }
Check ((Bin-Command $key) -eq "`"$full`" --bin") "the Recycle Bin is named too: $(Bin-Command $key)"
Send ' '
Until 'the Recycle Bin can be switched off by itself' { -not (Bin-Command $key) -and (Command $key) }
Shot 'in-place-but-bin'
foreach ($i in 1..3) { Send '+{TAB}' }
Send ' '
Until 'without the entry in the menu everything is gone' { (Registry $key).Count -eq 0 }
Shot 'in-place-off'
Close-Page
Stop-App 'after trying the switches'

# The program is moved while its entries are there.
$first = (New-Item -ItemType Directory "$root/first place").FullName
$later = (New-Item -ItemType Directory "$root/later place").FullName
Copy-Item $exe "$first/comet.exe"
$usualExe = $exe
$exe = "$first/comet.exe"
Start-App "`"$names`""
Open-Page 3
Send ' '
Send '{LEFT}'
Send '{ENTER}'
Until 'a copy in another folder is named' { (Command $key) -like '*first place*' }
Close-Page
Stop-App 'the first copy'
$exe = $usualExe
Start-App "`"$names`""
Start-Sleep 1
Check ((Command $key) -like '*first place*') 'another copy that is there keeps its entries'
Open-Page 1
Start-Sleep 1
Shot 'in-place-other-copy'
Close-Page
Stop-App 'beside another copy'
Move-Item "$first/comet.exe" "$later/comet.exe"
$exe = "$later/comet.exe"
Start-App "`"$names`""
Until 'after it was moved, one start corrects its place' { (Command $key) -like '*later place*' }
Open-Page 2
Start-Sleep 1
Send ' '
Until 'and everything can be put back from there' { (Registry $key).Count -eq 0 }
Close-Page
Stop-App 'the moved copy'
$exe = $usualExe
Remove-Item env:FILE_EXPLORER_TEST_REGISTRY

if ($env:GITHUB_ACTIONS -eq 'true') {
    Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class InPlace {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr idl, uint i, out uint o);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr idl, uint n, IntPtr all, uint flags);
    [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
    // What browsers and other programs do for "Show in folder". Says how long it took, or less than 0.
    public static long Select(string file) {
        long took = -1;
        var t = new Thread(() => {
            IntPtr idl; uint o; if (SHParseDisplayName(file, IntPtr.Zero, out idl, 0, out o) != 0) return;
            var w = System.Diagnostics.Stopwatch.StartNew();
            if (SHOpenFolderAndSelectItems(idl, 0, IntPtr.Zero, 0) == 0) took = w.ElapsedMilliseconds;
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(30000); return took;
    }
    [DllImport("shell32.dll")] static extern IntPtr ILFindLastID(IntPtr idl);
    // Edge and Chrome name the folder, with a backslash at its end, and give a list of files in it, each of them as a whole path from the
    // desktop on. Others give only the last part. What Windows says when it refuses is told as a number below 0.
    public static long SelectIn(string folder, string[] files, bool whole) {
        long took = -1;
        var t = new Thread(() => {
            IntPtr idl; uint o; if (SHParseDisplayName(whole ? folder + "\\" : folder, IntPtr.Zero, out idl, 0, out o) != 0) return;
            var all = new IntPtr[files.Length];
            for (int i = 0; i < files.Length; i++) { IntPtr one; if (SHParseDisplayName(files[i], IntPtr.Zero, out one, 0, out o) != 0) { took = -2; return; } all[i] = whole ? one : ILFindLastID(one); }
            var pinned = GCHandle.Alloc(all, GCHandleType.Pinned);
            var w = System.Diagnostics.Stopwatch.StartNew();
            int r = SHOpenFolderAndSelectItems(idl, (uint)files.Length, pinned.AddrOfPinnedObject(), 0); took = r == 0 ? w.ElapsedMilliseconds : r;
            pinned.Free();
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(30000); return took;
    }
    [ComImport, Guid("000214E6-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellFolder { [PreserveSig] int ParseDisplayName(IntPtr w, IntPtr c, [MarshalAs(UnmanagedType.LPWStr)] string n, IntPtr eaten, out IntPtr id, IntPtr a); }
    [DllImport("shell32.dll")] static extern int SHGetDesktopFolder(out IShellFolder f);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr idl);
    static IntPtr FromDesktop(string path) { IShellFolder d; IntPtr id; SHGetDesktopFolder(out d); return d.ParseDisplayName(IntPtr.Zero, IntPtr.Zero, path, IntPtr.Zero, out id, IntPtr.Zero) == 0 ? id : IntPtr.Zero; }
    // Downloads and the like have two names inside of Windows. Browsers take the longer one.
    public static bool TwoNames(string folder) { IntPtr a; uint o; return SHParseDisplayName(folder, IntPtr.Zero, out a, 0, out o) == 0 && ILGetSize(a) != ILGetSize(FromDesktop(folder)); }
    public static long SelectAsBrowser(string folder, string file) {
        long took = -1;
        var t = new Thread(() => {
            IntPtr f = FromDesktop(folder + "\\"), one = FromDesktop(file); if (f == IntPtr.Zero || one == IntPtr.Zero) { took = -2; return; }
            var pinned = GCHandle.Alloc(new IntPtr[] { one }, GCHandleType.Pinned);
            var w = System.Diagnostics.Stopwatch.StartNew();
            int r = SHOpenFolderAndSelectItems(f, 1, pinned.AddrOfPinnedObject(), 0); took = r == 0 ? w.ElapsedMilliseconds : r;
            pinned.Free();
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(30000); return took;
    }
    public static void WinE() { keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }
    // All of them down, one after the other, and up again the other way round.
    public static void Keys(params byte[] all) { foreach (var k in all) keybd_event(k, 0, 0, UIntPtr.Zero); Array.Reverse(all); foreach (var k in all) keybd_event(k, 0, 2, UIntPtr.Zero); }
    [DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
    [DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
}
'@
    $places = 'Software\Classes\Directory', 'Software\Classes\Drive', 'Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}', 'Software\Classes\CLSID\{645FF040-5081-101B-9F08-00AA002F954E}', 'Software\Microsoft\Windows\CurrentVersion\Run', 'Software\Comet'
    # As if another program had been there before.
    New-Item 'HKCU:\Software\Classes\Drive\shell\other\command' -Force | Out-Null
    Set-Item -LiteralPath 'HKCU:\Software\Classes\Drive\shell' 'none'
    $was = Registry $places
    $shown = (New-Item -ItemType Directory "$root/shown here").FullName
    foreach ($n in 'apple.txt', 'pear.txt', 'plum.txt') { [IO.File]::WriteAllText("$shown\$n", $n) }
    # Windows that Windows opened itself. The one that comes is used from then on.
    function Windows-Now { @(Get-Process comet -ErrorAction Ignore | Where-Object { $_.MainWindowHandle -ne 0 }) }
    function Comes($what, $title, [scriptblock]$do) {
        $there = @(Windows-Now | ForEach-Object Id)
        $clock = [Diagnostics.Stopwatch]::StartNew()
        & $do
        $new = $null
        $waited = [Diagnostics.Stopwatch]::StartNew()
        while (-not $new -and $waited.Elapsed.TotalSeconds -lt 10) { $new = Windows-Now | Where-Object { $_.Id -notin $there } | Select-Object -First 1; Start-Sleep -Milliseconds 20 }
        $took = $clock.ElapsedMilliseconds
        Check ($null -ne $new) "$what opens our window after $took ms"
        if (-not $new) { return }
        $null = $new.Handle
        $script:app = $new
        $windows[$new.Id] = $new.MainWindowHandle
        Expect $title "$what shows $title"
    }
    function Selected { Start-Sleep -Milliseconds 700; Set-Clipboard 'nothing'; [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null; Send '^c'; Start-Sleep -Milliseconds 700; @([Windows.Forms.Clipboard]::GetFileDropList()) -join ', ' }

    Start-App "`"$names`""
    $main = $app
    Open-Page 1
    Send ' '
    Send '{LEFT}'
    Send '{ENTER}'
    Until 'it waits beside the clock' { (Waiting) -ne 0 }
    Start-Sleep 1
    Shot 'in-place-real'
    Check ((Get-ItemProperty 'HKCU:\Software\Classes\Drive\shell').'(default)' -eq 'comet') 'Windows says as well that folders open here, or it would have been taken back'
    Close-Page
    Comes 'a folder' 'shown here' { Start-Process $shown }
    Stop-App 'opened by Windows'
    $drive = (Get-Item $root).Root.FullName
    Comes 'a drive' $drive.TrimEnd('\') { Start-Process $drive }
    Stop-App 'opened for a drive'
    $time = $null
    Comes '"Show in folder"' 'shown here' { $script:time = [InPlace]::Select("$shown\pear.txt") }
    Check ($time -ge 0 -and $time -lt 5000) "the other program gets its answer after $time ms"
    Check ((Selected) -eq "$shown\pear.txt") "and the file is selected: $(Selected)"
    Shot 'in-place-show'
    $many = (Windows-Now).Count
    $time = [InPlace]::Select("$shown\plum.txt")
    Check ($time -ge 0 -and $time -lt 2000 -and (Windows-Now).Count -eq $many) "the next file is shown in the same window after $time ms"
    Check ((Selected) -eq "$shown\plum.txt") 'and is selected'
    # After going elsewhere this window is left alone.
    GoTo $names 'names'
    $here = $app
    Comes 'after going elsewhere "Show in folder"' 'shown here' { $script:time = [InPlace]::Select("$shown\apple.txt") }
    Check ((Selected) -eq "$shown\apple.txt") 'and there the file is selected'
    Stop-App 'which showed a file'
    $app = $here
    Expect 'names' 'the other window stays where it was'
    Stop-App 'which showed a file and went elsewhere'
    # All the ways in which programs ask for it, each with a new window and then with the open one.
    foreach ($whole in $true, $false) {
        $form = if ($whole) { 'a whole path' } else { 'only the last part' }
        Comes "a file as $form" 'shown here' { $script:time = [InPlace]::SelectIn($shown, @("$shown\pear.txt"), $whole) }
        Check ($time -ge 0 -and $time -lt 5000) "the other program gets its answer after $time ms"
        $is = Selected
        Check ($is -eq "$shown\pear.txt") "with $form the file is selected in a new window: $is"
        $time = [InPlace]::SelectIn($shown, @("$shown\plum.txt"), $whole)
        $is = Selected
        Check ($is -eq "$shown\plum.txt") "and in an open one: $is, after $time ms"
        $time = [InPlace]::SelectIn($shown, @("$shown\apple.txt", "$shown\plum.txt"), $whole)
        $is = Selected
        Check ($is -eq "$shown\apple.txt, $shown\plum.txt") "and several: $is, after $time ms"
        # A download that has just come, and one that has just got its name.
        [IO.File]::WriteAllText("$shown\fresh $whole.txt", 'fresh')
        $time = [InPlace]::SelectIn($shown, @("$shown\fresh $whole.txt"), $whole)
        $is = Selected
        Check ($is -eq "$shown\fresh $whole.txt") "and one that has just come: $is"
        [IO.File]::WriteAllText("$shown\half $whole.part", 'half')
        Start-Sleep -Milliseconds 300
        [IO.File]::Move("$shown\half $whole.part", "$shown\ready $whole.txt")
        $time = [InPlace]::SelectIn($shown, @("$shown\ready $whole.txt"), $whole)
        $is = Selected
        Check ($is -eq "$shown\ready $whole.txt") "and one that was just renamed: $is"
        Stop-App "which showed files as $form"
    }
    # Folders such as Downloads have two names, and browsers use the one that we would not. Nothing is written there: something that is there is shown.
    $special = @('UserProfile', 'MyDocuments', 'DesktopDirectory', 'CommonDesktopDirectory', 'MyPictures', 'CommonDocuments' | ForEach-Object { [Environment]::GetFolderPath($_) } | Where-Object { $_ -and (Test-Path $_) -and [InPlace]::TwoNames($_) -and @(Get-ChildItem $_).Count -gt 1 })
    "folders with two names: $($special -join ', ')"
    Check ($special.Count -gt 0) 'there is a folder with two names'
    if ($special) {
        $at = $special[0]
        $two = @(Get-ChildItem $at | Select-Object -First 2 | ForEach-Object FullName)
        Comes 'a file in a folder with two names' (Split-Path $at -Leaf) { $script:time = [InPlace]::SelectAsBrowser($at, $two[1]) }
        $is = Selected
        Check ($time -ge 0 -and $time -lt 5000 -and $is -eq $two[1]) "named as browsers do, it is selected in a new window: $is, after $time ms"
        $time = [InPlace]::SelectAsBrowser($at, $two[0])
        $is = Selected
        Check ($time -ge 0 -and $time -lt 2000 -and $is -eq $two[0]) "and in the open one: $is, after $time ms"
        # From a folder with one name to one with two.
        GoTo $names 'names'
        GoTo $at (Split-Path $at -Leaf)
        Start-Sleep 1
        $many = (Windows-Now).Count
        $time = [InPlace]::SelectAsBrowser($at, $two[1])
        $is = Selected
        Check ($time -ge 0 -and $time -lt 2000 -and $is -eq $two[1] -and (Windows-Now).Count -eq $many) "and after going there: $is, after $time ms"
        Stop-App 'which showed files in a folder with two names'
    }
    Comes 'Win+E' 'Home' { [InPlace]::WinE() }
    Until 'it is noted that Win+E works' { (Get-ItemProperty 'HKCU:\Software\Comet').WinE -eq [int](Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion').CurrentBuild }
    Stop-App 'opened by Win+E'
    # The icon on the desktop does the first of these. Nothing in the bin is touched.
    foreach ($as in '::{645FF040-5081-101B-9F08-00AA002F954E}', 'shell:RecycleBinFolder') {
        Comes "the Recycle Bin as $as" 'Recycle Bin' { Start-Process $as }
        Shot 'in-place-bin'
        Stop-App 'opened for the Recycle Bin'
    }
    # What programs ask for by name: first as it always was, then with the switch for it.
    $asked = { param($verb, $what) $i = [Diagnostics.ProcessStartInfo]::new($what); $i.UseShellExecute = $true; $i.Verb = $verb; [Diagnostics.Process]::Start($i) | Out-Null }
    $many = (Windows-Now).Count
    foreach ($verb in 'open', 'explore') { & $asked $verb $shown }
    Start-Sleep 4
    Check ((Windows-Now).Count -eq $many) 'folders that programs ask for by name are left to Windows Explorer at first'
    @((New-Object -ComObject Shell.Application).Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    $app = $main
    Open-Page 4
    Send ' '
    Until 'their switch is on' { Test-Path -LiteralPath 'HKCU:\Software\Classes\Drive\shell\explore\command' }
    Start-Sleep 1
    Shot 'in-place-programs'
    Close-Page
    foreach ($verb in 'open', 'explore') {
        Comes "a folder with '$verb'" 'shown here' { & $asked $verb $shown }
        Stop-App "opened with '$verb'"
        Comes "a drive with '$verb'" $drive.TrimEnd('\') { & $asked $verb $drive }
        Stop-App "opened for a drive with '$verb'"
    }
    $names4 = @((New-Object -ComObject Shell.Application).NameSpace($root).ParseName('shown here').Verbs() | ForEach-Object { $_.Name })
    "    the menu of a folder: $($names4 -join ', ')"
    Check (-not ($names4 -match 'explore')) 'the hidden one is not in the menu'
    # What stays with Windows Explorer, and how our own page leaves the bin to it.
    $explorer = New-Object -ComObject Shell.Application
    $many = (Windows-Now).Count
    Start-Process explorer.exe 'shell:RecycleBinFolder'
    Start-Process explorer.exe "`"$shown`""
    Start-Process $full '--folder ::{645FF040-5081-101B-9F08-00AA002F954E}'
    Start-Sleep 5
    $names3 = @($explorer.Windows() | ForEach-Object { $_.LocationName })
    Check ($names3.Count -ge 2 -and (Windows-Now).Count -eq $many) "Windows Explorer shows what only it can, and nothing goes round in circles: $($names3 -join ', ')"
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    # The icon beside the clock, asked in the way that the taskbar does it.
    $id = (Get-CimInstance Win32_Process -Filter "Name='comet.exe'" | Where-Object CommandLine -Match '--wait').ProcessId
    Check (@($id).Count -eq 1) 'one process waits'
    $used = (Get-Counter "\Process V2(comet:$id)\Working Set - Private" -ErrorAction Ignore).CounterSamples.CookedValue
    "::notice title=Waiting beside the clock::$([Math]::Round($used / 1MB, 1)) MB, $((Get-Process -Id $id).Threads.Count) threads"
    Check ($used -gt 0 -and $used -lt 10MB) "waiting takes $([Math]::Round($used / 1MB, 1)) MB"
    # Catching Win+E in the process that waits, for a Windows that does not follow the entry.
    $entry = 'HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command'
    $noted = 'HKCU:\Software\Comet'
    function Catch-Switch($on) {
        $script:app = $main
        Open-Page 7
        Start-Sleep 1
        Send ' '
        Until "catching is switched $(if ($on) { 'on' } else { 'off' })" { [bool](Get-ItemProperty $noted).Catch -eq $on }
        Start-Sleep 1
        Shot "in-place-catch-$(if ($on) { 'on' } else { 'off' })"
        Close-Page
    }
    # One new window in front, and by which way it came.
    function By-WinE($what, $caught) {
        $many = (Windows-Now).Count
        Comes $what 'Home' { [InPlace]::WinE() }
        Start-Sleep 2
        Check ((Windows-Now).Count -eq $many + 1) "${what}: only one window"
        Check ([Native.Mouse]::GetForegroundWindow() -eq (Window)) "${what}: it is in front, and no Start menu"
        $line = (Get-CimInstance Win32_Process -Filter "ProcessId=$($app.Id)").CommandLine
        Check (($line -notmatch '--win-e') -eq $caught) "${what}: $(if ($caught) { 'caught' } else { 'by the entry' }): $line"
        Stop-App $what
    }
    # A window in which one can type.
    Add-Type -AssemblyName System.Windows.Forms
    $form = [Windows.Forms.Form]@{ Text = 'typed'; Width = 300; Height = 200; TopMost = $true }
    $box = [Windows.Forms.TextBox]@{ Dock = 'Fill'; Multiline = $true }
    $form.Controls.Add($box)
    $form.Show()
    function Serve($ms) { $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt $ms) { [Windows.Forms.Application]::DoEvents(); Start-Sleep -Milliseconds 5 } }
    function Front { [Native.Mouse]::SetForegroundWindow($form.Handle) | Out-Null; $form.Activate(); $box.Focus() | Out-Null; $box.Text = ''; Serve 500 }
    # How long 300 letters take until they are there, in ms for each.
    function Typing {
        Front
        $w = [Diagnostics.Stopwatch]::StartNew()
        foreach ($i in 1..300) { [InPlace]::Keys(0x45); [Windows.Forms.Application]::DoEvents() }
        while ($box.Text.Length -lt 300 -and $w.Elapsed.TotalSeconds -lt 10) { [Windows.Forms.Application]::DoEvents() }
        $took = $w.Elapsed.TotalMilliseconds
        Check ($box.Text -eq 'e' * 300) "all letters arrive: $($box.Text.Length)"
        $took / 300
    }
    $without = @(1..3 | ForEach-Object { Typing | Where-Object { $_ -is [double] } } | Sort-Object)[1]
    Catch-Switch $true
    $with = @(1..3 | ForEach-Object { Typing | Where-Object { $_ -is [double] } } | Sort-Object)[1]
    $usedNow = (Get-Counter "\Process V2(comet:$id)\Working Set - Private" -ErrorAction Ignore).CounterSamples.CookedValue
    "::notice title=Catching Win+E::a letter takes $($with.ToString('0.000')) ms with it and $($without.ToString('0.000')) ms without; waiting takes $([Math]::Round($usedNow / 1MB, 2)) MB with it and $([Math]::Round($used / 1MB, 2)) MB before"
    Check ($with - $without -lt 1) 'typing is not slower in a way that one could notice'
    Check ($usedNow -gt 0 -and $usedNow -lt 10MB) 'and little memory is used'
    Remove-ItemProperty $noted WinE
    By-WinE 'Win+E with the entry and caught' $true
    Check (-not (Get-ItemProperty $noted).WinE) 'it is not noted that Windows follows the entry'
    # An entry that Windows follows, but which leads elsewhere: only catching can open our window now.
    $line = (Get-ItemProperty $entry).'(default)'
    Set-ItemProperty $entry '(default)' "`"$env:SystemRoot\System32\charmap.exe`""
    Front
    By-WinE 'Win+E with an entry of another program' $true
    Check (-not (Get-Process charmap -ErrorAction Ignore)) 'and that one is not started'
    Serve 500
    Check ($box.Text -eq '') "no letter arrived in the window that was in front: '$($box.Text)'"
    # The window that came saw that Win+E belongs to another program by now, and leaves it to that one.
    Until 'catching ends' { -not (Get-ItemProperty $noted).Catch }
    Start-Sleep 1
    $many = (Windows-Now).Count
    [InPlace]::WinE()
    Until 'Win+E is left to the other program' { [bool](Get-Process charmap -ErrorAction Ignore) }
    Check ((Windows-Now).Count -eq $many) 'and nothing of ours opens'
    Get-Process charmap -ErrorAction Ignore | Stop-Process
    Set-ItemProperty $entry '(default)' $line
    Catch-Switch $true
    # What else can be done with these keys goes on.
    Front
    $many = (Windows-Now).Count
    [InPlace]::Keys(0x5B, 0x52)
    Until 'Win+R opens its box' { [Native.Mouse]::FindWindowW('#32770', 'Run') -ne 0 }
    Send '{ESC}'
    [InPlace]::Keys(0x11, 0x5B, 0x45)
    Start-Sleep 2
    Check ((Windows-Now).Count -eq $many) 'Ctrl+Win+E opens nothing of ours'
    Get-Process charmap -ErrorAction Ignore | Stop-Process
    [InPlace]::Keys(0x5B, 0x44)
    Start-Sleep 1
    Check ([Native.Mouse]::GetForegroundWindow() -ne $form.Handle) 'Win+D shows the desktop'
    [InPlace]::Keys(0x5B, 0x44)
    Start-Sleep 1
    # Windows stops showing keys to somebody who does not answer. Opening the page sets that right.
    $waits = Get-Process -Id $id
    [InPlace]::NtSuspendProcess($waits.Handle) | Out-Null
    Front
    foreach ($i in 1..15) { [InPlace]::Keys(0x58); Serve 400; $pulse.at = [DateTime]::UtcNow }
    [InPlace]::NtResumeProcess($waits.Handle) | Out-Null
    Start-Sleep 1
    "    $($box.Text.Length) of 15 letters came while it did not answer"
    $script:app = $main
    Open-Page 7
    Start-Sleep 3
    Shot 'in-place-catch-again'
    Close-Page
    By-WinE 'Win+E after it did not answer for a while' $true
    # Without it, everything is as before.
    Catch-Switch $false
    By-WinE 'Win+E, no longer caught' $false
    Catch-Switch $true
    $form.Close()
    Comes 'a click beside the clock' 'Home' { [Native.Mouse]::PostMessageW((Waiting), 0x8001, 0, 0x400) | Out-Null }
    Stop-App 'opened beside the clock'
    # A real click lets this process come to the front, a message does not.
    [Native.Mouse]::SetForegroundWindow((Waiting)) | Out-Null
    $middle = 400 + (400 -shl 16)
    [Native.Mouse]::PostMessageW((Waiting), 0x8001, $middle, 0x7B) | Out-Null
    Start-Sleep 1
    Shot 'in-place-clock-menu'
    Send '{DOWN}'
    Send '{DOWN}'
    Send '{ENTER}'
    Until 'Quit ends it' { (Waiting) -eq 0 }
    $app = $main
    By-WinE 'Win+E when nothing waits any more' $false
    # Everything off again, from the window that was there from the beginning.
    $app = $main
    Open-Page 1
    Send ' '
    Start-Sleep 2
    Shot 'in-place-real-off'
    Close-Page
    Stop-App 'at the end'
    $now = Registry $places
    Check (($now -join "`n") -eq ($was -join "`n")) "the registry is as it was before: $(@(Compare-Object $was $now) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" })"
    Check ($was.Count -gt 3) 'and there was something to compare'
    Start-Process $shown
    Start-Sleep 3
    Check (@($explorer.Windows() | ForEach-Object { $_.LocationName }) -contains 'shown here' -and (Windows-Now).Count -eq 0) 'folders open in Windows Explorer again'
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    Start-Process 'shell:RecycleBinFolder'
    Start-Sleep 3
    Check (@($explorer.Windows()).Count -gt 0 -and (Windows-Now).Count -eq 0) 'and the Recycle Bin'
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    [InPlace]::WinE()
    Start-Sleep 3
    Check (@($explorer.Windows()).Count -gt 0 -and (Windows-Now).Count -eq 0) 'and so does Win+E'
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    Remove-Item 'HKCU:\Software\Classes\Drive\shell\other' -Recurse
    reg delete 'HKCU\Software\Classes\Drive\shell' /ve /f | Out-Null
    # Windows that Windows started had the usual settings, which were not there before.
    if (-not $usual) { Remove-Item "$env:LOCALAPPDATA/Comet" -Recurse -ErrorAction Ignore }
}
$settingsBefore | Set-Content $settings -NoNewline
$wrongInPlace = $wrong
$wrong = $null
