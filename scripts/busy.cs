// What Windows tells about who holds a file or a folder. For files-busy.ps1. What is not used there is how it was found out in the first place.
using System; using System.Collections.Generic; using System.ComponentModel; using System.Diagnostics; using System.Runtime.InteropServices; using System.Text;
using Microsoft.Win32.SafeHandles;
public static class Busy {
    [StructLayout(LayoutKind.Sequential)] struct Status { public IntPtr Code, Length; }
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct Info {
        public int Process; public System.Runtime.InteropServices.ComTypes.FILETIME Since;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 256)] public string App;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 64)] public string Service;
        public int Type; public uint Now, Session; [MarshalAs(UnmanagedType.Bool)] public bool Restart;
    }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern SafeFileHandle CreateFileW(string name, uint access, uint share, IntPtr a, uint how, uint flags, IntPtr b);
    [DllImport("ntdll.dll")] static extern int NtQueryInformationFile(SafeFileHandle file, out Status status, byte[] to, int length, int what);
    [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] static extern int RmStartSession(out uint s, int f, StringBuilder key);
    [DllImport("rstrtmgr.dll")] static extern int RmEndSession(uint s);
    [DllImport("rstrtmgr.dll", CharSet = CharSet.Unicode)] static extern int RmRegisterResources(uint s, uint n, string[] files, uint a, IntPtr b, uint c, IntPtr d);
    [DllImport("rstrtmgr.dll")] static extern int RmGetList(uint s, out uint need, ref uint n, [In, Out] Info[] all, ref uint why);
    [DllImport("kernel32.dll", SetLastError = true)] static extern SafeProcessHandle OpenProcess(uint access, bool inherit, int process);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool QueryFullProcessImageNameW(SafeProcessHandle p, int flags, StringBuilder name, ref int length);
    [DllImport("ntdll.dll")] static extern int NtQueryInformationProcess(SafeProcessHandle p, int what, IntPtr[] to, int length, IntPtr none);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool ReadProcessMemory(SafeProcessHandle p, IntPtr at, byte[] to, IntPtr length, out IntPtr read);
    static string Name(int process) {
        if (process == Environment.ProcessId) return "(who asks)";
        using var p = OpenProcess(0x1000, false, process);
        if (p.IsInvalid) return process + " (not told: " + Marshal.GetLastWin32Error() + ")";
        var name = new StringBuilder(1000); int length = 1000;
        return QueryFullProcessImageNameW(p, 0, name, ref length) ? process + " " + System.IO.Path.GetFileName(name.ToString()) : process + " (no name)";
    }
    // FileProcessIdsUsingFileInformation, asked of the file system about one file or folder.
    public static string ByFile(string path) {
        using var file = CreateFileW(path, 0x80, 7, IntPtr.Zero, 3, 0x02200000, IntPtr.Zero);
        if (file.IsInvalid) return "cannot be opened: " + new Win32Exception().Message;
        for (int length = 1024; length < 1 << 22; length *= 4) {
            var to = new byte[length];
            int code = NtQueryInformationFile(file, out _, to, length, 47);
            if (code == unchecked((int)0xC0000004)) continue;
            if (code != 0) return "code " + code.ToString("X");
            var all = new List<string>();
            for (int i = 0; i < BitConverter.ToInt32(to, 0); i++) all.Add(Name((int)BitConverter.ToInt64(to, 8 + 8 * i)));
            return all.Count == 0 ? "nobody" : string.Join(", ", all);
        }
        return "too many";
    }
    public static string ByRestartManager(params string[] paths) {
        if (RmStartSession(out uint s, 0, new StringBuilder(64)) != 0) return "no session";
        try {
            int code = RmRegisterResources(s, (uint)paths.Length, paths, 0, IntPtr.Zero, 0, IntPtr.Zero);
            if (code != 0) return "code " + code;
            uint n = 50, why = 0; var all = new Info[50];
            code = RmGetList(s, out _, ref n, all, ref why);
            if (code != 0) return "code " + code;
            var text = new List<string>(); for (int i = 0; i < n; i++) text.Add(all[i].Process + " " + all[i].App + " type " + all[i].Type);
            return text.Count == 0 ? "nobody" : string.Join(", ", text);
        } finally { RmEndSession(s); }
    }
    // The working folder that each process notes about itself.
    public static List<string> Working(string folder) {
        var found = new List<string>(); int told = 0, refused = 0;
        foreach (var process in Process.GetProcesses()) {
            using var p = OpenProcess(0x1000 | 0x10, false, process.Id);
            if (p.IsInvalid) { refused++; continue; }
            var basic = new IntPtr[6];
            if (NtQueryInformationProcess(p, 0, basic, 48, IntPtr.Zero) != 0) { refused++; continue; }
            byte[] Read(long at, int length) { var to = new byte[length]; return ReadProcessMemory(p, (IntPtr)at, to, (IntPtr)length, out _) ? to : null; }
            var parameters = Read((long)basic[1] + 0x20, 8);
            var place = parameters == null ? null : Read(BitConverter.ToInt64(parameters, 0) + 0x38, 16);
            var text = place == null ? null : Read(BitConverter.ToInt64(place, 8), BitConverter.ToUInt16(place, 0));
            if (text == null) { refused++; continue; }
            told++;
            if (Encoding.Unicode.GetString(text).TrimEnd('\\').StartsWith(folder, StringComparison.OrdinalIgnoreCase)) found.Add(Name(process.Id));
        }
        found.Add("(told by " + told + ", not by " + refused + ")");
        return found;
    }
    public static string Many(string[] paths) {
        var since = Stopwatch.StartNew(); int found = 0;
        foreach (var path in paths) if (ByFile(path).Contains("pwsh")) found++;
        return paths.Length + " files in " + since.ElapsedMilliseconds + " ms, held " + found;
    }
}
