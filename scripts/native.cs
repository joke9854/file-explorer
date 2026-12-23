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
