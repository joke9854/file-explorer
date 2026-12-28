# Finds out what the tar.exe of Windows can do, before anything is built on it. It checks nothing of ours and never fails.
# Runs only when a commit message contains [look archives]. Everything happens in a new temporary folder.
$ErrorActionPreference = 'Continue'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$tar = "$env:SystemRoot\System32\tar.exe"
$root = Join-Path ([IO.Path]::GetTempPath()) "archives-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory $root | Out-Null
$utf8 = [Text.UTF8Encoding]::new($false)
function Say($what) { Write-Host $what }
function Part($what) { Write-Host "`n=== $what" }
# Runs it without a window and with nothing to read, so that a question cannot make it wait for ever.
function Tar([string[]]$with, $in = $root, $seconds = 120, [switch]$quiet) {
    $i = [Diagnostics.ProcessStartInfo]::new($tar)
    foreach ($a in $with) { $i.ArgumentList.Add($a) }
    $i.WorkingDirectory = $in
    $i.UseShellExecute = $false
    $i.CreateNoWindow = $true
    $i.RedirectStandardInput = $i.RedirectStandardOutput = $i.RedirectStandardError = $true
    $i.StandardOutputEncoding = $i.StandardErrorEncoding = [Text.Encoding]::Latin1
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $p = [Diagnostics.Process]::Start($i)
    $p.StandardInput.Close()
    $o = $p.StandardOutput.ReadToEndAsync()
    $e = $p.StandardError.ReadToEndAsync()
    $most = 0
    while (-not $p.WaitForExit(20)) {
        try { $p.Refresh(); $most = [Math]::Max($most, $p.PeakWorkingSet64) } catch { }
        if ($clock.Elapsed.TotalSeconds -gt $seconds) { $p.Kill(); $p.WaitForExit(); $late = $true; break }
    }
    $r = [pscustomobject]@{ Code = $p.ExitCode; Out = $o.Result; Err = $e.Result; Ms = $clock.ElapsedMilliseconds; Mb = [Math]::Round($most / 1MB); Late = [bool]$late }
    if (-not $quiet) {
        $text = ($r.Err + $r.Out).Trim()
        Say "tar $($with -join ' ')`n  -> $($r.Code)$(if ($late) { ' KILLED, too slow' }), $($r.Ms) ms, $($r.Mb) MB: $($text.Substring(0, [Math]::Min(500, $text.Length)))"
    }
    $r
}
function Hex($text) { ([Text.Encoding]::Latin1.GetBytes($text) | ForEach-Object { $_.ToString('x2') }) -join ' ' }
# Everything in a folder: names with their real characters, sizes, times and what is special.
function Tree($of) {
    $of = (Get-Item -LiteralPath $of).FullName
    Get-ChildItem -LiteralPath "\\?\$of" -Recurse -Force | ForEach-Object {
        $name = $_.FullName.Substring($_.FullName.IndexOf($of) + $of.Length + 1)
        if ($name.Length -gt 90) { $name = $name.Substring(0, 30) + "...($($name.Length))" }
        "$name | $(if ($_.PSIsContainer) { 'folder' } else { $_.Length }) | $($_.LastWriteTimeUtc.ToString('yyyy-MM-dd HH:mm:ss.fffffff')) | $($_.Attributes)"
    } | Sort-Object
}
function Same($a, $b) {
    $d = Compare-Object @(Tree $a) @(Tree $b)
    if ($d) { $d | ForEach-Object { Say "  $(if ($_.SideIndicator -eq '<=') { 'was' } else { 'now' }): $($_.InputObject)" } } else { Say '  everything is the same' }
}

