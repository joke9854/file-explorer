# Finds out whether an entry for this person alone can have the icon of the Recycle Bin on the desktop open another program, by which verb, and
# what Defender thinks of it, before anything is built on it. It checks nothing of ours and never fails. Runs only when a commit message contains
# [look bin], and only on the machines of GitHub, which are thrown away afterwards: it writes into the registry of whoever runs it.
# The bin itself is only opened and looked at: nothing is put into it, restored or emptied.
$ErrorActionPreference = 'Continue'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub.' }
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
function Say($what) { Write-Host $what }
function Part($what) { Write-Host "`n=== $what" }
$root = Join-Path ([IO.Path]::GetTempPath()) "bin-entry-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory $root, out -Force | Out-Null
$log = "$root\log.txt"
$bin = '::{645FF040-5081-101B-9F08-00AA002F954E}'
$clsid = 'CLSID\{645FF040-5081-101B-9F08-00AA002F954E}'
$mine = "HKCU:\Software\Classes\$clsid"

# Writes down how it was called, and nothing else.
$code = @'
using System; using System.IO; using System.Runtime.InteropServices; using System.Text;
class Stub {
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode)] static extern IntPtr GetCommandLineW();
    static void Main() { using (var f = new FileStream(@"LOG", FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) { var b = Encoding.UTF8.GetBytes(Marshal.PtrToStringUni(GetCommandLineW()) + "\n"); f.Write(b, 0, b.Length); } }
}
'@.Replace('LOG', $log)
[IO.File]::WriteAllText("$root\stub.cs", $code, [Text.UTF8Encoding]::new($true))
$stub = "$root\stub.exe"
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /target:winexe "/out:$stub" "$root\stub.cs" | Out-Host
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Sh {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)]
    struct Info { public int cb; public uint mask; public IntPtr hwnd; public string verb, file, args, dir; public int show; public IntPtr inst, idl; public string cls; public IntPtr key; public uint hot; public IntPtr icon, process; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool ShellExecuteExW(ref Info i);
    [DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
    [DllImport("user32.dll")] public static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
    public static string Run(string verb, string file) {
        string said = "no answer";
        var t = new Thread(() => { var i = new Info { mask = 0x500, verb = verb, file = file, show = 1 }; i.cb = Marshal.SizeOf(i); said = ShellExecuteExW(ref i) ? "taken" : "refused " + Marshal.GetLastWin32Error(); });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(20000); return said;
    }
}
'@
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes, WindowsBase, System.Drawing, System.Windows.Forms
function Shot($name) {
    $s = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $p = [Drawing.Bitmap]::new($s.Width, $s.Height)
    [Drawing.Graphics]::FromImage($p).CopyFromScreen(0, 0, 0, 0, $p.Size)
    $p.Save("$PWD/out/$name.png")
}
$shell = New-Object -ComObject Shell.Application
function Windows { @($shell.Windows() | ForEach-Object { $_ }) }
function CloseAll {
    Windows | ForEach-Object { try { $_.Quit() } catch { } }
    Get-Process comet -ErrorAction Ignore | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    Start-Sleep -Milliseconds 800
    Get-Process comet -ErrorAction Ignore | Stop-Process -Force
}

# The icon on the desktop, as tools for people who cannot see find it. Nothing is clicked unless it lies open at that place.
function Icon {
    $shell.MinimizeAll(); Start-Sleep -Milliseconds 900
    $name = $shell.NameSpace($bin).Title
    $is = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)
    $item = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ControlTypeProperty, [Windows.Automation.ControlType]::ListItem)
    $found = $null
    foreach ($top in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', [Windows.Automation.Condition]::TrueCondition)) {
        if ($top.Current.ClassName -notin 'Progman', 'WorkerW') { continue }
        $found = $top.FindFirst('Descendants', [Windows.Automation.AndCondition]::new($is, $item))
        if ($found) { break }
    }
    if (-not $found) { return $null }
    $r = $found.Current.BoundingRectangle
    $at = [Windows.Point]::new($r.X + $r.Width / 2, $r.Y + $r.Height / 3)
    $there = [Windows.Automation.AutomationElement]::FromPoint($at)
    if ($there.Current.Name -ne $name) { Say "  at the place of the icon lies '$($there.Current.Name)'"; return $null }
    $at
}
function Double-Click { $at = Icon; if (-not $at) { return 'NO ICON' }; [Sh]::SetCursorPos($at.X, $at.Y) | Out-Null; Start-Sleep -Milliseconds 200; foreach ($i in 1, 2) { foreach ($f in 2, 4) { [Sh]::mouse_event($f, 0, 0, 0, [UIntPtr]::Zero) }; Start-Sleep -Milliseconds 60 }; 'clicked' }
function Enter-Key { $at = Icon; if (-not $at) { return 'NO ICON' }; [Sh]::SetCursorPos($at.X, $at.Y) | Out-Null; foreach ($f in 2, 4) { [Sh]::mouse_event($f, 0, 0, 0, [UIntPtr]::Zero) }; Start-Sleep -Milliseconds 700; foreach ($f in 0, 2) { [Sh]::keybd_event(13, 0, $f, [UIntPtr]::Zero) }; 'pressed' }

