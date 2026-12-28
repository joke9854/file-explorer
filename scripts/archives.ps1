# Finds out how the library of Windows for archives treats names, before anything is built on it. It checks nothing of ours and never fails.
# Runs only when a commit message contains [look archives]. Everything happens in a new temporary folder.
# What tar.exe above it can do was found out by an older form of this script, in 7486218. All answers are in PLAN.md.
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Join-Path ([IO.Path]::GetTempPath()) "archives-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory $root | Out-Null
$utf8 = [Text.UTF8Encoding]::new($false)
function Say($what) { Write-Host $what }
function Part($what) { Write-Host "`n=== $what" }

Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.Runtime.InteropServices; using System.Text;
public static class Lib {
    const string D = "archiveint.dll"; const CallingConvention C = CallingConvention.Cdecl;
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_version_details();
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_write_new();
    [DllImport(D, CallingConvention = C)] static extern int archive_write_set_format_zip(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_set_format_7zip(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_set_format_pax_restricted(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_set_options(IntPtr a, [MarshalAs(UnmanagedType.LPStr)] string o);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_open_filename_w(IntPtr a, [MarshalAs(UnmanagedType.LPWStr)] string f);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_header(IntPtr a, IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_write_data(IntPtr a, byte[] b, UIntPtr n);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_close(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_write_free(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_entry_new();
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_free(IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_copy_pathname_w(IntPtr e, [MarshalAs(UnmanagedType.LPWStr)] string n);
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_set_size(IntPtr e, long n);
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_set_filetype(IntPtr e, uint t);
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_set_perm(IntPtr e, ushort p);
    [DllImport(D, CallingConvention = C)] static extern void archive_entry_set_mtime(IntPtr e, long s, int ns);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_error_string(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_read_new();
    [DllImport(D, CallingConvention = C)] static extern int archive_read_support_format_all(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_support_filter_all(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_set_options(IntPtr a, [MarshalAs(UnmanagedType.LPStr)] string o);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_open_filename_w(IntPtr a, [MarshalAs(UnmanagedType.LPWStr)] string f, UIntPtr n);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_next_header(IntPtr a, out IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_free(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_entry_pathname_w(IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_entry_pathname(IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_entry_pathname_utf8(IntPtr e);
    static string Error(IntPtr a) { return Marshal.PtrToStringAnsi(archive_error_string(a)); }
    public static string Version() { return Marshal.PtrToStringAnsi(archive_version_details()); }
    public static string Write(string kind, string options, string to, string[] names) {
        var said = new StringBuilder(); var a = archive_write_new();
        int r = kind == "zip" ? archive_write_set_format_zip(a) : kind == "7z" ? archive_write_set_format_7zip(a) : archive_write_set_format_pax_restricted(a);
        if (options != "") said.Append("options " + archive_write_set_options(a, options) + "; ");
        r = Math.Min(r, archive_write_open_filename_w(a, to));
        if (r != 0) said.Append("open " + r + " " + Error(a) + "; ");
        var b = new byte[] { 104, 105 };
        for (int i = 0; i < names.Length; i++) {
            var e = archive_entry_new();
            archive_entry_copy_pathname_w(e, names[i]); archive_entry_set_size(e, b.Length); archive_entry_set_filetype(e, 0x8000); archive_entry_set_perm(e, 420);
            archive_entry_set_mtime(e, 1700000000 + i, 0);
            int h = archive_write_header(a, e); long w = (long)archive_write_data(a, b, (UIntPtr)b.Length);
            if (h != 0 || w != b.Length) said.Append("number " + i + ": " + h + " " + w + " " + Error(a) + "; ");
            archive_entry_free(e);
        }
        said.Append("close " + archive_write_close(a)); archive_write_free(a); return said.ToString();
    }
    static byte[] Bytes(IntPtr p) { if (p == IntPtr.Zero) return null; int n = 0; while (Marshal.ReadByte(p, n) != 0) n++; var b = new byte[n]; Marshal.Copy(p, b, 0, n); return b; }
    // For each entry: the wide name, the bytes in the code page, the bytes in UTF-8, and what it said.
    public static List<object[]> Read(string from, string options) {
        var found = new List<object[]>(); var a = archive_read_new(); archive_read_support_format_all(a); archive_read_support_filter_all(a);
        int o = options == "" ? 0 : archive_read_set_options(a, options);
        int r = archive_read_open_filename_w(a, from, (UIntPtr)65536);
        if (r != 0 || o != 0) found.Add(new object[] { null, null, null, "options " + o + ", open " + r + " " + Error(a) });
        IntPtr e;
        while (r == 0 && (r = archive_read_next_header(a, out e)) >= -20 && r != 1) {
            string said = r == 0 ? "" : r + " " + Error(a);
            var raw = Bytes(archive_entry_pathname(e)); var wide = Marshal.PtrToStringUni(archive_entry_pathname_w(e));
            found.Add(new object[] { wide, raw, Bytes(archive_entry_pathname_utf8(e)), said }); r = 0;
        }
        if (r < 0) found.Add(new object[] { null, null, null, "stopped " + r + " " + Error(a) });
        archive_read_free(a); return found;
    }
}
'@
function Points($text) { if ($null -eq $text) { return 'NOTHING' }; (([char[]]$text) | ForEach-Object { if ([int]$_ -ge 32 -and [int]$_ -lt 127) { "$_" } else { "<$(([int]$_).ToString('x4'))>" } }) -join '' }
function Hex($bytes) { if ($null -eq $bytes) { return 'NOTHING' }; ($bytes | ForEach-Object { if ($_ -ge 32 -and $_ -lt 127) { [string][char]$_ } else { "<$($_.ToString('x2'))>" } }) -join '' }
# Whether each name comes back as it was, character by character.
function Check($file, [string[]]$were, $options = '') {
    $found = [Lib]::Read($file, $options); $good = 0; $k = 0
    foreach ($f in $found) {
        $was = if ($k -lt $were.Count) { $were[$k] }; $k++
        if ($null -ne $f[0] -and [string]::Equals($was, $f[0], 'Ordinal')) { $good++; continue }
        Say "    was $(Points $was) | wide $(Points $f[0]) | code page $(Hex $f[1]) | UTF-8 $(Hex $f[2]) | $($f[3])"
    }
    Say "  $good of $($were.Count) names are the same$(if ($options) { ", with $options" })"
}

$c = { param($n) [string][char]$n }
$acute = & $c 0x301; $grave = & $c 0x300
$names = @(
    'plain.txt', "perch$(& $c 0xe9) $(& $c 0xe8) cos$(& $c 0xec).txt", "perche$acute e$grave cosi$grave.txt",
    "both $(& $c 0xe8).txt", "both e$grave.txt",
    (-join (0x395, 0x3bb, 0x3bb, 0x3b7, 0x3bd, 0x3b9, 0x3ba, 0x3ac | ForEach-Object { & $c $_ })) + '.txt', "greek $(& $c 0x3b1)$acute.txt",
    (-join (0x65e5, 0x672c, 0x8a9e | ForEach-Object { & $c $_ })) + '.txt', "kana $(& $c 0x30ac) $(& $c 0x30ab)$(& $c 0x3099).txt",
    "hangul $(& $c 0xac01) $(& $c 0x1100)$(& $c 0x1161)$(& $c 0x11a8).txt", "smile $([char]::ConvertFromUtf32(0x1f600)).txt",
    "family $([char]::ConvertFromUtf32(0x1f468))$(& $c 0x200d)$([char]::ConvertFromUtf32(0x1f469)).txt", "ohm $(& $c 0x2126) kelvin $(& $c 0x212a) angstrom $(& $c 0x212b).txt",
    "two marks a$(& $c 0x323)$(& $c 0x302) a$(& $c 0x302)$(& $c 0x323).txt", "arabic $(& $c 0x627)$(& $c 0x653).txt", "folder e$grave/inside e$grave.txt")

Part 'What it is'
Say "$([Lib]::Version()); code pages $([Globalization.CultureInfo]::CurrentCulture.TextInfo.ANSICodePage) and $([Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage)"

Part 'Written and read by it'
foreach ($kind in 'zip', '7z', 'tar') {
    foreach ($options in $(if ($kind -eq '7z') { @('') } else { @('', 'hdrcharset=UTF-8') })) {
        $file = "$root\own $($options.Length).$kind"
        Say "$kind $options"
        Say "  $([Lib]::Write($kind, $options, $file, $names))"
        # What is in the file itself, by a program that knows nothing of it.
        if ($kind -eq 'zip') {
            $z = [IO.Compression.ZipFile]::OpenRead($file); $all = @($z.Entries.FullName); $z.Dispose()
            Say "  .NET finds $(@(0..($names.Count - 1) | Where-Object { [string]::Equals($names[$_], $all[$_], 'Ordinal') }).Count) of $($names.Count) in the ZIP the same"
        }
        if ($kind -eq 'tar') {
            $s = [IO.File]::OpenRead($file); $t = [Formats.Tar.TarReader]::new($s); $all = @(while ($e = $t.GetNextEntry()) { $e.Name }); $t.Dispose(); $s.Dispose()
            Say "  .NET finds $(@(0..($names.Count - 1) | Where-Object { [string]::Equals($names[$_], $all[$_], 'Ordinal') }).Count) of $($names.Count) in the TAR the same"
        }
        Check $file $names
        if ($kind -ne '7z') { Check $file $names 'hdrcharset=UTF-8' }
    }
}

Part 'Written by others'
function Made($file, $encoding, $all, [switch]$unmarked) {
    $s = [IO.File]::Create($file); $z = [IO.Compression.ZipArchive]::new($s, 'Create', $false, $encoding)
    foreach ($n in $all) { $z.CreateEntry($n).Open().Dispose() }
    $z.Dispose(); $s.Dispose()
    if (-not $unmarked) { return }
    # Without the mark that says that names are in UTF-8, as on a Mac.
    $b = [IO.File]::ReadAllBytes($file)
    for ($k = 0; $k -lt $b.Length - 10; $k++) {
        if ($b[$k] -ne 0x50 -or $b[$k + 1] -ne 0x4b) { continue }
        if ($b[$k + 2] -eq 3 -and $b[$k + 3] -eq 4) { $b[$k + 7] = $b[$k + 7] -band 0xf7 }
        if ($b[$k + 2] -eq 1 -and $b[$k + 3] -eq 2) { $b[$k + 9] = $b[$k + 9] -band 0xf7 }
    }
    [IO.File]::WriteAllBytes($file, $b)
}
Say 'a ZIP with names marked as UTF-8'
Made "$root\marked.zip" $utf8 $names
Check "$root\marked.zip" $names
Check "$root\marked.zip" $names 'hdrcharset=UTF-8'
Say 'the same without the mark, as a Mac makes it'
Made "$root\mac.zip" $utf8 $names -unmarked
Check "$root\mac.zip" $names
Check "$root\mac.zip" $names 'hdrcharset=UTF-8'
foreach ($page in 437, 850, 1252) {
    Say "an old ZIP in code page $page"
    $old = @('plain.txt', "perch$(& $c 0xe9) $(& $c 0xe8).txt")
    Made "$root\old$page.zip" ([Text.CodePagesEncodingProvider]::Instance.GetEncoding($page)) $old
    foreach ($o in '', "hdrcharset=CP$page", 'hdrcharset=UTF-8') { Check "$root\old$page.zip" $old $o }
}
Say 'a TAR in the way of pax, and in the way of GNU'
foreach ($way in 'Pax', 'Gnu', 'Ustar') {
    $s = [IO.File]::Create("$root\$way.tar"); $w = [Formats.Tar.TarWriter]::new($s, [Formats.Tar.TarEntryFormat]$way)
    $type = "Formats.Tar.$($way)TarEntry" -as [type]
    foreach ($n in $names) { $w.WriteEntry($type::new([Formats.Tar.TarEntryType]::RegularFile, $n)) }
    $w.Dispose(); $s.Dispose()
    Say " $way"
    Check "$root\$way.tar" $names
    Check "$root\$way.tar" $names 'hdrcharset=UTF-8'
}
$seven = "$env:ProgramFiles\7-Zip\7z.exe"
if (Test-Path $seven) {
    Say 'by 7-Zip'
    $from = "$root\files"; New-Item -ItemType Directory $from | Out-Null
    foreach ($n in $names | Where-Object { $_ -notlike '*/*' }) { [IO.File]::WriteAllText("$from\$n", 'hi') }
    $there = @(Get-ChildItem -LiteralPath $from | ForEach-Object Name)
    foreach ($kind in '7z', 'zip') {
        & $seven a -bso0 -bsp0 "$root\seven.$kind" "$from\*" | Out-Null
        $read = @([Lib]::Read("$root\seven.$kind", '') | ForEach-Object { $_[0] })
        $lost = @($there | Where-Object { $n = $_; -not @($read | Where-Object { [string]::Equals($_, $n, 'Ordinal') }).Count })
        Say "  ${kind}: $($there.Count - $lost.Count) of $($there.Count) names are the same; not found: $(($lost | ForEach-Object { Points $_ }) -join ', ')"
    }
}

# Only our own new folder.
Remove-Item -LiteralPath "\\?\$root" -Recurse -Force -ErrorAction Ignore
exit 0
