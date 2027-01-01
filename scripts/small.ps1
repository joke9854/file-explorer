# How long copying, moving and deleting many small files takes, and which part of it is ours. Only for GitHub's machines: it turns
# the virus scanner of Windows on, and leaves files in the Recycle Bin.
param([int]$Stuck)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub.' }
if ($Stuck) {
    # Called by the test when something stands still: which windows there are, and how it looks.
    Add-Type @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Seen {
    delegate bool Each(IntPtr w, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumWindows(Each e, IntPtr p);
    [DllImport("user32.dll")] static extern bool EnumChildWindows(IntPtr w, Each e, IntPtr p);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr w);
    [DllImport("user32.dll")] static extern uint GetWindowThreadProcessId(IntPtr w, out uint p);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowTextW(IntPtr w, StringBuilder s, int n);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetClassNameW(IntPtr w, StringBuilder s, int n);
    static string Name(IntPtr w) {
        var text = new StringBuilder(300); var kind = new StringBuilder(300);
        GetWindowTextW(w, text, 300); GetClassNameW(w, kind, 300);
        return (IsWindowVisible(w) ? "seen " : "hidden ") + kind + " '" + text + "'";
    }
    public static List<string> All(uint process) {
        var all = new List<string>();
        EnumWindows((w, p) => {
            uint of; GetWindowThreadProcessId(w, out of);
            if (of == process || IsWindowVisible(w)) all.Add("== window of " + of + ": " + Name(w));
            if (of == process) EnumChildWindows(w, (c, q) => { all.Add("==   in it: " + Name(c)); return true; }, IntPtr.Zero);
            return true;
        }, IntPtr.Zero);
        return all;
    }
}
'@
    [Seen]::All($Stuck)
    (Get-Process -Id $Stuck).Threads | Group-Object ThreadState, WaitReason | ForEach-Object { "== threads: $($_.Name) $($_.Count)" }
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    New-Item out -ItemType Directory -Force | Out-Null
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $picture = [Drawing.Bitmap]::new($size.Width, $size.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size)
    $picture.Save("$PWD/out/stuck-$Stuck.png")
    return
}
$env:FILE_EXPLORER_TEST_SMALL = 1
function Scanner { try { $s = Get-MpComputerStatus; "scanner: running $($s.AMServiceEnabled), looks at every file $($s.RealTimeProtectionEnabled)" } catch { "scanner: $_" } }
$failed = $false
function Measure-Small($name) {
    "##### $name"
    Scanner
    cargo test --release --locked --bin comet small_files -- --ignored --nocapture 2>&1
    # What is known by then is still worth something, and so is the other half.
    if ($LASTEXITCODE) { $script:failed = $true; "== Measuring stopped: $name" }
}
"drives: $((Get-PhysicalDisk | ForEach-Object { "$($_.FriendlyName) $($_.MediaType) $($_.BusType)" }) -join ', '); temporary files in $env:TEMP"
Measure-Small 'as-it-is'
try {
    Set-MpPreference -DisableRealtimeMonitoring $false
    Get-MpPreference | ForEach-Object { "left out by the scanner: $($_.ExclusionPath -join ', ') $($_.ExclusionProcess -join ', ')" }
    # The machine leaves out whole drives. On a usual PC nothing is.
    foreach ($path in (Get-MpPreference).ExclusionPath) { Remove-MpPreference -ExclusionPath $path }
    Start-Sleep 20
} catch { "The scanner could not be turned on: $_" }
Measure-Small 'with-scanner'
if ($failed) { exit 1 }