# Does something, and says who came.
function Try-It($what, [scriptblock]$do, $shot) {
    Remove-Item $log -ErrorAction Ignore
    $said = & $do
    $until = [DateTime]::Now.AddSeconds(6)
    while ([DateTime]::Now -lt $until -and -not (Test-Path $log) -and -not (Windows).Count -and -not (Get-Process comet -ErrorAction Ignore)) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 1200
    $who = @()
    if (Test-Path $log) { $who += [IO.File]::ReadAllLines($log) | ForEach-Object { "STAND-IN $($_.Replace($root, '...'))" } }
    $who += Windows | ForEach-Object { "EXPLORER '$($_.LocationName)'" }
    $who += Get-Process comet -ErrorAction Ignore | Where-Object MainWindowHandle -NE 0 | ForEach-Object { "COMET '$($_.MainWindowTitle)'" }
    if ($shot) { Shot $shot }
    Say "  ${what}: $said -> $(if ($who) { $who -join ' | ' } else { 'NOTHING CAME' })"
    CloseAll
}
function Routes {
    Try-It 'double click on the icon' { Double-Click }
    Try-It 'Enter on the icon' { Enter-Key }
    Try-It 'usual verb' { [Sh]::Run($null, $bin) }
    Try-It '"open"' { [Sh]::Run('open', $bin) }
    Try-It 'shell:RecycleBinFolder' { [Sh]::Run($null, 'shell:RecycleBinFolder') }
    # How Comet leaves the bin to Windows.
    Try-It 'explorer.exe shell:RecycleBinFolder' { Start-Process explorer.exe 'shell:RecycleBinFolder' }
    Try-It "explorer.exe $bin" { Start-Process explorer.exe $bin }
    Try-It 'explorer.exe /e' { Start-Process explorer.exe "/e,$bin" }
    Menu
}
function Menu {
    $verbs = $shell.NameSpace(0).ParseName($bin).Verbs() | ForEach-Object { $_.Name.Replace('&', '') } | Where-Object { $_ }
    Say "  its menu: $($verbs -join ', ')"
}
function Put($verb, $command, [switch]$usual, [switch]$delegate) {
    New-Item "$mine\shell\$verb\command" -Force | Out-Null
    Set-Item -LiteralPath "$mine\shell\$verb\command" $command
    if ($delegate) { New-ItemProperty -LiteralPath "$mine\shell\$verb\command" DelegateExecute -Value '' -Force | Out-Null }
    if ($usual) { Set-Item -LiteralPath "$mine\shell" $verb }
    Start-Sleep -Milliseconds 700
}
# Only what this script made: before it there was nothing, which is looked at below.
function Clean { Remove-Item -LiteralPath "$mine\shell" -Recurse -Force -ErrorAction Ignore; Start-Sleep -Milliseconds 700 }

Part 'What it is'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Say "$($v.ProductName) $($v.DisplayVersion) build $($v.CurrentBuild).$($v.UBR)"
Say "  of this person before: $(Test-Path -LiteralPath $mine)"
if (Test-Path -LiteralPath "$mine\shell") { throw 'There is something already' }
reg query "HKLM\Software\Classes\$clsid" /s | Where-Object { $_ } | ForEach-Object { Say "    $_" }