Part 'What it is'
(Get-Item $tar).VersionInfo | ForEach-Object { Say "$($_.FileVersion) $($_.FileDescription), Windows $([Environment]::OSVersion.Version), $((Get-Item $tar).Length) bytes" }
Tar '--version' | Out-Null
$h = Tar '--help' -quiet; Say $h.Out
Say "code pages: $([Globalization.CultureInfo]::CurrentCulture.TextInfo.ANSICodePage) and $([Globalization.CultureInfo]::CurrentCulture.TextInfo.OEMCodePage)"
$long = (Get-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem).LongPathsEnabled
Say "long paths are turned on for this machine: $long"
Get-ChildItem "$env:SystemRoot\System32\archiveint.dll", "$env:SystemRoot\System32\zipfldr.dll" -ErrorAction Ignore | ForEach-Object { Say "$($_.Name) $($_.VersionInfo.FileVersion), $($_.Length) bytes" }
$own = [Text.Encoding]::Latin1.GetString([IO.File]::ReadAllBytes($tar))
Say "it uses archiveint.dll: $($own -match 'archiveint'); it says it can take long paths: $($own -match 'longPathAware'); it wants UTF-8: $($own -match 'activeCodePage')"
if (Test-Path "$env:SystemRoot\System32\archiveint.dll") {
    $lib = [Runtime.InteropServices.NativeLibrary]::Load("$env:SystemRoot\System32\archiveint.dll")
    foreach ($f in 'archive_version_details', 'archive_write_set_format_zip', 'archive_write_set_format_7zip', 'archive_write_set_format_pax_restricted', 'archive_write_open_filename_w', 'archive_write_set_options', 'archive_entry_copy_pathname_w', 'archive_entry_pathname_w', 'archive_read_open_filename_w', 'archive_read_support_format_all', 'archive_read_data_block', 'archive_write_data', 'archive_entry_set_mtime') {
        $at = [IntPtr]::Zero
        Say "  $f $([Runtime.InteropServices.NativeLibrary]::TryGetExport($lib, $f, [ref]$at))"
    }
}

Part 'Files to try with'
$from = "$root\from"
New-Item -ItemType Directory "$from\Una cartella\vuota", "$from\Übung" | Out-Null
$names = 'plain.txt', "perché è così.txt", 'Ελληνικά.txt', '日本語.txt', 'smile 😀.txt', '-dash.txt', '@at.txt', "it's 100% & [a] {b} #1; =.txt"
foreach ($n in $names) { [IO.File]::WriteAllText("$from\$n", "This is $n") }
[IO.File]::WriteAllText("$from\Una cartella\e un file.txt", 'inside')
[IO.File]::WriteAllText("$from\Übung\decomposed e$([char]0x301).txt", 'inside')
[IO.File]::WriteAllText("$from\hidden.txt", 'hidden'); (Get-Item "$from\hidden.txt").Attributes = 'Hidden'
[IO.File]::WriteAllText("$from\read only.txt", 'read only'); (Get-Item "$from\read only.txt").Attributes = 'ReadOnly'
[IO.File]::WriteAllText("$from\empty.txt", '')
$times = @{ 'plain.txt' = '2001-07-15T10:11:13.1234567Z'; "perché è così.txt" = '2024-01-15T10:11:12Z'; '日本語.txt' = '1975-05-05T05:05:05Z'; '-dash.txt' = '2050-06-01T00:00:01Z' }
foreach ($n in $times.Keys) { [IO.File]::SetLastWriteTimeUtc("$from\$n", [DateTime]::Parse($times[$n], $null, 'AdjustToUniversal')) }
$deep = "$from\deep"
foreach ($k in 1..9) { $deep += "\a folder with a fairly long name $k" }
[IO.Directory]::CreateDirectory("\\?\$deep") | Out-Null
[IO.File]::WriteAllText("\\?\$deep\at the end.txt", 'deep')
Say "the longest path has $("$deep\at the end.txt".Length) characters"
Tree $from | ForEach-Object { Say "  $_" }

Part 'Names, dates and long paths, given as arguments'
$all = (Get-ChildItem -LiteralPath $from -Force).Name | ForEach-Object { "./$_" }
foreach ($enabled in 0, 1) {
    Set-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled $enabled
    foreach ($kind in 'zip', '7z', 'tar', 'tar.gz') {
        Say "`n--- $kind, long paths of Windows: $enabled"
        $out = "$root\args $enabled.$kind"
        Tar (@('-a', '-cf', $out) + $all) $from | Out-Null
        $to = "$root\args $enabled $kind"
        New-Item -ItemType Directory $to | Out-Null
        Tar '-xf', $out $to | Out-Null
        Same $from $to
        if ($kind -eq 'zip') {
            $z = [IO.Compression.ZipFile]::OpenRead($out)
            $z.Entries | ForEach-Object { Say "  .NET reads: $(if ($_.FullName.Length -gt 90) { '(long)' } else { $_.FullName }) | $($_.LastWriteTime) | $($_.Length)" }
            $z.Dispose()
            Say '  Explorer reads:'
            (New-Object -ComObject Shell.Application).NameSpace($out).Items() | ForEach-Object { Say "    $($_.Name) | $($_.ModifyDate)" }
        }
    }
}
Set-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled 0

