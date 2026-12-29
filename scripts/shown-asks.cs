// A small program that shows a file in its folder, as browsers do it: in a process of its own, with the names parsed as they do.
// shown-asks.exe <folder> <file> <desktop|usual> <security: -1 or level> <what it may be used for>
using System; using System.Runtime.InteropServices; using System.Threading;
[ComImport, Guid("000214E6-0000-0000-C000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IShellFolder { [PreserveSig] int ParseDisplayName(IntPtr w, IntPtr c, [MarshalAs(UnmanagedType.LPWStr)] string n, IntPtr eaten, out IntPtr id, IntPtr a); }
static class Asks {
    [DllImport("ole32.dll")] static extern int CoInitializeEx(IntPtr n, uint how);
    [DllImport("ole32.dll")] static extern int CoInitializeSecurity(IntPtr d, int n, IntPtr s, IntPtr r, uint level, uint use, IntPtr l, uint caps, IntPtr r3);
    [DllImport("shell32.dll")] static extern int SHGetDesktopFolder(out IShellFolder f);
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr id, uint i, out uint o);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr f, uint n, IntPtr[] all, uint flags);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr id);
    static string Bytes(IntPtr id) { var b = new byte[ILGetSize(id)]; Marshal.Copy(id, b, 0, b.Length); return BitConverter.ToString(b).Replace("-", ""); }
    static void Main(string[] a) {
        var t = new Thread(() => {
            CoInitializeEx(IntPtr.Zero, 2);
            int level = int.Parse(a[3]); if (level >= 0) Console.WriteLine("security 0x" + CoInitializeSecurity(IntPtr.Zero, -1, IntPtr.Zero, IntPtr.Zero, (uint)level, uint.Parse(a[4]), IntPtr.Zero, 0, IntPtr.Zero).ToString("x"));
            IntPtr f, one; uint o; string dir = a[0] + "\\";
            if (a[2] == "desktop") { IShellFolder d; SHGetDesktopFolder(out d); d.ParseDisplayName(IntPtr.Zero, IntPtr.Zero, dir, IntPtr.Zero, out f, IntPtr.Zero); d.ParseDisplayName(IntPtr.Zero, IntPtr.Zero, a[1], IntPtr.Zero, out one, IntPtr.Zero); }
            else { SHParseDisplayName(dir, IntPtr.Zero, out f, 0, out o); SHParseDisplayName(a[1], IntPtr.Zero, out one, 0, out o); }
            Console.WriteLine("folder " + Bytes(f));
            var w = System.Diagnostics.Stopwatch.StartNew();
            int r = SHOpenFolderAndSelectItems(f, 1, new IntPtr[] { one }, 0);
            Console.WriteLine("answer 0x" + r.ToString("x8") + " after " + w.ElapsedMilliseconds + " ms");
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); if (!t.Join(40000)) { Console.WriteLine("no answer after 40 s"); Environment.Exit(1); }
    }
}
