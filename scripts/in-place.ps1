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
    static T Sta<T>(Func<T> f, int most = 20000) { T r = default(T); var t = new Thread(() => { r = f(); }); t.SetApartmentState(ApartmentState.STA); t.Start(); if (!t.Join(most)) return default(T); return r; }
    public static string Run(string verb, string file) {
        return Sta(() => { var i = new Info { mask = 0x500, verb = verb, file = file, show = 1 }; i.cb = Marshal.SizeOf(i); bool ok = ShellExecuteExW(ref i); return ok ? "taken" : "refused " + Marshal.GetLastWin32Error(); }) ?? "no answer";
    }
    public static string Select(string file, int most = 20000) {
        return Sta(() => { IntPtr idl; uint o; int r = SHParseDisplayName(file, IntPtr.Zero, out idl, 0, out o); if (r != 0) return "not found"; var w = System.Diagnostics.Stopwatch.StartNew(); r = SHOpenFolderAndSelectItems(idl, 0, IntPtr.Zero, 0); return "0x" + r.ToString("x8") + " after " + w.ElapsedMilliseconds + " ms"; }, most) ?? "no answer";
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

# What was found out in b90449c is in PLAN.md; these parts run again with $env:ALL.
if ($env:ALL) {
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
}

if ($env:ALL) {
Part 'D: a window that Windows can find, and what it is asked'
# A window that tells Windows which folder it shows, and writes down everything it is asked for.
$code = @"
using System; using System.Collections.Generic; using System.IO; using System.Runtime.InteropServices; using System.Text; using System.Windows.Forms;
[ComImport, Guid("85CB6900-4D95-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
interface IShellWindows {
    int Count { get; } [return: MarshalAs(UnmanagedType.IDispatch)] object Item(object index); [return: MarshalAs(UnmanagedType.IUnknown)] object _NewEnum();
    void Register([MarshalAs(UnmanagedType.IDispatch)] object what, int window, int kind, out int cookie);
    void RegisterPending(int thread, ref object place, ref object root, int kind, out int cookie);
    void Revoke(int cookie); void OnNavigate(int cookie, ref object place); void OnActivated(int cookie, bool active);
    [return: MarshalAs(UnmanagedType.IDispatch)] object FindWindowSW(ref object place, ref object root, int kind, out int window, int how);
}
[ComImport, Guid("6D5140C1-7436-11CE-8034-00AA006009FA"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IServiceProvider { [PreserveSig] int QueryService(ref Guid service, ref Guid face, out IntPtr found); }
[ComImport, Guid("000214E2-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IShellBrowser {
    [PreserveSig] int GetWindow(out IntPtr w); [PreserveSig] int ContextSensitiveHelp(bool on); [PreserveSig] int InsertMenusSB(IntPtr a, IntPtr b); [PreserveSig] int SetMenuSB(IntPtr a, IntPtr b, IntPtr c);
    [PreserveSig] int RemoveMenusSB(IntPtr a); [PreserveSig] int SetStatusTextSB(IntPtr a); [PreserveSig] int EnableModelessSB(bool a); [PreserveSig] int TranslateAcceleratorSB(IntPtr a, ushort b);
    [PreserveSig] int BrowseObject(IntPtr idl, uint flags); [PreserveSig] int GetViewStateStream(uint a, IntPtr b); [PreserveSig] int GetControlWindow(uint a, out IntPtr b);
    [PreserveSig] int SendControlMsg(uint a, uint b, IntPtr c, IntPtr d, IntPtr e); [PreserveSig] int QueryActiveShellView([MarshalAs(UnmanagedType.Interface)] out IShellView v);
}
[ComImport, Guid("000214E3-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IShellView {
    [PreserveSig] int GetWindow(out IntPtr w); [PreserveSig] int ContextSensitiveHelp(bool on); [PreserveSig] int TranslateAccelerator(IntPtr m); [PreserveSig] int EnableModeless(bool a); [PreserveSig] int UIActivate(uint a); [PreserveSig] int Refresh();
    [PreserveSig] int CreateViewWindow(IntPtr a, IntPtr b, IntPtr c, IntPtr d, IntPtr e); [PreserveSig] int DestroyViewWindow(); [PreserveSig] int GetCurrentInfo(IntPtr a); [PreserveSig] int AddPropertySheetPages(uint a, IntPtr b, IntPtr c); [PreserveSig] int SaveViewState();
    [PreserveSig] int SelectItem(IntPtr child, uint flags); [PreserveSig] int GetItemObject(uint a, ref Guid b, out IntPtr c);
}
[ComImport, Guid("0002DF05-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
interface IWebBrowserApp {
    [PreserveSig] int W_GoBack(); [PreserveSig] int W_GoForward(); [PreserveSig] int W_GoHome(); [PreserveSig] int W_GoSearch(); [PreserveSig] int W_Navigate(IntPtr a, IntPtr b, IntPtr c, IntPtr d, IntPtr e); [PreserveSig] int W_Refresh(); [PreserveSig] int W_Refresh2(IntPtr a); [PreserveSig] int W_Stop(); [PreserveSig] int W_Application(IntPtr a); [PreserveSig] int W_Parent(IntPtr a); [PreserveSig] int W_Container(IntPtr a); [PreserveSig] int W_Document(IntPtr a); [PreserveSig] int W_TopLevelContainer(IntPtr a); [PreserveSig] int W_Type(IntPtr a); [PreserveSig] int W_Left(IntPtr a); [PreserveSig] int W_SetLeft(int a); [PreserveSig] int W_Top(IntPtr a); [PreserveSig] int W_SetTop(int a); [PreserveSig] int W_Width(IntPtr a); [PreserveSig] int W_SetWidth(int a); [PreserveSig] int W_Height(IntPtr a); [PreserveSig] int W_SetHeight(int a); [PreserveSig] int W_LocationName(IntPtr a); [PreserveSig] int W_LocationURL(IntPtr a); [PreserveSig] int W_Busy(IntPtr a); [PreserveSig] int W_Quit(); [PreserveSig] int W_ClientToWindow(IntPtr a, IntPtr b); [PreserveSig] int W_PutProperty(IntPtr a, IntPtr b); [PreserveSig] int W_GetProperty(IntPtr a, IntPtr b); [PreserveSig] int W_Name(IntPtr a); [PreserveSig] int W_HWND(out IntPtr a); [PreserveSig] int W_FullName(IntPtr a); [PreserveSig] int W_Path(IntPtr a); [PreserveSig] int W_Visible(IntPtr a); [PreserveSig] int W_SetVisible(short a); [PreserveSig] int W_StatusBar(IntPtr a); [PreserveSig] int W_SetStatusBar(short a); [PreserveSig] int W_StatusText(IntPtr a); [PreserveSig] int W_SetStatusText(IntPtr a); [PreserveSig] int W_ToolBar(IntPtr a); [PreserveSig] int W_SetToolBar(int a); [PreserveSig] int W_MenuBar(IntPtr a); [PreserveSig] int W_SetMenuBar(short a); [PreserveSig] int W_FullScreen(IntPtr a); [PreserveSig] int W_SetFullScreen(short a);
}
static class Log { public static void Line(string s) { using (var f = new FileStream(@"LOG", FileMode.Append, FileAccess.Write, FileShare.ReadWrite)) { var b = Encoding.UTF8.GetBytes(DateTime.Now.ToString("ss.fff ") + s + "\n"); f.Write(b, 0, b.Length); } } }
[ComVisible(true), ClassInterface(ClassInterfaceType.AutoDispatch)]
public class Seen : ICustomQueryInterface, IServiceProvider, IShellBrowser, IShellView, IWebBrowserApp {
    public IntPtr W; public static bool Known;
    const int No = unchecked((int)0x80004001);
    int IWebBrowserApp.W_GoBack() { Log.Line("web W_GoBack"); return No; } int IWebBrowserApp.W_GoForward() { Log.Line("web W_GoForward"); return No; } int IWebBrowserApp.W_GoHome() { Log.Line("web W_GoHome"); return No; } int IWebBrowserApp.W_GoSearch() { Log.Line("web W_GoSearch"); return No; } int IWebBrowserApp.W_Navigate(IntPtr a, IntPtr b, IntPtr c, IntPtr d, IntPtr e) { Log.Line("web W_Navigate"); return No; } int IWebBrowserApp.W_Refresh() { Log.Line("web W_Refresh"); return No; } int IWebBrowserApp.W_Refresh2(IntPtr a) { Log.Line("web W_Refresh2"); return No; } int IWebBrowserApp.W_Stop() { Log.Line("web W_Stop"); return No; } int IWebBrowserApp.W_Application(IntPtr a) { Log.Line("web W_Application"); return No; } int IWebBrowserApp.W_Parent(IntPtr a) { Log.Line("web W_Parent"); return No; } int IWebBrowserApp.W_Container(IntPtr a) { Log.Line("web W_Container"); return No; } int IWebBrowserApp.W_Document(IntPtr a) { Log.Line("web W_Document"); Marshal.WriteIntPtr(a, Marshal.GetIDispatchForObject(new Page { S = this })); return 0; } int IWebBrowserApp.W_TopLevelContainer(IntPtr a) { Log.Line("web W_TopLevelContainer"); return No; } int IWebBrowserApp.W_Type(IntPtr a) { Log.Line("web W_Type"); return No; } int IWebBrowserApp.W_Left(IntPtr a) { Log.Line("web W_Left"); return No; } int IWebBrowserApp.W_SetLeft(int a) { Log.Line("web W_SetLeft"); return No; } int IWebBrowserApp.W_Top(IntPtr a) { Log.Line("web W_Top"); return No; } int IWebBrowserApp.W_SetTop(int a) { Log.Line("web W_SetTop"); return No; } int IWebBrowserApp.W_Width(IntPtr a) { Log.Line("web W_Width"); return No; } int IWebBrowserApp.W_SetWidth(int a) { Log.Line("web W_SetWidth"); return No; } int IWebBrowserApp.W_Height(IntPtr a) { Log.Line("web W_Height"); return No; } int IWebBrowserApp.W_SetHeight(int a) { Log.Line("web W_SetHeight"); return No; } int IWebBrowserApp.W_LocationName(IntPtr a) { Log.Line("web W_LocationName"); return No; } int IWebBrowserApp.W_LocationURL(IntPtr a) { Log.Line("web W_LocationURL"); return No; } int IWebBrowserApp.W_Busy(IntPtr a) { Log.Line("web W_Busy"); Marshal.WriteInt16(a, (short)0); return 0; } int IWebBrowserApp.W_Quit() { Log.Line("web W_Quit"); return No; } int IWebBrowserApp.W_ClientToWindow(IntPtr a, IntPtr b) { Log.Line("web W_ClientToWindow"); return No; } int IWebBrowserApp.W_PutProperty(IntPtr a, IntPtr b) { Log.Line("web W_PutProperty"); return No; } int IWebBrowserApp.W_GetProperty(IntPtr a, IntPtr b) { Log.Line("web W_GetProperty"); return No; } int IWebBrowserApp.W_Name(IntPtr a) { Log.Line("web W_Name"); return No; } int IWebBrowserApp.W_HWND(out IntPtr a) { Log.Line("web W_HWND"); a = W; return 0; } int IWebBrowserApp.W_FullName(IntPtr a) { Log.Line("web W_FullName"); return No; } int IWebBrowserApp.W_Path(IntPtr a) { Log.Line("web W_Path"); return No; } int IWebBrowserApp.W_Visible(IntPtr a) { Log.Line("web W_Visible"); Marshal.WriteInt16(a, (short)-1); return 0; } int IWebBrowserApp.W_SetVisible(short a) { Log.Line("web W_SetVisible"); return No; } int IWebBrowserApp.W_StatusBar(IntPtr a) { Log.Line("web W_StatusBar"); return No; } int IWebBrowserApp.W_SetStatusBar(short a) { Log.Line("web W_SetStatusBar"); return No; } int IWebBrowserApp.W_StatusText(IntPtr a) { Log.Line("web W_StatusText"); return No; } int IWebBrowserApp.W_SetStatusText(IntPtr a) { Log.Line("web W_SetStatusText"); return No; } int IWebBrowserApp.W_ToolBar(IntPtr a) { Log.Line("web W_ToolBar"); return No; } int IWebBrowserApp.W_SetToolBar(int a) { Log.Line("web W_SetToolBar"); return No; } int IWebBrowserApp.W_MenuBar(IntPtr a) { Log.Line("web W_MenuBar"); return No; } int IWebBrowserApp.W_SetMenuBar(short a) { Log.Line("web W_SetMenuBar"); return No; } int IWebBrowserApp.W_FullScreen(IntPtr a) { Log.Line("web W_FullScreen"); return No; } int IWebBrowserApp.W_SetFullScreen(short a) { Log.Line("web W_SetFullScreen"); return No; }
    public CustomQueryInterfaceResult GetInterface(ref Guid g, out IntPtr p) { p = IntPtr.Zero; if (Known) Log.Line("QI " + g); return CustomQueryInterfaceResult.NotHandled; }
    int IServiceProvider.QueryService(ref Guid s, ref Guid f, out IntPtr p) { var u = Marshal.GetIUnknownForObject(this); int r = Marshal.QueryInterface(u, ref f, out p); Marshal.Release(u); Log.Line("QueryService " + s + " as " + f + " -> " + r.ToString("x")); return r; }
    int IShellBrowser.GetWindow(out IntPtr w) { Log.Line("browser GetWindow"); w = W; return 0; } int IShellBrowser.ContextSensitiveHelp(bool on) { return No; } int IShellBrowser.InsertMenusSB(IntPtr a, IntPtr b) { return No; } int IShellBrowser.SetMenuSB(IntPtr a, IntPtr b, IntPtr c) { return No; }
    int IShellBrowser.RemoveMenusSB(IntPtr a) { return No; } int IShellBrowser.SetStatusTextSB(IntPtr a) { return No; } int IShellBrowser.EnableModelessSB(bool a) { return No; } int IShellBrowser.TranslateAcceleratorSB(IntPtr a, ushort b) { return No; }
    int IShellBrowser.BrowseObject(IntPtr i, uint f) { Log.Line("BrowseObject " + f); return No; } int IShellBrowser.GetViewStateStream(uint a, IntPtr b) { return No; } int IShellBrowser.GetControlWindow(uint a, out IntPtr b) { Log.Line("GetControlWindow"); b = IntPtr.Zero; return No; }
    int IShellBrowser.SendControlMsg(uint a, uint b, IntPtr c, IntPtr d, IntPtr e) { return No; } int IShellBrowser.QueryActiveShellView(out IShellView v) { Log.Line("QueryActiveShellView"); v = this; return 0; }
    int IShellView.GetWindow(out IntPtr w) { Log.Line("view GetWindow"); w = W; return 0; } int IShellView.ContextSensitiveHelp(bool on) { return No; } int IShellView.TranslateAccelerator(IntPtr m) { return No; } int IShellView.EnableModeless(bool a) { return No; } int IShellView.UIActivate(uint a) { Log.Line("UIActivate"); return 0; } int IShellView.Refresh() { return 0; }
    int IShellView.CreateViewWindow(IntPtr a, IntPtr b, IntPtr c, IntPtr d, IntPtr e) { return No; } int IShellView.DestroyViewWindow() { return No; } int IShellView.GetCurrentInfo(IntPtr a) { return No; } int IShellView.AddPropertySheetPages(uint a, IntPtr b, IntPtr c) { return No; } int IShellView.SaveViewState() { return No; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern bool SHGetPathFromIDListW(IntPtr i, StringBuilder s);
    int IShellView.SelectItem(IntPtr c, uint f) { int n = c == IntPtr.Zero ? 0 : (ushort)Marshal.ReadInt16(c); var b = new byte[n]; if (n > 0) Marshal.Copy(c, b, 0, n); var t = new StringBuilder(); foreach (var x in b) t.Append(x >= 32 && x < 127 ? (char)x : (x == 0 ? '\0' : '.')); Log.Line("SelectItem flags 0x" + f.ToString("x") + ", " + n + " bytes: " + t.ToString().Replace("\0", "")); return 0; }
    int IShellView.GetItemObject(uint a, ref Guid b, out IntPtr c) { Log.Line("GetItemObject " + a + " " + b); c = IntPtr.Zero; return No; }
}
[ComImport, Guid("E7A1AF80-4D96-11CF-960C-0080C7F4EE85"), InterfaceType(ComInterfaceType.InterfaceIsDual)]
interface IShellFolderViewDual {
    [PreserveSig] int F_Application(IntPtr a); [PreserveSig] int F_Parent(IntPtr a); [PreserveSig] int F_Folder(IntPtr a); [PreserveSig] int F_SelectedItems(IntPtr a); [PreserveSig] int F_FocusedItem(IntPtr a);
    [PreserveSig] int F_SelectItem(ref object item, int flags); [PreserveSig] int F_PopupItemMenu(IntPtr a, IntPtr b, IntPtr c, IntPtr d); [PreserveSig] int F_Script(IntPtr a); [PreserveSig] int F_ViewOptions(IntPtr a);
}
[ComVisible(true), ClassInterface(ClassInterfaceType.AutoDispatch)]
public class Page : ICustomQueryInterface, IServiceProvider, IShellFolderViewDual {
    public Seen S; const int No = unchecked((int)0x80004001);
    public CustomQueryInterfaceResult GetInterface(ref Guid g, out IntPtr p) { p = IntPtr.Zero; Log.Line("page QI " + g); return CustomQueryInterfaceResult.NotHandled; }
    int IServiceProvider.QueryService(ref Guid s, ref Guid f, out IntPtr p) { Log.Line("page QueryService " + s + " as " + f); return ((IServiceProvider)S).QueryService(ref s, ref f, out p); }
    int IShellFolderViewDual.F_Application(IntPtr a) { Log.Line("page Application"); return No; } int IShellFolderViewDual.F_Parent(IntPtr a) { Log.Line("page Parent"); return No; } int IShellFolderViewDual.F_Folder(IntPtr a) { Log.Line("page Folder"); return No; }
    int IShellFolderViewDual.F_SelectedItems(IntPtr a) { Log.Line("page SelectedItems"); return No; } int IShellFolderViewDual.F_FocusedItem(IntPtr a) { Log.Line("page FocusedItem"); return No; }
    int IShellFolderViewDual.F_SelectItem(ref object item, int flags) { var b = item as byte[]; Log.Line("page SelectItem " + (item == null ? "nothing" : item.GetType().ToString()) + (b == null ? "" : " of " + b.Length + " bytes") + ", flags 0x" + flags.ToString("x")); return 0; }
    int IShellFolderViewDual.F_PopupItemMenu(IntPtr a, IntPtr b, IntPtr c, IntPtr d) { return No; } int IShellFolderViewDual.F_Script(IntPtr a) { return No; } int IShellFolderViewDual.F_ViewOptions(IntPtr a) { Log.Line("page ViewOptions"); return No; }
}
static class Program {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr idl, uint i, out uint o);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr i); [DllImport("kernel32.dll")] static extern int GetCurrentThreadId();
    [STAThread] static void Main(string[] a) {
        string path = a[1].TrimEnd('"'); if (path.EndsWith(":")) path += "\\"; Log.Line("started with " + a[0] + " " + path);
        var form = new Form { Text = "stand-in", Width = 300, Height = 200 };
        IShellWindows all = null; int cookie = 0;
        form.Shown += delegate {
            try {
                all = (IShellWindows)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("9BA05972-F6A8-11CF-A442-00A0C90A8F39")));
                IntPtr idl; uint o; SHParseDisplayName(path, IntPtr.Zero, out idl, 0, out o); var bytes = new byte[ILGetSize(idl)]; Marshal.Copy(idl, bytes, 0, bytes.Length);
                int kind = a[0][0] - '0'; object where = bytes, nothing = null; int pending;
                if (a[0].EndsWith("p")) { all.RegisterPending(GetCurrentThreadId(), ref where, ref nothing, kind, out pending); Log.Line("pending as " + pending); }
                all.Register(new Seen { W = form.Handle }, form.Handle.ToInt32(), kind, out cookie); all.OnNavigate(cookie, ref where); Seen.Known = true; Log.Line("known to Windows as " + cookie);
            } catch (Exception e) { Log.Line("failed: " + e); }
        };
        var end = new Timer { Interval = 9000 }; end.Tick += delegate { form.Close(); }; end.Start();
        form.FormClosed += delegate { try { if (all != null) all.Revoke(cookie); Log.Line("gone"); } catch (Exception e) { Log.Line("failed: " + e.Message); } };
        Application.Run(form);
    }
}
"@.Replace('LOG', $log)
[IO.File]::WriteAllText("$root\window.cs", $code, [Text.UTF8Encoding]::new($true))
$window = "$root\window.exe"
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo /platform:x64 /target:winexe /r:System.Windows.Forms.dll "/out:$window" "$root\window.cs" | Out-Host
foreach ($kind in '1p') {
    foreach ($k in 'Directory', 'Drive') { Put "$k\shell\open" "`"$window`" $kind `"%1`""; Set-Item -LiteralPath "$classes\$k\shell" 'open' }
    foreach ($way in 'not open yet', 'open already') {
        Remove-Item $log -ErrorAction Ignore
        if ($way -eq 'open already') { Start-Process $window "$kind `"$folder`""; Start-Sleep 3; [IO.File]::AppendAllText($log, "--- asked now`n") }
        Say "`n  as a window of the kind ${kind}, ${way}: $([Sh]::Select("$folder\file due.txt"))"
        Say "  explorer.exe /select: "; Start-Process explorer.exe "/select,`"$folder\file due.txt`""; Start-Sleep 3
        Say "  windows of Explorer: $((Get-Process explorer).Count) process(es)"
        Start-Sleep 8
        if (Test-Path $log) { [IO.File]::ReadAllLines($log) | ForEach-Object { Say "    $_" } }
        Get-Process window -ErrorAction Ignore | Stop-Process -Force
        CloseAll
    }
    Clean
}

}

if ($env:ALL) {
Part 'E: Win+E and folders after a program is gone'
$key = 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow'
$gone = "$root\gone.exe"
function Boxes { Get-Process | Where-Object { $_.MainWindowTitle -and $_.Name -notin 'explorer', 'WindowsTerminal' } | ForEach-Object { "$($_.Name): $($_.MainWindowTitle)" } }
function Press($what) { Try-It $what { [Sh]::WinE() }; Say "    windows: $((Boxes) -join ' | ')"; [Windows.Forms.SendKeys]::SendWait('{ESC}'); Start-Sleep -Milliseconds 500 }
Add-Type -AssemblyName System.Windows.Forms
Press 'Win+E as it is'
Put $key "`"$stub`" E" -delegate
Press 'our entry'
Put $key "`"$gone`" E" -delegate
Press 'an entry of a program that is gone'
Remove-ItemProperty -LiteralPath "$classes\$key\command" '(default)'
Press 'only an empty DelegateExecute is left'
Remove-ItemProperty -LiteralPath "$classes\$key\command" DelegateExecute
Press 'only the empty keys are left'
Remove-Item -LiteralPath "$classes\$key\command"
Press 'without the last key'
Clean
Press 'all keys gone'
Put $key "`"$gone`" E"
Press 'a program that is gone, without DelegateExecute'
Clean
foreach ($k in 'Directory', 'Drive') { Put "$k\shell\other" "`"$gone`" A `"%1`""; Set-Item -LiteralPath "$classes\$k\shell" 'other' }
Try-It 'folder, usual verb of a program that is gone' { [Sh]::Run($null, $folder) }
foreach ($k in 'Directory', 'Drive') { Remove-Item -LiteralPath "$classes\$k\shell\other" -Recurse }
Try-It 'folder, usual verb that does not exist' { [Sh]::Run($null, $folder) }
foreach ($k in 'Directory', 'Drive') { Remove-ItemProperty -LiteralPath "$classes\$k\shell" '(default)' }
Try-It 'folder, only the empty key' { [Sh]::Run($null, $folder) }
Clean
}

Part 'F: Win+E switched off in Windows'
# Explorer reads these when it starts.
$key = 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow'
function Explorer-Again {
    Stop-Process -Name explorer -Force
    $until = [DateTime]::Now.AddSeconds(15)
    while ([DateTime]::Now -lt $until -and -not (Get-Process explorer -ErrorAction Ignore)) { Start-Sleep -Milliseconds 200 }
    if (-not (Get-Process explorer -ErrorAction Ignore)) { Start-Process explorer.exe }
    Start-Sleep 6
    $script:shell = New-Object -ComObject Shell.Application
    CloseAll
}
function Both($what) {
    Try-It "${what}: Win+E" { [Sh]::WinE() }
    Try-It "${what}: explorer.exe alone" { Start-Process explorer.exe }
}
$now = 'HKCU:\Software\Microsoft\Windows\CurrentVersion'
Put $key "`"$stub`" E" -delegate
Explorer-Again
Both 'our entry, after a new start of Explorer'
foreach ($off in @("$now\Explorer\Advanced", 'DisabledHotkeys', 'E'), @("$now\Policies\Explorer", 'NoWinKeys', 1), @("$($now.Replace('HKCU:', 'HKLM:'))\Policies\Explorer", 'NoWinKeys', 1)) {
    Say "  in $($off[0])"
    if (-not (Test-Path $off[0])) { New-Item $off[0] -Force | Out-Null }
    New-ItemProperty $off[0] $off[1] -Value $off[2] -Force | Out-Null
    Try-It "$($off[1]) just set: Win+E" { [Sh]::WinE() }
    Explorer-Again
    Both "$($off[1]) and a new start of Explorer"
    Remove-ItemProperty $off[0] $off[1]
    Explorer-Again
    Both "$($off[1]) taken out"
}
Clean

Part 'Left as it was'
foreach ($k in 'Directory', 'Drive', 'Folder') { Say "  ${k}: $(Test-Path "$classes\$k")" }
Remove-Item -LiteralPath $root -Recurse -Force -ErrorAction Ignore
exit 0