Part 'Other ways to give it names'
$list = "$root\list.txt"
foreach ($way in 'UTF-8', 'UTF-8 with zeros', 'UTF-16') {
    Say "`n--- a list in $way"
    $n = $names | ForEach-Object { "./$_" }
    switch ($way) {
        'UTF-8' { [IO.File]::WriteAllText($list, ($n -join "`n") + "`n", $utf8); $null_ = @() }
        'UTF-8 with zeros' { [IO.File]::WriteAllText($list, ($n -join "`0") + "`0", $utf8); $null_ = @('--null') }
        'UTF-16' { [IO.File]::WriteAllText($list, ($n -join "`n") + "`n", [Text.Encoding]::Unicode); $null_ = @() }
    }
    Tar (@('-a', '-cf', "$root\list.zip") + $null_ + @('-T', $list)) $from | Out-Null
    if (Test-Path "$root\list.zip") { $t = Tar '-tf', "$root\list.zip" -quiet; Say "  $($utf8.GetString([Text.Encoding]::Latin1.GetBytes($t.Out)) -replace '\r?\n', ' | ')"; Remove-Item "$root\list.zip" }
}
Say "`n--- the whole folder, and options for names"
foreach ($with in @(), @('--options', 'hdrcharset=UTF-8'), @('--format', 'pax')) {
    $kind = if ($with -contains 'pax') { 'tar' } else { 'zip' }
    Tar (@('-a', '-cf', "$root\whole.$kind") + $with + @('-C', $from, '.')) | Out-Null
    $to = "$root\whole $($with -join '')" -replace '[=]', ''
    New-Item -ItemType Directory $to -Force | Out-Null
    Tar '-xf', "$root\whole.$kind" $to | Out-Null
    Same $from $to
}
Say "`n--- paths that begin with \\?\"
Tar '-a', '-cf', "\\?\$root\exact.zip", '-C', "\\?\$from", 'plain.txt', 'deep' | Out-Null
$t = Tar '-tvf', "$root\exact.zip" -quiet; Say "  $($t.Out)"
New-Item -ItemType Directory "$root\exact" | Out-Null
Tar '-xf', "\\?\$root\exact.zip", '-C', "\\?\$root\exact" | Out-Null
Tree "$root\exact" | ForEach-Object { Say "  $_" }
Say "`n--- names that begin with @ or - without ./"
Tar '-a', '-cf', "$root\at.zip", '@at.txt' $from | Out-Null
Tar '-a', '-cf', "$root\dash.zip", '--', '-dash.txt' $from | Out-Null
Say "`n--- the archive itself has a name that is not in the code page"
Tar '-a', '-cf', "$root\日本 😀.zip", './plain.txt' $from | Out-Null
Get-ChildItem $root -Filter *.zip | ForEach-Object { Say "  $($_.Name)" }
Say "`n--- what -v writes, for progress"
$v = Tar '-a', '-cvf', "$root\v.zip", './plain.txt', "./perché è così.txt", './日本語.txt', './Una cartella' $from
Say "  bytes: $(Hex $v.Err)"
$v = Tar '-xvf', "$root\v.zip" (New-Item -ItemType Directory "$root\v").FullName
Say "  bytes: $(Hex $v.Err)"

Part 'Special files'
$odd = "$root\odd"
New-Item -ItemType Directory "$odd\target" | Out-Null
[IO.File]::WriteAllText("$odd\target\t.txt", 'target'); [IO.File]::WriteAllText("$odd\plain.txt", 'plain')
[IO.File]::WriteAllText("$odd\plain.txt:second", 'a second stream')
New-Item -ItemType Junction "$odd\junction" -Target "$odd\target" | Out-Null
New-Item -ItemType SymbolicLink "$odd\link.txt" -Target "$odd\plain.txt" | Out-Null
[IO.File]::WriteAllText("$odd\locked.txt", 'locked')
$held = [IO.File]::Open("$odd\locked.txt", 'Open', 'ReadWrite', 'None')
foreach ($kind in 'zip', '7z', 'tar') {
    Tar '-a', '-cf', "$root\odd.$kind", '-C', $odd, '.' | Out-Null
    $t = Tar '-tvf', "$root\odd.$kind" -quiet; Say $t.Out
    New-Item -ItemType Directory "$root\odd $kind" | Out-Null
    Tar '-xf', "$root\odd.$kind" "$root\odd $kind" | Out-Null
    Tree "$root\odd $kind" | ForEach-Object { Say "  $_" }
}
$held.Dispose()
Tar '-a', '-cf', "$root\missing.zip", './plain.txt', './not there.txt' $odd | Out-Null
Say "  left behind: $((Get-Item "$root\missing.zip" -ErrorAction Ignore).Length) bytes"

