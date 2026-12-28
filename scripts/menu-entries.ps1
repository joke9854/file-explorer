# Tells what Windows and other programs put into the right-click menu, and what they call it. Only to learn from; it runs nothing.
# Runs only when a commit message contains [look menu].
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$folder = Join-Path ([IO.Path]::GetTempPath()) "menu-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$folder\sub" | Out-Null
'text' | Set-Content "$folder\a.txt"; 'text' | Set-Content "$folder\b.txt"; 'x' | Set-Content "$folder\none.unknownkind"
Add-Type -AssemblyName System.Drawing
$b = [Drawing.Bitmap]::new(20, 20); $b.Save("$folder\p.png"); $b.Dispose()
Compress-Archive "$folder\a.txt" "$folder\z.zip"
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text; using System.Diagnostics; using System.Threading;
[ComImport, Guid("000214e6-0000-0000-c000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IShellFolder {
    [PreserveSig] int ParseDisplayName(IntPtr h, IntPtr b, [MarshalAs(UnmanagedType.LPWStr)] string n, IntPtr e, out IntPtr id, IntPtr a);
    [PreserveSig] int EnumObjects(IntPtr h, int f, out IntPtr e);
    [PreserveSig] int BindToObject(IntPtr id, IntPtr b, ref Guid r, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    [PreserveSig] int BindToStorage(IntPtr id, IntPtr b, ref Guid r, out IntPtr o);
    [PreserveSig] int CompareIDs(IntPtr l, IntPtr a, IntPtr b);
    [PreserveSig] int CreateViewObject(IntPtr h, ref Guid r, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    [PreserveSig] int GetAttributesOf(uint n, IntPtr ids, ref uint a);
    [PreserveSig] int GetUIObjectOf(IntPtr h, uint n, [MarshalAs(UnmanagedType.LPArray, SizeParamIndex = 1)] IntPtr[] ids, ref Guid r, IntPtr x, [MarshalAs(UnmanagedType.IUnknown)] out object o);
}
[ComImport, Guid("000214e4-0000-0000-c000-000000000046"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IContextMenu {
    [PreserveSig] int QueryContextMenu(IntPtr m, uint i, uint a, uint z, uint f);
    [PreserveSig] int InvokeCommand(IntPtr i);
    [PreserveSig] int GetCommandString(UIntPtr id, uint t, IntPtr r, [In, Out] byte[] n, uint m);
}
[ComImport, Guid("bcfce0a0-ec17-11d0-8d10-00a0c90f2719"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
public interface IContextMenu3 {
    [PreserveSig] int QueryContextMenu(IntPtr m, uint i, uint a, uint z, uint f);
    [PreserveSig] int InvokeCommand(IntPtr i);
    [PreserveSig] int GetCommandString(UIntPtr id, uint t, IntPtr r, [In, Out] byte[] n, uint m);
    [PreserveSig] int HandleMenuMsg(uint m, IntPtr w, IntPtr l);
    [PreserveSig] int HandleMenuMsg2(uint m, IntPtr w, IntPtr l, out IntPtr r);
}
public static class Look {
    [StructLayout(LayoutKind.Sequential, CharSet = CharSet.Unicode)] struct INFO { public int Size; public uint Mask, Type, State, Id; public IntPtr Sub, On, Off; public UIntPtr Data; public IntPtr Text; public uint Length; public IntPtr Picture; }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr b, out IntPtr id, uint a, IntPtr o);
    [DllImport("shell32.dll")] static extern int SHBindToParent(IntPtr id, ref Guid r, [MarshalAs(UnmanagedType.IUnknown)] out object o, out IntPtr last);
    [DllImport("shell32.dll")] static extern int SHBindToObject(IntPtr f, IntPtr id, IntPtr b, ref Guid r, [MarshalAs(UnmanagedType.IUnknown)] out object o);
    [DllImport("user32.dll")] static extern IntPtr CreatePopupMenu();
    [DllImport("user32.dll")] static extern int GetMenuItemCount(IntPtr m);
    [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern bool GetMenuItemInfoW(IntPtr m, uint i, bool by, ref INFO info);
    [DllImport("user32.dll")] static extern IntPtr GetDesktopWindow();
    // An entry that is a menu itself has no name: asked for it, the menu of Windows crashes.
    static string Verb(IContextMenu m, uint id) {
        var b = new byte[600]; if (m.GetCommandString((UIntPtr)id, 4, IntPtr.Zero, b, 299) != 0) return "";
        var s = Encoding.Unicode.GetString(b); return s.Substring(0, Math.Max(0, s.IndexOf('\0')));
    }
    static void List(IContextMenu from, IntPtr menu, string before, List<string> all, int deep) {
        for (uint i = 0; i < GetMenuItemCount(menu); i++) {
            var n = new INFO(); n.Size = Marshal.SizeOf(typeof(INFO)); n.Mask = 0x1EF; n.Mask = 0x1 | 0x2 | 0x4 | 0x40 | 0x80 | 0x100 | 0x20;
            n.Text = Marshal.AllocHGlobal(1000); n.Length = 499; Marshal.WriteInt16(n.Text, 0);
            GetMenuItemInfoW(menu, i, true, ref n);
            var text = Marshal.PtrToStringUni(n.Text);
            if ((n.Type & 0x800) != 0) { all.Add(before + "-----"); continue; }
            all.Add(before + "'" + text + "' verb '" + (n.Sub == IntPtr.Zero && n.Id >= 1 && n.Id < 0x7FFF ? Verb(from, n.Id - 1) : "") + "' id " + n.Id + " type " + n.Type.ToString("x") + " state " + n.State.ToString("x") + " picture " + n.Picture.ToInt64());
            if (n.Sub != IntPtr.Zero && deep < 3) {
                var c = Stopwatch.StartNew(); var three = from as IContextMenu3; IntPtr r = IntPtr.Zero; int h = -1;
                if (three != null) h = three.HandleMenuMsg2(0x117, n.Sub, (IntPtr)i, out r);
                all.Add(before + "  filled: " + h.ToString("x") + " in " + c.ElapsedMilliseconds + " ms");
                List(from, n.Sub, before + "    ", all, deep + 1);
            }
        }
    }
    public static string[] Entries(string[] paths, bool inside, uint how) {
        var all = new List<string>(); Console.WriteLine("now: " + string.Join(", ", paths));
        var t = new Thread(() => { try {
            var c = Stopwatch.StartNew(); object o; var f = new Guid("000214e6-0000-0000-c000-000000000046"); var g = new Guid("000214e4-0000-0000-c000-000000000046");
            var ids = new IntPtr[paths.Length]; IShellFolder parent = null;
            for (int i = 0; i < paths.Length; i++) {
                IntPtr id; SHParseDisplayName(paths[i], IntPtr.Zero, out id, 0, IntPtr.Zero);
                if (inside) { SHBindToObject(IntPtr.Zero, id, IntPtr.Zero, ref f, out o); parent = (IShellFolder)o; }
                else { SHBindToParent(id, ref f, out o, out ids[i]); parent = (IShellFolder)o; }
            }
            if (inside) parent.CreateViewObject(GetDesktopWindow(), ref g, out o); else parent.GetUIObjectOf(GetDesktopWindow(), (uint)ids.Length, ids, ref g, IntPtr.Zero, out o);
            var menu = (IContextMenu)o; var popup = CreatePopupMenu();
            int q = menu.QueryContextMenu(popup, 0, 1, 0x7FFF, how); all.Add("made: " + q.ToString("x") + " in " + c.ElapsedMilliseconds + " ms");
            List(menu, popup, "  ", all, 0);
        } catch (Exception e) { all.Add(e.ToString()); } });
        t.SetApartmentState(ApartmentState.STA); t.Start(); if (!t.Join(60000)) all.Add("it did not end"); return all.ToArray();
    }
    [ComImport, Guid("973810ae-9599-4b88-9e4d-6ee98c9552da"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IEnumAssoc { [PreserveSig] int Next(uint n, out IAssoc a, out uint got); }
    [ComImport, Guid("f04061ac-1659-4a3f-a954-775aa57fc083"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)] interface IAssoc {
        [PreserveSig] int GetName([MarshalAs(UnmanagedType.LPWStr)] out string n); [PreserveSig] int GetUIName([MarshalAs(UnmanagedType.LPWStr)] out string n);
        [PreserveSig] int GetIconLocation([MarshalAs(UnmanagedType.LPWStr)] out string n, out int i); [PreserveSig] int IsRecommended(); }
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHAssocEnumHandlers(string end, int filter, out IEnumAssoc all);
    public static string[] With(string end) {
        var all = new List<string>(); var c = Stopwatch.StartNew(); IEnumAssoc e; int r = SHAssocEnumHandlers(end, 1, out e); if (r != 0) return new[] { r.ToString("x") };
        IAssoc a; uint got; while (e.Next(1, out a, out got) == 0 && got == 1) { string n, u, p; int i; a.GetName(out n); a.GetUIName(out u); a.GetIconLocation(out p, out i); all.Add(u + " | " + n + " | " + p + "," + i); }
        all.Add(c.ElapsedMilliseconds + " ms"); return all.ToArray();
    }
}
'@
function Tell($what, $lines) { Write-Host "`n=== $what"; $lines | ForEach-Object { Write-Host $_ } }
# CMF_CANRENAME and CMF_ITEMMENU, as the program asks, and the entries that come with Shift.
foreach ($try in @(@('a text', @("$folder\a.txt")), @('the text again', @("$folder\a.txt")), @('two texts', @("$folder\a.txt", "$folder\b.txt")), @('a picture', @("$folder\p.png")), @('a ZIP', @("$folder\z.zip")), @('of no known kind', @("$folder\none.unknownkind")), @('a folder', @("$folder\sub")), @('a program', @("$env:SystemRoot\notepad.exe")), @('a drive', @('C:\')))) {
    Tell $try[0] ([Look]::Entries([string[]]$try[1], $false, 0x90))
}
Tell 'a text, with Shift' ([Look]::Entries([string[]]@("$folder\a.txt"), $false, 0x190))
Tell 'the empty place in a folder' ([Look]::Entries([string[]]@($folder), $true, 0x10))
foreach ($end in '.txt', '.png', '.zip', '.unknownkind') { Tell "programs for $end" ([Look]::With($end)) }
Remove-Item $folder -Recurse -Force
exit 0
