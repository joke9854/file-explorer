using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Diagnostics;
using System.Runtime.InteropServices;

/// Only for closing.ps1.
public static class Cold
{
    [DllImport("ntdll.dll")] static extern int NtSetSystemInformation(int what, ref int value, int size);
    [DllImport("ntdll.dll")] static extern int RtlAdjustPrivilege(int which, bool on, bool thread, out bool before);
    [DllImport("ntdll.dll")] static extern int NtQueryInformationThread(IntPtr thread, int what, byte[] to, int size, out int needed);
    [DllImport("kernel32.dll", SetLastError = true)] static extern bool SetSystemFileCacheSize(IntPtr least, IntPtr most, int flags);
    [DllImport("kernel32.dll", SetLastError = true)] static extern IntPtr OpenThread(int rights, bool inherit, int id);
    [DllImport("kernel32.dll")] static extern bool CloseHandle(IntPtr handle);

    /// Windows forgets what it read from the disk, as after a start of the PC.
    public static string Forget()
    {
        bool before;
        int a = RtlAdjustPrivilege(13, true, false, out before), b = RtlAdjustPrivilege(5, true, false, out before);
        bool c = SetSystemFileCacheSize(new IntPtr(-1), new IntPtr(-1), 0);
        // First what was changed is written, then all that is only kept is dropped.
        int write = 3, drop = 4;
        int d = NtSetSystemInformation(80, ref write, 4), e = NtSetSystemInformation(80, ref drop, 4);
        return $"{a:X} {b:X} {c} {d:X} {e:X}";
    }

    /// The number of the last call into Windows, with its first parameter.
    public static string LastCall(int id)
    {
        IntPtr thread = OpenThread(0x48, false, id);
        if (thread == IntPtr.Zero) return "cannot be opened: " + Marshal.GetLastWin32Error();
        var to = new byte[24];
        int needed, code = NtQueryInformationThread(thread, 21, to, 24, out needed);
        if (code != 0) code = NtQueryInformationThread(thread, 21, to, 16, out needed);
        CloseHandle(thread);
        return code != 0 ? $"not told: {code:X}" : $"call {BitConverter.ToUInt16(to, 8):X}, waiting for {BitConverter.ToInt64(to, 16)} ms";
    }

    /// The number of a call into Windows, as the program has it.
    public static string Number(string name)
    {
        IntPtr at = NativeLibrary.GetExport(NativeLibrary.Load("ntdll.dll"), name);
        return Marshal.ReadInt32(at, 4).ToString("X");
    }

    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode, Pack = 4)]
    struct Found
    {
        public int Attributes; public long A, B, C; public int High, Low, Tag, Other;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 260)] public string Name;
        [MarshalAs(UnmanagedType.ByValTStr, SizeConst = 14)] public string Short;
    }
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern IntPtr FindFirstFileExW(string name, int how, out Found found, int search, IntPtr nothing, int flags);
    [DllImport("kernel32.dll", CharSet = CharSet.Unicode, SetLastError = true)] static extern bool FindNextFileW(IntPtr find, out Found found);
    [DllImport("kernel32.dll")] static extern bool FindClose(IntPtr find);

    /// Reads all folders in the order in which Comet counts them, and tells each single call that takes long.
    public static List<string> Walk(string root, int seconds, int slow)
    {
        var told = new List<string>();
        var all = Stopwatch.StartNew();
        var waiting = new Stack<string>();
        waiting.Push(root);
        int folders = 0;
        double worst = 0;
        void Time(string what, string folder, Stopwatch one)
        {
            double ms = one.Elapsed.TotalMilliseconds;
            worst = Math.Max(worst, ms);
            if (ms > slow) told.Add($"{all.ElapsedMilliseconds} ms after the beginning: {what} {folder} took {ms:0} ms");
        }
        while (waiting.Count > 0 && all.Elapsed.TotalSeconds < seconds)
        {
            string folder = waiting.Pop();
            folders++;
            Found found;
            var one = Stopwatch.StartNew();
            IntPtr find = FindFirstFileExW(@"\\?\" + folder + @"\*", 1, out found, 0, IntPtr.Zero, 2);
            Time("opening", folder, one);
            if (find == new IntPtr(-1)) continue;
            bool more = true;
            while (more)
            {
                if ((found.Attributes & 0x10) != 0 && (found.Attributes & 0x400) == 0 && found.Name != "." && found.Name != "..") waiting.Push(folder + "\\" + found.Name);
                one.Restart();
                more = FindNextFileW(find, out found);
                Time("more of", folder, one);
            }
            one.Restart();
            FindClose(find);
            Time("closing", folder, one);
        }
        told.Add($"{folders} folders in {all.ElapsedMilliseconds} ms, the slowest call {worst:0} ms");
        return told;
    }
}
