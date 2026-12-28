# Finds out what Windows does with entries that name another program for folders and Win+E, before anything is built on it.
# It checks nothing of ours and never fails. Runs only when a commit message contains [look windows], and only on the machines of
# GitHub, which are thrown away afterwards: it writes into the registry of whoever runs it.
$ErrorActionPreference = 'Continue'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub.' }
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
function Say($what) { Write-Host $what }
function Part($what) { Write-Host "`n=== $what" }
$root = Join-Path ([IO.Path]::GetTempPath()) "in-place-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
$folder = "$root\Una cartella è"
New-Item -ItemType Directory $folder | Out-Null
[IO.File]::WriteAllText("$folder\file uno.txt", 'one'); [IO.File]::WriteAllText("$folder\file due.txt", 'two')
Compress-Archive "$folder\file uno.txt" "$root\packed.zip"
$log = "$root\log.txt"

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
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr idl, uint i, out uint o);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr idl, uint n, IntPtr all, uint flags);
    [DllImport("user32.dll")] static extern void keybd_event(byte k, byte s, uint f, UIntPtr e);
    static T Sta<T>(Func<T> f) { T r = default(T); var t = new Thread(() => { r = f(); }); t.SetApartmentState(ApartmentState.STA); t.Start(); if (!t.Join(20000)) return default(T); return r; }
    public static string Run(string verb, string file) {
        return Sta(() => { var i = new Info { mask = 0x500, verb = verb, file = file, show = 1 }; i.cb = Marshal.SizeOf(i); bool ok = ShellExecuteExW(ref i); return ok ? "taken" : "refused " + Marshal.GetLastWin32Error(); }) ?? "no answer";
    }
    public static string Select(string file) {
        return Sta(() => { IntPtr idl; uint o; int r = SHParseDisplayName(file, IntPtr.Zero, out idl, 0, out o); if (r != 0) return "not found"; var w = System.Diagnostics.Stopwatch.StartNew(); r = SHOpenFolderAndSelectItems(idl, 0, IntPtr.Zero, 0); return "0x" + r.ToString("x8") + " after " + w.ElapsedMilliseconds + " ms"; }) ?? "no answer";
    }
    public static void WinE() { keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }
}
'@
$shell = New-Object -ComObject Shell.Application
function Windows { @($shell.Windows() | ForEach-Object { $_ }) }
function CloseAll { Windows | ForEach-Object { try { $_.Quit() } catch { } }; Start-Sleep -Milliseconds 600 }
# Does something, and says who came: the stand-in, with its command line, or Windows Explorer, with where it is and what is selected.
function Try-It($what, [scriptblock]$do) {
    Remove-Item $log -ErrorAction Ignore
    $said = & $do
    $until = [DateTime]::Now.AddSeconds(5)
    while ([DateTime]::Now -lt $until -and -not (Test-Path $log) -and -not (Windows).Count) { Start-Sleep -Milliseconds 100 }
    Start-Sleep -Milliseconds 700
    $who = @()
    if (Test-Path $log) { $who += [IO.File]::ReadAllLines($log) | ForEach-Object { "STAND-IN $($_.Replace($root, '...'))" } }
    $who += Windows | ForEach-Object { $s = try { @($_.Document.SelectedItems() | ForEach-Object Name) -join ', ' } catch { '?' }; "EXPLORER at $(([string]$_.LocationURL).Substring(0, [Math]::Min(90, ([string]$_.LocationURL).Length))) '$($_.LocationName)', selected: $s" }
    Say "  ${what}: $said -> $(if ($who) { $who -join ' | ' } else { 'NOTHING CAME' })"
    CloseAll
}
function Routes {
    Try-It 'usual verb, folder' { [Sh]::Run($null, $folder) }
    Try-It '"open", folder' { [Sh]::Run('open', $folder) }
    Try-It '"explore", folder' { [Sh]::Run('explore', $folder) }
    Try-It 'usual verb, drive' { [Sh]::Run($null, 'C:\') }
    Try-It '"open", drive' { [Sh]::Run('open', 'C:\') }
    Try-It 'as in Explorer, folder' { $shell.NameSpace($root).ParseName((Split-Path $folder -Leaf)).InvokeVerb() }
    Try-It 'cmd start' { cmd /c start '""' "$folder" }
    Try-It 'explorer.exe folder' { Start-Process explorer.exe "`"$folder`"" }
    Try-It 'explorer.exe /select' { Start-Process explorer.exe "/select,`"$folder\file due.txt`"" }
    Try-It 'explorer.exe alone' { Start-Process explorer.exe }
    Try-It 'open folder and select' { [Sh]::Select("$folder\file due.txt") }
    Try-It 'Shell.Application Open' { $shell.Open($folder) }
    Try-It 'Shell.Application Explore' { $shell.Explore($folder) }
    Try-It 'network folder' { [Sh]::Run($null, '\\localhost\C$\Windows') }
    Try-It 'network computer' { [Sh]::Run($null, '\\localhost') }
    Try-It 'Control Panel' { [Sh]::Run($null, 'shell:ControlPanelFolder') }
    Try-It 'This PC' { [Sh]::Run($null, 'shell:MyComputerFolder') }
    Try-It 'Recycle Bin' { [Sh]::Run($null, 'shell:RecycleBinFolder') }
    Try-It 'shell:Downloads' { [Sh]::Run($null, 'shell:Downloads') }
    Try-It 'ZIP file' { [Sh]::Run($null, "$root\packed.zip") }
}
$classes = 'HKCU:\Software\Classes'
function Put($key, $command, [switch]$delegate) {
    New-Item "$classes\$key\command" -Force | Out-Null
    Set-Item -LiteralPath "$classes\$key\command" $command
    if ($delegate) { New-ItemProperty -LiteralPath "$classes\$key\command" DelegateExecute -Value '' -Force | Out-Null }
}
function Clean { foreach ($k in 'Directory', 'Drive', 'Folder', 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}') { Remove-Item -LiteralPath "$classes\$k" -Recurse -Force -ErrorAction Ignore }; Start-Sleep -Milliseconds 500 }

Part 'What it is'
$v = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
Say "$($v.ProductName) $($v.DisplayVersion) build $($v.CurrentBuild).$($v.UBR); explorer runs: $(@(Get-Process explorer -ErrorAction Ignore).Count)"
foreach ($k in 'Directory\shell', 'Drive\shell', 'Folder\shell') {
    Say "  ${k}: usual '$((Get-ItemProperty "Registry::HKEY_CLASSES_ROOT\$k" -ErrorAction Ignore).'(default)')', in it: $((Get-ChildItem "Registry::HKEY_CLASSES_ROOT\$k" -ErrorAction Ignore).PSChildName -join ', '); of this user: $(Test-Path "$classes\$k")"
}
$e = 'Registry::HKEY_CLASSES_ROOT\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command'
Say "  Win+E: $((Get-ItemProperty $e -ErrorAction Ignore) | Out-String)"

Part 'As it is'
CloseAll
Routes
Try-It 'Win+E' { [Sh]::WinE() }

Part 'A: a verb of our own that is the usual one'
foreach ($k in 'Directory', 'Drive') { Put "$k\shell\comet" "`"$stub`" A `"%1`""; Set-Item -LiteralPath "$classes\$k\shell" 'comet' }
Routes
Clean

Part 'B: "open" is ours for folders and drives'
foreach ($k in 'Directory', 'Drive') { Put "$k\shell\open" "`"$stub`" B `"%1`""; Set-Item -LiteralPath "$classes\$k\shell" 'open' }
Routes
Clean

Part 'C: "open" of everything that is a folder'
Put 'Folder\shell\open' "`"$stub`" C `"%1`"" -delegate
Routes
Clean

Part 'Win+E'
$key = 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow'
Put $key "`"$stub`" E" -delegate
Try-It 'Win+E, entry of this user' { [Sh]::WinE() }
Try-It 'Win+E again' { [Sh]::WinE() }
Try-It 'explorer.exe alone' { Start-Process explorer.exe }
Clean
Try-It 'Win+E, entry gone' { [Sh]::WinE() }

Part 'Left as it was'
foreach ($k in 'Directory', 'Drive', 'Folder') { Say "  ${k}: $(Test-Path "$classes\$k")" }
Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction Ignore
exit 0
