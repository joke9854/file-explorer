# Only for a look: "Show in folder" with the real program, several times, on machines that are thrown away.
$ErrorActionPreference = 'Continue'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'only on the machines of GitHub' }
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
[ComImport, Guid("a5cd92ff-29be-454c-8d04-d82879fb3f1b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IVirtualDesktopManager { [PreserveSig] int IsWindowOnCurrentVirtualDesktop(IntPtr w, out int on); [PreserveSig] int GetWindowDesktopId(IntPtr w, out Guid id); }
public static class Sh {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr idl, uint i, out uint o);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr idl, uint n, IntPtr all, uint flags);
    public static string Select(string file) {
        string said = "no answer";
        var t = new Thread(() => {
            IntPtr idl; uint o; SHParseDisplayName(file, IntPtr.Zero, out idl, 0, out o);
            var w = System.Diagnostics.Stopwatch.StartNew(); int r = SHOpenFolderAndSelectItems(idl, 0, IntPtr.Zero, 0);
            said = "0x" + r.ToString("x") + " after " + w.ElapsedMilliseconds + " ms";
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(40000); return said;
    }
    public static string Desktop(IntPtr w) {
        var m = (IVirtualDesktopManager)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("aa509086-5ca9-4c25-8f95-589d3c07b48a")));
        int on; Guid id; int r = m.IsWindowOnCurrentVirtualDesktop(w, out on); int q = m.GetWindowDesktopId(w, out id);
        return "on this desktop: " + on + " (0x" + r.ToString("x") + "), " + id + " (0x" + q.ToString("x") + ")";
    }
}
'@
$exe = (Get-Item target/debug/comet.exe).FullName
$shell = New-Object -ComObject Shell.Application
foreach ($k in 'Directory', 'Drive') {
    New-Item "HKCU:\Software\Classes\$k\shell\comet\command" -Force | Out-Null
    Set-Item -LiteralPath "HKCU:\Software\Classes\$k\shell\comet\command" "`"$exe`" --folder `"%1`""
    Set-Item -LiteralPath "HKCU:\Software\Classes\$k\shell" 'comet'
}
function Now { "ours: $(@(Get-Process comet -ErrorAction Ignore).Count), of Explorer: $(@($shell.Windows() | ForEach-Object { try { "$($_.LocationName)/$($_.HWND)" } catch { 'ours' } }) -join ', ')" }
Now
foreach ($i in 1..3) {
    $folder = (New-Item -ItemType Directory "$env:TEMP\show $i").FullName
    foreach ($n in 'a', 'b', 'c') { "$n" | Set-Content "$folder\$n.txt" }
    foreach ($n in 'a', 'b', 'c') {
        "=== folder $i, file ${n}: $([Sh]::Select("$folder\$n.txt"))"
        Start-Sleep 2
        Now
        Get-Process comet -ErrorAction Ignore | ForEach-Object { "$($_.Id) $($_.MainWindowTitle) $([Sh]::Desktop($_.MainWindowHandle))" }
    }
    Get-Process comet -ErrorAction Ignore | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    Start-Sleep 2
    "closed. $(Now)"
}
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
exit 0
