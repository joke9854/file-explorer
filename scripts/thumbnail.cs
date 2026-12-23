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