# The slow parts are known since 8f046f8; the notes are in PLAN.md.
if ($env:SLOW) {
Part 'Strength, time and memory'
$big = "$root\big"
New-Item -ItemType Directory $big | Out-Null
$random = [Random]::new(7)
$words = 1..4000 | ForEach-Object { -join (1..$random.Next(3, 11) | ForEach-Object { [char]$random.Next(97, 123) }) }
$text = [Text.StringBuilder]::new()
while ($text.Length -lt 60MB) { [void]$text.Append($words[[int]($random.NextDouble() * $random.NextDouble() * 3999)]).Append(' ') }
[IO.File]::WriteAllText("$big\text.txt", $text.ToString()); $text = $null
$noise = [byte[]]::new(60MB); $random.NextBytes($noise); [IO.File]::WriteAllBytes("$big\like photos.jpg", $noise); $noise = $null
Copy-Item "$env:SystemRoot\explorer.exe" $big
Say "$([Environment]::ProcessorCount) processors, $([Math]::Round((Get-ChildItem $big | Measure-Object Length -Sum).Sum / 1MB, 1)) MB"
foreach ($try in @(
        @('zip'), @('zip', 'zip:compression-level=0'), @('zip', 'zip:compression-level=1'), @('zip', 'zip:compression-level=9'), @('zip', 'zip:compression=store'), @('zip', 'zip:compression=zstd'), @('zip', 'zip:threads=4'), @('zip', 'zip:encryption=aes256'),
        @('7z'), @('7z', '7zip:compression-level=1'), @('7z', '7zip:compression-level=9'), @('7z', '7zip:compression=lzma2'), @('7z', '7zip:compression=lzma2,7zip:compression-level=1'), @('7z', '7zip:compression=zstd'), @('7z', '7zip:compression=copy'), @('7z', '7zip:compression=lzma2,7zip:threads=4'),
        @('tar'), @('tar.gz'), @('tar.xz'), @('tar.xz', 'xz:threads=4'), @('tar.zst'), @('tar.bz2'))) {
    $out = "$root\big.$($try[0])"
    $with = @('-a', '-cf', $out) + $(if ($try[1]) { @('--options', $try[1]) }) + @('-C', $big, '.')
    $r = Tar $with -quiet -seconds 150
    $size = [Math]::Round((Get-Item $out -ErrorAction Ignore).Length / 1MB, 1)
    $x = "$root\big out"; New-Item -ItemType Directory $x -Force | Out-Null
    $b = if ($r.Code -eq 0) { Tar '-xf', $out $x -quiet }
    $ok = $b -and -not (Compare-Object (Get-ChildItem $big | Get-FileHash).Hash (Get-ChildItem $x | Get-FileHash).Hash)
    Say "$($try -join ' '): $($r.Code)$(if ($r.Late) { ' KILLED' }), $size MB, $($r.Ms) ms, $($r.Mb) MB of memory; out again: $($b.Code), $($b.Ms) ms, $($b.Mb) MB, right: $ok $($r.Err.Trim())"
    Remove-Item $out, $x -Recurse -Force -ErrorAction Ignore
}

Part 'Stopping it'
foreach ($kind in 'zip', '7z') {
    $i = [Diagnostics.ProcessStartInfo]::new($tar); foreach ($a in '-a', '-cf', "$root\stop.$kind", '-C', $big, '.') { $i.ArgumentList.Add($a) }
    $i.CreateNoWindow = $true
    $before = (Get-ChildItem $env:TEMP -Force).Name
    $p = [Diagnostics.Process]::Start($i)
    foreach ($k in 1..4) { Start-Sleep -Milliseconds 200; Say "  ${kind}: after $(200 * $k) ms the file has $((Get-Item "$root\stop.$kind" -ErrorAction Ignore).Length) bytes" }
    $clock = [Diagnostics.Stopwatch]::StartNew()
    if (-not $p.HasExited) { $p.Kill(); $p.WaitForExit() }
    Say "  stopped in $($clock.ElapsedMilliseconds) ms, left $((Get-Item "$root\stop.$kind" -ErrorAction Ignore).Length) bytes"
    Remove-Item "$root\stop.$kind" -ErrorAction Continue
    Say "  can be removed: $(-not (Test-Path "$root\stop.$kind")); new in the folder for temporary files: $((Get-ChildItem $env:TEMP -Force).Name | Where-Object { $_ -notin $before })"
}

Part 'More than 4 GB'
$huge = "$root\huge"; New-Item -ItemType Directory $huge | Out-Null
fsutil file createnew "$huge\huge.bin" 4500000000 | Out-Null
foreach ($kind in 'zip', '7z') {
    $r = Tar '-a', '-cf', "$root\huge.$kind", '-C', $huge, '.' -seconds 150
    if ($r.Code -eq 0) { $t = Tar '-tvf', "$root\huge.$kind"; Say "  $((Get-Item "$root\huge.$kind").Length) bytes" }
    Remove-Item "$root\huge.$kind" -ErrorAction Ignore
}
Remove-Item $huge -Recurse
}

