using System;
using System.Runtime.InteropServices;

/// Makes Windows keep a thumbnail of one size, as when a folder is shown in its own explorer.
public static class Thumbnail
{
    [StructLayout(LayoutKind.Sequential)]
    struct Size { public int Width, Height; }

    [ComImport, Guid("bcc18b79-ba16-442f-80c4-8a59c30c463b"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItemImageFactory { void GetImage(Size size, int how, out IntPtr bitmap); }

    [DllImport("shell32.dll", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void SHCreateItemFromParsingName(string path, IntPtr nothing, [MarshalAs(UnmanagedType.LPStruct)] Guid id, [MarshalAs(UnmanagedType.Interface)] out IShellItemImageFactory item);

    [DllImport("gdi32.dll")]
    static extern bool DeleteObject(IntPtr bitmap);

    public static int Make(string path, int pixels)
    {
        IShellItemImageFactory item;
        SHCreateItemFromParsingName(path, IntPtr.Zero, typeof(IShellItemImageFactory).GUID, out item);
        IntPtr bitmap;
        item.GetImage(new Size { Width = pixels, Height = pixels }, 8, out bitmap);
        DeleteObject(bitmap);
        return pixels;
    }

    // Must be this type: any other face of the same object has other functions in the same places, which crashes.
    [ComImport, Guid("43826d1e-e718-42ee-bc55-a1e261c37bfe"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IShellItem { }

    [ComImport, Guid("091162a4-bc96-411f-aae8-c5122cd03363"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface ISharedBitmap { void GetSharedBitmap(out IntPtr bitmap); }

    [ComImport, Guid("F676C15D-596A-4ce2-8234-33996F445DB1"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IThumbnailCache
    {
        [PreserveSig]
        int GetThumbnail(IShellItem item, uint size, uint how, out ISharedBitmap bitmap, out uint flags, IntPtr id);
    }

    [DllImport("shell32.dll", EntryPoint = "SHCreateItemFromParsingName", CharSet = CharSet.Unicode, PreserveSig = false)]
    static extern void Item(string path, IntPtr nothing, [MarshalAs(UnmanagedType.LPStruct)] Guid id, [MarshalAs(UnmanagedType.Interface)] out IShellItem item);

    [DllImport("gdi32.dll")]
    static extern int GetObjectW(IntPtr thing, int size, byte[] to);

    [DllImport("gdi32.dll")]
    static extern int GetBitmapBits(IntPtr bitmap, int size, byte[] to);

    static readonly IThumbnailCache cache = (IThumbnailCache)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("50EF4544-AC9F-4A8E-B21B-8A26180DB13F")));

    /// The points of a thumbnail, with its width and height in front. Nothing if Windows has not stored it, unless it may make it now.
    public static byte[] Points(string path, bool make, bool force = false)
    {
        IShellItem item;
        Item(path, IntPtr.Zero, typeof(IShellItem).GUID, out item);
        ISharedBitmap shared;
        uint flags;
        if (cache.GetThumbnail(item, 256, force ? 4u : make ? 0u : 1u, out shared, out flags, IntPtr.Zero) < 0 || shared == null) return null;
        IntPtr bitmap;
        shared.GetSharedBitmap(out bitmap);
        var about = new byte[32];
        GetObjectW(bitmap, about.Length, about);
        int width = BitConverter.ToInt32(about, 4), height = Math.Abs(BitConverter.ToInt32(about, 8)), row = BitConverter.ToInt32(about, 12);
        var points = new byte[row * height];
        GetBitmapBits(bitmap, points.Length, points);
        Marshal.ReleaseComObject(shared);
        var all = new byte[8 + points.Length];
        BitConverter.GetBytes(width).CopyTo(all, 0);
        BitConverter.GetBytes(height).CopyTo(all, 4);
        points.CopyTo(all, 8);
        return all;
    }

    /// What Windows answers when it is asked to make a thumbnail in the usual way, or with 4 without looking at what it knows, and after how many milliseconds.
    public static string Ask(string path, uint how = 0)
    {
        var clock = System.Diagnostics.Stopwatch.StartNew();
        IShellItem item;
        Item(path, IntPtr.Zero, typeof(IShellItem).GUID, out item);
        // One for each thread, as in the program.
        var own = (IThumbnailCache)Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("50EF4544-AC9F-4A8E-B21B-8A26180DB13F")));
        ISharedBitmap shared;
        uint flags;
        int answer = own.GetThumbnail(item, 256, how, out shared, out flags, IntPtr.Zero);
        return answer.ToString("X8") + " after " + clock.ElapsedMilliseconds + " ms";
    }

    /// The same for many files, with so many threads.
    public static string[] AskAll(string[] paths, int threads)
    {
        var answers = new string[paths.Length];
        int next = -1;
        var all = new System.Threading.Thread[threads];
        for (int t = 0; t < threads; t++)
        {
            all[t] = new System.Threading.Thread(() =>
            {
                int i;
                while ((i = System.Threading.Interlocked.Increment(ref next)) < paths.Length)
                    try { answers[i] = Ask(paths[i]); } catch (Exception e) { answers[i] = e.GetType().Name + " " + e.HResult.ToString("X8"); }
            });
            all[t].Start();
        }
        foreach (var t in all) t.Join();
        return answers;
    }

    /// How far apart two thumbnails are at most, from 0 to 255, or 1000 if they are not of the same size. The fourth number of each point is not a colour.
    public static int Apart(byte[] a, byte[] b)
    {
        if (a.Length != b.Length) return 1000;
        int most = 0;
        for (int i = 0; i < a.Length; i++)
        {
            int apart = Math.Abs(a[i] - b[i]);
            if (i < 8 && apart > 0) return 1000;
            if (i >= 8 && i % 4 != 3) most = Math.Max(most, apart);
        }
        return most;
    }
}

/// How much a process may do: 0x2000 is usual, and with 0x1000 it cannot change files.
public static class Rights
{
    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool OpenProcessToken(IntPtr process, uint how, out IntPtr token);

    [DllImport("advapi32.dll", SetLastError = true)]
    static extern bool GetTokenInformation(IntPtr token, int what, byte[] to, int size, out int needed);

    public static int Of(IntPtr process)
    {
        IntPtr token;
        var to = new byte[200];
        int size;
        if (!OpenProcessToken(process, 8, out token) || !GetTokenInformation(token, 25, to, to.Length, out size)) return -1;
        return BitConverter.ToInt32(to, size - 4);
    }
}