Part 'As it is'
CloseAll
Routes
Icon | Out-Null
Shot 'desktop-before'

Part 'A: a verb of our own that is the usual one, without a path'
Put comet "`"$stub`" A" -usual
Routes
Clean
Part 'B: the same with a path'
Put comet "`"$stub`" B `"%1`"" -usual
Routes
Clean
Part 'C: "open" is ours, and nothing says what is usual'
Put open "`"$stub`" C"
Routes
Clean
Part 'D: "open" is ours and the usual one'
Put open "`"$stub`" D" -usual
Routes
Icon | Out-Null
Shot 'desktop-with-entry'
Clean
Part 'E: "open" is ours, and says that nobody else is asked'
Put open "`"$stub`" E" -delegate
Routes
Clean
Part 'Without it again'
Routes

Part 'Comet itself, with Defender looking'
cargo build --release --locked
if (-not $LASTEXITCODE) {
    # These machines have it switched off, and leave out the whole drive.
    $p = Get-MpPreference
    Say "  before: watching is off: $($p.DisableRealtimeMonitoring); left out: $($p.ExclusionPath -join ', ')"
    foreach ($e in $p.ExclusionPath) { Remove-MpPreference -ExclusionPath $e -ErrorAction Continue }
    Set-MpPreference -DisableRealtimeMonitoring $false -DisableBehaviorMonitoring $false -DisableScriptScanning $false -DisableIOAVProtection $false
    Update-MpSignature -ErrorAction Continue
    Start-Sleep 15
    $s = Get-MpComputerStatus
    $works = $s.RealTimeProtectionEnabled -and $s.BehaviorMonitorEnabled
    Say "  now: watching $($s.RealTimeProtectionEnabled), behaviour $($s.BehaviorMonitorEnabled), signatures $($s.AntivirusSignatureVersion) of $($s.AntivirusSignatureLastUpdated); left out: $((Get-MpPreference).ExclusionPath -join ', ')"
    if (-not $works) { Say '  DEFENDER DOES NOT WATCH, so what follows says nothing about it' }
    $since = Get-Date
    $there = New-Item -ItemType Directory "$env:LOCALAPPDATA\Programs\CometTrial" -Force
    Copy-Item target/release/comet.exe $there
    $exe = "$there\comet.exe"
    foreach ($verb in 'comet', 'open') {
        # Comet does not know the bin as what to start with yet, so its settings say it.
        [IO.File]::WriteAllText("$root\settings.txt", "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nstart tabs`nshown 0`ntab 0.5 0`npane list deleted down - - - - :bin`n")
        Put $verb "`"$exe`" --settings `"$root\settings.txt`"" -usual
        Say "  as '$verb':"
        Try-It 'double click on the icon' { Double-Click } "comet-by-$verb"
        Try-It 'explorer.exe shell:RecycleBinFolder' { Start-Process explorer.exe 'shell:RecycleBinFolder' }
        Menu
        Start-Sleep 20
        Say "  entry still there: $(Test-Path -LiteralPath "$mine\shell\$verb\command"), program still there: $(Test-Path $exe)"
        Clean
    }
    Put comet "`"$exe`" --settings `"$root\settings.txt`"" -usual
    Start-MpScan -ScanType QuickScan -ErrorAction Continue
    Say "  after a quick scan, entry still there: $(Test-Path -LiteralPath "$mine\shell\comet\command"), program still there: $(Test-Path $exe)"
    Clean
    $found = @(Get-MpThreatDetection -ErrorAction Ignore | Where-Object InitialDetectionTime -GE $since)
    Say "  found by Defender: $($found.Count)"
    $found | Format-List | Out-String | Write-Host
    Get-WinEvent -FilterHashtable @{ LogName = 'Microsoft-Windows-Windows Defender/Operational'; StartTime = $since } -ErrorAction Ignore |
        Where-Object Id -In 1006, 1007, 1015, 1116, 1117, 1121, 1122 | ForEach-Object { Say "  event $($_.Id): $($_.Message)" }
}
Icon | Out-Null
Shot 'desktop-after'
Say "`nleft behind in the registry: $(Test-Path -LiteralPath "$mine\shell")"
exit 0