Part 'Taking out what is there already'
Tar '-a', '-cf', "$root\simple.zip", './plain.txt', "./perché è così.txt", './Una cartella' $from | Out-Null
$r = "$root\over"; New-Item -ItemType Directory $r | Out-Null
[IO.File]::WriteAllText("$r\plain.txt", 'MINE')
Tar '-xkf', "$root\simple.zip", './plain.txt' $r | Out-Null
Say "  with -k: $([IO.File]::ReadAllText("$r\plain.txt"))"
Tar '-xf', "$root\simple.zip", './plain.txt' $r | Out-Null
Say "  without: $([IO.File]::ReadAllText("$r\plain.txt"))"

Part 'Archives that mean harm, or come from elsewhere'
function Evil($name, $entries) {
    $file = "$root\$name.zip"
    $s = [IO.File]::Create($file); $z = [IO.Compression.ZipArchive]::new($s, 'Create')
    foreach ($e in $entries) { $w = [IO.StreamWriter]::new($z.CreateEntry($e).Open()); $w.Write("evil $e"); $w.Dispose() }
    $z.Dispose(); $s.Dispose()
    $to = "$root\cell $name\inner"; New-Item -ItemType Directory $to | Out-Null
    Say "`n--- $name"
    Tar '-xf', $file $to | Out-Null
    Tree "$root\cell $name" | ForEach-Object { Say "  $_" }
}
Evil 'up' @('../up.txt', 'a/../../up2.txt', '..\up3.txt', 'fine.txt')
Evil 'absolute' @('/absolute.txt', 'C:\evil-absolute.txt', 'C:evil-relative.txt', '\\?\C:\evil-exact.txt', '//server/share/x.txt', 'fine.txt')
Say "  at the top of C: $((Get-ChildItem C:\ -Filter '*evil*').Name) $((Get-ChildItem C:\ -Filter 'absolute*').Name)"
Evil 'names' @('CON', 'nul.txt', 'dot.', 'space ', 'a:stream', 'what?.txt', 'star*.txt', 'pipe|.txt', 'Case.txt', 'case.txt', 'fine.txt')
Say "`n--- a link that leads out, and a file through it"
$t = "$root\link.tar"
$block = {
    param($name, $type, $link, $body)
    $b = [byte[]]::new(512); $data = $utf8.GetBytes($body)
    $put = { param($s, $at) $x = $utf8.GetBytes($s); [Array]::Copy($x, 0, $b, $at, $x.Length) }
    & $put $name 0; & $put '0000644' 100; & $put '0000000' 108; & $put '0000000' 116
    & $put ([Convert]::ToString($data.Length, 8).PadLeft(11, '0')) 124; & $put '14000000000' 136; & $put '        ' 148; & $put $type 156; & $put $link 157; & $put 'ustar' 257; & $put '00' 263
    $sum = 0; foreach ($x in $b) { $sum += $x }
    & $put ([Convert]::ToString($sum, 8).PadLeft(6, '0')) 148; $b[154] = 0; $b[155] = 32
    $rest = [byte[]]::new([Math]::Ceiling($data.Length / 512) * 512); [Array]::Copy($data, $rest, $data.Length)
    , [byte[]]($b + $rest)
}
[IO.File]::WriteAllBytes($t, [byte[]]((& $block 'way' '2' '../outside' '') + (& $block 'way/through.txt' '0' '' 'evil') + [byte[]]::new(1024)))
New-Item -ItemType Directory "$root\cell link\inner", "$root\cell link\outside" | Out-Null
Tar '-xf', $t "$root\cell link\inner" | Out-Null
Tree "$root\cell link" | ForEach-Object { Say "  $_" }
Say "`n--- names in an old code page, as older programs write them"
$s = [IO.File]::Create("$root\old.zip"); $z = [IO.Compression.ZipArchive]::new($s, 'Create', $false, [Text.CodePagesEncodingProvider]::Instance.GetEncoding(850))
$z.CreateEntry("perché.txt").Open().Dispose(); $z.Dispose(); $s.Dispose()
New-Item -ItemType Directory "$root\old" | Out-Null
Tar '-xf', "$root\old.zip" "$root\old" | Out-Null
Tree "$root\old" | ForEach-Object { Say "  $_" }
Say "`n--- with a password, damaged, cut off, and no archive at all"
# One small file, encrypted the old way; the bytes need not be right, only the mark that says so.
$bytes = [IO.File]::ReadAllBytes("$root\simple.zip"); $bytes[6] = $bytes[6] -bor 1
for ($k = 0; $k -lt $bytes.Length - 4; $k++) { if ($bytes[$k] -eq 0x50 -and $bytes[$k + 1] -eq 0x4b -and $bytes[$k + 2] -eq 1 -and $bytes[$k + 3] -eq 2) { $bytes[$k + 8] = $bytes[$k + 8] -bor 1 } }
[IO.File]::WriteAllBytes("$root\password.zip", $bytes)
$bytes = [IO.File]::ReadAllBytes("$root\simple.zip")
[IO.File]::WriteAllBytes("$root\cut.zip", $bytes[0..([int]($bytes.Length / 2))])
[IO.File]::WriteAllText("$root\text.zip", 'no archive')
foreach ($n in 'password', 'cut', 'text') { New-Item -ItemType Directory "$root\x $n" | Out-Null; Tar '-xf', "$root\$n.zip" "$root\x $n" -seconds 10 | Out-Null; Say "  taken out: $(@(Get-ChildItem "$root\x $n" -Recurse).Count)" }
Say "`n--- the mark of files from the internet"
[IO.File]::WriteAllText("$root\simple.zip:Zone.Identifier", "[ZoneTransfer]`r`nZoneId=3`r`n")
New-Item -ItemType Directory "$root\mark" | Out-Null
Tar '-xf', "$root\simple.zip" "$root\mark" | Out-Null
Say "  is on what was taken out: $([bool](Get-Item "$root\mark\plain.txt" -Stream Zone.Identifier -ErrorAction Ignore))"

