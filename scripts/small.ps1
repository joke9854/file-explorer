# How long copying, moving and deleting many small files takes, and which part of it is ours. Only for GitHub's machines: it turns
# the virus scanner of Windows on, and leaves files in the Recycle Bin.
# Also, with [look small question], what Windows asks now and then while deleting.
param([int]$Stuck, [switch]$Question)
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
    # What the window of Windows says, as a screen reader gets it.
    try {
        Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
        $of = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::ProcessIdProperty, $Stuck)
        foreach ($window in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $of)) {
            $window.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current } |
                Where-Object Name | ForEach-Object { "== it says: $($_.ControlType.ProgrammaticName) '$($_.Name)'" }
        }
    } catch { "== what it says could not be read: $_" }
    # Which of the files left cannot be had alone, and who has them.
    Add-Type @'
using System; using System.Runtime.InteropServices; using System.Text;
public static class Holds {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Info {
        public int Process; public System.Runtime.InteropServices.ComTypes.FILETIME Since;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string App;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string Service;
        public int Type; public uint Status; public uint Session; [MarshalAs(UnmanagedType.Bool)] public bool Restart;
    }
    [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] static extern int RmStartSession(out uint s, int f, StringBuilder key);
    [DllImport("rstrtmgr.dll")] static extern int RmEndSession(uint s);
    [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] static extern int RmRegisterResources(uint s, uint n, string[] files, uint a, IntPtr b, uint c, IntPtr d);
    [DllImport("rstrtmgr.dll")] static extern int RmGetList(uint s, out uint need, ref uint n, [In, Out] Info[] all, ref uint why);
    public static string Who(string file) {
        uint s; if (RmStartSession(out s, 0, new StringBuilder(64)) != 0) return "?";
        try {
            RmRegisterResources(s, 1, new[] { file }, 0, IntPtr.Zero, 0, IntPtr.Zero);
            uint need, n = 20, why = 0; var all = new Info[20];
            if (RmGetList(s, out need, ref n, all, ref why) != 0) return "?";
            var text = ""; for (int i = 0; i < n; i++) text += all[i].App + " (" + all[i].Process + ") ";
            return text == "" ? "nobody" : text;
        } finally { RmEndSession(s); }
    }
}
'@
    $left = @(Get-ChildItem "$env:TEMP\file-explorer-test-$Stuck-small" -File -Recurse)
    "== files left: $($left.Count)"
    $left | Group-Object DirectoryName | ForEach-Object { "==   $($_.Count) in $(Split-Path $_.Name -Leaf), first $($_.Group[0].Name)" }
    foreach ($file in $left) {
        try { [IO.File]::Open($file.FullName, 'Open', 'Read', 'None').Dispose() }
        catch { "== held: $($file.Name), by $([Holds]::Who($file.FullName)): $($_.Exception.InnerException.Message)" }
    }
    # Consoles lie over it.
    (New-Object -ComObject WScript.Shell).AppActivate($Stuck) | Out-Null
    Start-Sleep 2
    Add-Type -AssemblyName System.Windows.Forms, System.Drawing
    New-Item out -ItemType Directory -Force | Out-Null
    $size = [Windows.Forms.Screen]::PrimaryScreen.Bounds.Size
    $picture = [Drawing.Bitmap]::new($size.Width, $size.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $size)
    $picture.Save("$PWD/out/stuck-$Stuck.png")
    $named = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, 'Try Again')
    foreach ($window in [Windows.Automation.AutomationElement]::RootElement.FindAll('Children', $of)) {
        $button = $window.FindFirst('Descendants', $named)
        if ($button) { $button.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke(); '== pressed Try Again' }
    }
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
if ($Question) {
    cargo test --release --locked --bin comet question_while_deleting -- --ignored --nocapture 2>&1
    exit $LASTEXITCODE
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
