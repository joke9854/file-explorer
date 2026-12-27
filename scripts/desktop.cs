// For `try.ps1`: the wallpaper of Windows, set in the old and in the newer way.
using System;
using System.Runtime.InteropServices;
using System.Text;

public static class Desktop
{
    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")]
    static extern bool Ask(uint what, uint size, StringBuilder text, uint how);

    [DllImport("user32.dll", CharSet = CharSet.Unicode, EntryPoint = "SystemParametersInfoW")]
    static extern bool Tell(uint what, uint nothing, string path, uint how);

    [ComImport, Guid("B92B56A9-8B55-4E14-9A89-0199BBB6F93B"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
    interface IDesktopWallpaper
    {
        void SetWallpaper([MarshalAs(UnmanagedType.LPWStr)] string screen, [MarshalAs(UnmanagedType.LPWStr)] string path);
    }

    public static string Now()
    {
        var text = new StringBuilder(1024);
        Ask(0x73, 1024, text, 0);
        return text.ToString();
    }

    public static void Set(string path) { Tell(0x14, 0, path, 3); }

    public static void SetNew(string path)
    {
        var made = Activator.CreateInstance(Type.GetTypeFromCLSID(new Guid("C2CF3110-460E-4fc1-B9D0-8A1C0C9CC4BD")));
        ((IDesktopWallpaper)made).SetWallpaper(null, path);
    }
}