Part 'Which name it cannot take'
foreach ($n in $names) {
    $one = "$root\one"; New-Item -ItemType Directory $one | Out-Null; Copy-Item -LiteralPath "$from\$n" $one
    $a = Tar '-a', '-cf', "$root\one.zip", '-C', $one, '.' -quiet
    Say "  ${n}: $($a.Code) $($a.Err.Trim())"
    Remove-Item $one, "$root\one.zip" -Recurse -Force -ErrorAction Ignore
}

Part 'The library of Windows below it, archiveint.dll, with real names'
Add-Type -TypeDefinition @'
using System; using System.Collections.Generic; using System.IO; using System.Runtime.InteropServices; using System.Text;
public static class Lib {
    const string D = "archiveint.dll"; const CallingConvention C = CallingConvention.Cdecl;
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
    [DllImport(D, CallingConvention = C)] static extern int archive_read_open_filename_w(IntPtr a, [MarshalAs(UnmanagedType.LPWStr)] string f, UIntPtr n);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_next_header(IntPtr a, out IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_read_data(IntPtr a, byte[] b, UIntPtr n);
    [DllImport(D, CallingConvention = C)] static extern int archive_read_free(IntPtr a);
    [DllImport(D, CallingConvention = C)] static extern IntPtr archive_entry_pathname_w(IntPtr e);
    [DllImport(D, CallingConvention = C)] static extern long archive_entry_mtime(IntPtr e);
    static string Error(IntPtr a) { return Marshal.PtrToStringAnsi(archive_error_string(a)); }
    public static string Write(string kind, string to, string[] names, string[] files) {
        var said = new StringBuilder(); var a = archive_write_new();
        int r = kind == "zip" ? archive_write_set_format_zip(a) : kind == "7z" ? archive_write_set_format_7zip(a) : archive_write_set_format_pax_restricted(a);
        if (kind != "7z") r = Math.Min(r, archive_write_set_options(a, "hdrcharset=UTF-8"));
        r = Math.Min(r, archive_write_open_filename_w(a, to));
        said.Append("open " + r + " " + Error(a) + "; ");
        for (int i = 0; i < names.Length; i++) {
            var b = File.ReadAllBytes(files[i]); var e = archive_entry_new();
            archive_entry_copy_pathname_w(e, names[i]); archive_entry_set_size(e, b.Length); archive_entry_set_filetype(e, 0x8000); archive_entry_set_perm(e, 420);
            archive_entry_set_mtime(e, new DateTimeOffset(File.GetLastWriteTimeUtc(files[i])).ToUnixTimeSeconds(), 0);
            int h = archive_write_header(a, e); long w = b.Length == 0 ? 0 : (long)archive_write_data(a, b, (UIntPtr)b.Length);
            if (h != 0 || w != b.Length) said.Append(names[i] + ": " + h + " " + w + " " + Error(a) + "; ");
            archive_entry_free(e);
        }
        said.Append("close " + archive_write_close(a)); archive_write_free(a); return said.ToString();
    }
    public static string[] Read(string from) {
        var found = new List<string>(); var a = archive_read_new(); archive_read_support_format_all(a); archive_read_support_filter_all(a);
        int r = archive_read_open_filename_w(a, from, (UIntPtr)65536);
        if (r != 0) { found.Add("open " + r + " " + Error(a)); archive_read_free(a); return found.ToArray(); }
        IntPtr e; var b = new byte[65536];
        while ((r = archive_read_next_header(a, out e)) >= -20) {
            if (r == 1) break;
            var name = Marshal.PtrToStringUni(archive_entry_pathname_w(e)); long n = 0, got;
            while ((got = (long)archive_read_data(a, b, (UIntPtr)b.Length)) > 0) n += got;
            found.Add(name + " | " + n + (got < 0 ? " data " + got + " " + Error(a) : "") + " | " + archive_entry_mtime(e) + (r != 0 ? " | " + r + " " + Error(a) : ""));
        }
        if (r < 0) found.Add("stopped " + r + " " + Error(a));
        archive_read_free(a); return found.ToArray();
    }
}
'@
foreach ($kind in 'zip', '7z', 'tar') {
    # A name for the archive that tar.exe cannot take either, and a path longer than Windows usually allows.
    $out = "\\?\$deep\日本 😀.$kind"
    Say "`n--- $kind"
    Say "  $([Lib]::Write($kind, $out, [string[]]($names | ForEach-Object { "Übung 😀/$_" }), [string[]]($names | ForEach-Object { "$from\$_" })))"
    [Lib]::Read($out) | ForEach-Object { Say "  $_" }
    [IO.File]::Copy($out, "$root\lib.$kind")
    $to = "$root\lib $kind"; New-Item -ItemType Directory $to | Out-Null
    Tar '-xf', "$root\lib.$kind" $to | Out-Null
    Say '  taken out by tar.exe:'; Tree $to | ForEach-Object { Say "    $_" }
    Say '  Explorer reads:'
    (New-Object -ComObject Shell.Application).NameSpace("$root\lib.$kind").Items() | ForEach-Object { Say "    $($_.Name)"; $_.GetFolder.Items() | ForEach-Object { Say "      $($_.Name) | $($_.ModifyDate) | $($_.Size)" } }
}
Say "`n--- what it says about bad ones"
foreach ($n in 'password', 'cut', 'text', 'up', 'old') { Say "  ${n}:"; [Lib]::Read("$root\$n.zip") | ForEach-Object { Say "    $_" } }

# Only our own new folder, and what may have got out of it.
Remove-Item 'C:\evil-absolute.txt', 'C:\evil-exact.txt', 'C:\absolute.txt' -ErrorAction Ignore
if ($null -ne $long) { Set-ItemProperty HKLM:\SYSTEM\CurrentControlSet\Control\FileSystem LongPathsEnabled $long }
Get-ChildItem "\\?\$root" -Recurse -Force -File | Where-Object IsReadOnly | ForEach-Object { $_.IsReadOnly = $false }
Remove-Item -LiteralPath "\\?\$root" -Recurse -Force -ErrorAction Ignore
exit 0
