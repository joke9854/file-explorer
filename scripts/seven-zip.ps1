# Finds out what 7-Zip does, before anything is built on it. It checks nothing of ours and never fails.
# Runs only when a commit message contains [look archives]. Everything happens in a new temporary folder.
$ErrorActionPreference = 'Continue'
$ErrorView = 'ConciseView'
[Console]::OutputEncoding = [Text.UTF8Encoding]::new($false)
$root = Join-Path ([IO.Path]::GetTempPath()) "seven-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory $root | Out-Null
$utf8 = [Text.UTF8Encoding]::new($false)
function Say($what) { Write-Host $what }
function Part($what) { Write-Host "`n=== $what" }
Add-Type -TypeDefinition @"
using System; using System.Diagnostics; using System.IO; using System.Text; using System.Threading.Tasks;
public class Ran { public int Code; public byte[] Out; public string Err; public long Ms, Peak; public string Text { get { return new UTF8Encoding(false).GetString(Out); } } }
public static class Prog {
    // Nothing to read from, so a question cannot be waited for. Stopped after so many milliseconds.
    public static Ran Run(string exe, string dir, int most, byte[] give, params string[] args) {
        var i = new ProcessStartInfo(exe) { WorkingDirectory = dir, RedirectStandardInput = true, RedirectStandardOutput = true, RedirectStandardError = true, UseShellExecute = false, CreateNoWindow = true };
        foreach (var a in args) i.ArgumentList.Add(a);
        var w = Stopwatch.StartNew(); var r = new Ran();
        using (var p = Process.Start(i)) {
            var o = new MemoryStream(); var e = new MemoryStream();
            var t = Task.WhenAll(p.StandardOutput.BaseStream.CopyToAsync(o), p.StandardError.BaseStream.CopyToAsync(e));
            try { if (give != null) p.StandardInput.BaseStream.Write(give, 0, give.Length); p.StandardInput.Close(); } catch (IOException) { }
            while (!p.WaitForExit(20)) {
                try { p.Refresh(); r.Peak = Math.Max(r.Peak, p.PeakWorkingSet64); } catch { }
                if (w.ElapsedMilliseconds > most) { p.Kill(); r.Err = "STOPPED BY US "; break; }
            }
            p.WaitForExit(); t.Wait(5000); r.Code = p.ExitCode; r.Ms = w.ElapsedMilliseconds; r.Out = o.ToArray(); r.Err += new UTF8Encoding(false).GetString(e.ToArray()).Trim().Replace("\r", "").Replace("\n", " / ");
        }
        return r;
    }
    public static uint Crc(byte[] b, int at, int n) { uint c = 0xffffffff; for (int i = at; i < at + n; i++) { c ^= b[i]; for (int k = 0; k < 8; k++) c = (c & 1) != 0 ? (c >> 1) ^ 0xedb88320 : c >> 1; } return ~c; }
}
"@
$seven = if ($IsLinux) { '/usr/bin/7z' } else { "$env:ProgramFiles\7-Zip\7z.exe" }
$s = [IO.Path]::DirectorySeparatorChar
$always = '-sccUTF-8', '-scsUTF-8', '-bd', '-y'
function Seven($dir, [string[]]$more, $most = 60000, $give = $null) { [Prog]::Run($seven, $dir, $most, $give, $more) }
function Points($n) { (-join ($n.ToCharArray() | ForEach-Object { if ([int]$_ -lt 32 -or [int]$_ -gt 126) { '<{0:x}>' -f [int]$_ } else { $_ } })) }
# What the list of 7-Zip says, item by item.
function Items($text) {
    $all = [Collections.Generic.List[object]]::new(); $one = $null
    foreach ($line in $text -split "`r?`n") {
        if ($line -match '^Path = (.*)$') { $one = [ordered]@{ Path = $Matches[1] }; $all.Add($one) }
        elseif ($one -and $line -match '^([A-Z][A-Za-z ]+) =\s?(.*)$') { $one[$Matches[1]] = $Matches[2] }
    }
    , $all
}
function List($file, [string[]]$more = @()) { $r = Seven $root (@('l', '-slt', '-ba') + $always + $more + @('--', $file)); $r | Add-Member Items (Items $r.Text) -PassThru }
function Same($what, $wanted, $found) {
    $f = @($found | ForEach-Object { "$_".Replace('\', '/') })
    $lost = @($wanted | Where-Object { $n = $_; -not @($f | Where-Object { [string]::Equals($_, $n, 'Ordinal') }).Count })
    Say "  ${what}: $($wanted.Count - $lost.Count) of $($wanted.Count) names the same$(if ($lost) { '; lost: ' + (($lost | ForEach-Object { Points $_ }) -join ', ') + '; there: ' + (($f | ForEach-Object { Points $_ }) -join ', ') })"
}
function DotNet($kind, $file) {
    if ($kind -eq 'zip') { $z = [IO.Compression.ZipFile]::OpenRead($file); $z.Entries.FullName; $z.Dispose() }
    if ($kind -eq 'tar') { $f = [IO.File]::OpenRead($file); $t = [Formats.Tar.TarReader]::new($f); while ($e = $t.GetNextEntry()) { $e.Name }; $t.Dispose(); $f.Dispose() }
}
# Everything in one stream, cut up by the list: this way 7-Zip would write no file at all.
function Streamed($file, [string[]]$more = @()) {
    $l = List $file $more; $x = Seven $root (@('x', '-so') + $always + $more + @('--', $file)); $at = 0; $bad = 0; $checked = 0
    foreach ($i in $l.Items) {
        if ($i.Folder -eq '+' -or "$($i.Attributes)" -match '^D') { continue }
        $n = [int]("0" + $i.Size); if ($at + $n -gt $x.Out.Length) { $bad++; break }
        if ($i.CRC) { $checked++; if (('{0:X8}' -f [Prog]::Crc($x.Out, $at, $n)) -ne $i.CRC) { $bad++ } }
        $at += $n
    }
    Say "  in one stream: code $($x.Code), $($x.Out.Length) bytes, the list says $at, $checked checksums, $bad wrong $($x.Err)"
}

$c = { param($n) [string][char]$n }
$acute = & $c 0x301; $grave = & $c 0x300
$names = @(
    'plain.txt', "perch$(& $c 0xe9) $(& $c 0xe8) cos$(& $c 0xec).txt", "perche$acute e$grave cosi$grave.txt",
    "both $(& $c 0xe8).txt", "both e$grave.txt",
    ((-join (0x395, 0x3bb, 0x3bb, 0x3b7, 0x3bd, 0x3b9, 0x3ba, 0x3ac | ForEach-Object { & $c $_ })) + '.txt'), "greek $(& $c 0x3b1)$acute.txt",
    ((-join (0x65e5, 0x672c, 0x8a9e | ForEach-Object { & $c $_ })) + '.txt'), "kana $(& $c 0x30ac) $(& $c 0x30ab)$(& $c 0x3099).txt",
    "hangul $(& $c 0xac01) $(& $c 0x1100)$(& $c 0x1161)$(& $c 0x11a8).txt", "smile $([char]::ConvertFromUtf32(0x1f600)).txt",
    "family $([char]::ConvertFromUtf32(0x1f468))$(& $c 0x200d)$([char]::ConvertFromUtf32(0x1f469)).txt", "ohm $(& $c 0x2126) kelvin $(& $c 0x212a) angstrom $(& $c 0x212b).txt",
    "two marks a$(& $c 0x323)$(& $c 0x302) a$(& $c 0x302)$(& $c 0x323).txt", "arabic $(& $c 0x627)$(& $c 0x653).txt", "folder e$grave/inside e$grave.txt")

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

Part 'Where it is'
if (-not $IsLinux) {
    foreach ($v in 'Registry64', 'Registry32') { $k = [Microsoft.Win32.RegistryKey]::OpenBaseKey('LocalMachine', $v).OpenSubKey('SOFTWARE\7-Zip'); Say "  ${v}: $(if ($k) { ($k.GetValueNames() | ForEach-Object { "$_ = $($k.GetValue($_))" }) -join '; ' } else { 'nothing' })" }
    Get-ChildItem "$env:ProgramFiles\7-Zip" | ForEach-Object { Say "  $($_.Name) $($_.Length) $($_.VersionInfo.FileVersion)" }
    Say "  signed: $((Get-AuthenticodeSignature $seven).Status); who may write: $((Get-Acl $seven).Access | Where-Object { $_.FileSystemRights -match 'Write|Modify|Full' } | ForEach-Object { $_.IdentityReference })"
}
Say ((Seven $root @('i')).Text -split "`n" | Select-Object -First 3)

Part 'Names it writes'
$from = "$root${s}files"; New-Item -ItemType Directory $from | Out-Null
foreach ($n in $names) { $p = [IO.Path]::Combine($from, $n.Replace('/', "$s")); [IO.Directory]::CreateDirectory([IO.Path]::GetDirectoryName($p)) | Out-Null; [IO.File]::WriteAllText($p, "in $n", $utf8) }
$extra = '-begins with a line.txt', '@begins with at.txt', 'has [brackets] and !.txt', "it's 100% & more;.txt"
if (-not $IsLinux) { $extra += ' begins with a space.txt' }
foreach ($n in $extra) { [IO.File]::WriteAllText("$from$s$n", "in $n", $utf8) }
New-Item -ItemType Directory "$from${s}empty folder" | Out-Null
$all = @($names) + $extra
$list = "$root${s}list.txt"
[IO.File]::WriteAllLines($list, [string[]](@($all | ForEach-Object { $_.Replace('/', "$s") }) + 'empty folder'), $utf8)
# One by one, since one name that is refused in the list stops all the others.
foreach ($n in $all) { [IO.File]::WriteAllText("$root${s}one.txt", $n.Replace('/', "$s"), $utf8); $r = Seven $from (@('a', '-ttar', '-spd') + $always + @("-i@$root${s}one.txt", '--', "$root${s}one.tar")); if ($r.Code -ne 0) { Say "  refused in a list: $(Points $n) $($r.Err)" }; Remove-Item "$root${s}one.tar" -ErrorAction Ignore }
[IO.File]::WriteAllLines("$root${s}list16.txt", [string[]](Get-Content -LiteralPath $list), [Text.UnicodeEncoding]::new($false, $true)); $r = Seven $from (@('a', '-ttar', '-spd', '-sccUTF-8', '-y', '-scsUTF-16LE') + @("-i@$root${s}list16.txt", '--', "$root${s}one.tar")); Say "  a list in UTF-16: code $($r.Code) $($r.Err)"
foreach ($way in @('zip'), @('zip', '-mcu=on'), @('7z', '-mx1'), @('tar'), @('tar', '-mm=pax')) {
    $kind = $way[0]; $file = "$root${s}by seven $($way.Count) $($way[-1].Length).$kind"
    $more = @($way | Select-Object -Skip 1)
    $r = Seven $from (@('a', "-t$kind", '-spd') + $always + $more + @("-i@$list", '--', $file))
    Say "$way -> code $($r.Code) $($r.Err)"
    if ($kind -ne '7z') { Same '.NET' (@($all) + 'empty folder/') (DotNet $kind $file) }
    $l = List $file; Same 'its own list' (@($all) + 'empty folder') $l.Items.Path
    $to = "$root${s}out $($way -join ' ' -replace '[^a-z0-9 ]')"; $x = Seven $root (@('x', "-o$to") + $always + @('--', $file))
    Same "taken out (code $($x.Code))" $all (Get-ChildItem -LiteralPath $to -Recurse -File -Force | ForEach-Object { $_.FullName.Substring($to.Length + 1) })
    Streamed $file
    if ($kind -ne '7z' -and $way.Count -eq 1) { $l.Items[0].GetEnumerator() | ForEach-Object { "$($_.Key)=$($_.Value)" } | Join-String -Separator '; ' | ForEach-Object { Say "  first item: $_" } }
}

Part 'Names of others'
Made "$root${s}marked.zip" $utf8 $names; Made "$root${s}mac.zip" $utf8 $names -unmarked
$l = List "$root${s}marked.zip"; Same 'ZIP with the mark' $names $l.Items.Path
$l = List "$root${s}mac.zip"; Same 'ZIP without it' $names $l.Items.Path
$l = List "$root${s}mac.zip" '-mcp=65001'; Same 'ZIP without it, told UTF-8' $names $l.Items.Path
foreach ($page in 437, 850, 1252) {
    $old = @('plain.txt', "perch$(& $c 0xe9) $(& $c 0xe8).txt")
    Made "$root${s}old$page.zip" ([Text.CodePagesEncodingProvider]::Instance.GetEncoding($page)) $old
    $l = List "$root${s}old$page.zip"; Same "old ZIP in $page" $old $l.Items.Path
    $l = List "$root${s}old$page.zip" "-mcp=$page"; Same "old ZIP in $page, told so" $old $l.Items.Path
}
foreach ($way in 'Pax', 'Gnu', 'Ustar') {
    $f = [IO.File]::Create("$root$s$way.tar"); $w = [Formats.Tar.TarWriter]::new($f, [Formats.Tar.TarEntryFormat]$way)
    $type = "Formats.Tar.$($way)TarEntry" -as [type]
    foreach ($n in $names) { $w.WriteEntry($type::new([Formats.Tar.TarEntryType]::RegularFile, $n)) }
    $w.Dispose(); $f.Dispose()
    $l = List "$root$s$way.tar"; Same "TAR $way (code $($l.Code) $($l.Err), $((Get-Item "$root$s$way.tar").Length) bytes)" $names $l.Items.Path
}

Part 'Names that Windows cannot have'
$odd = 'CON.txt', 'nul', 'ends with a dot.', 'ends with a space ', 'a:b.txt', 'what?.txt', "line`nPath = made up`nSize = 5.txt", "tab`there.txt", '../up.txt', '../../up2.txt', '/from the top.txt', 'C:/x.txt', 'C:\y.txt', '\\server\share\z.txt', 'back\slash.txt', 'twin.txt', 'TWIN.txt', 'twice.txt', 'twice.txt', 'a file', 'a file/in it.txt', './here.txt', 'deep//double.txt', "rtl $(& $c 0x202e)txt.exe"
$f = [IO.File]::Create("$root${s}odd.zip"); $z = [IO.Compression.ZipArchive]::new($f, 'Create', $false, $utf8)
$k = 0; foreach ($n in $odd) { $k++; $e = $z.CreateEntry($n).Open(); $b = $utf8.GetBytes("number $k"); $e.Write($b, 0, $b.Length); $e.Dispose() }
$z.Dispose(); $f.Dispose()
$l = List "$root${s}odd.zip"; Say "  listed with code $($l.Code) $($l.Err): $($l.Items.Count) items for $($odd.Count)"
Say ($l.Text -split "`n" | Where-Object { $_ -match '^Path' -or $_ -match '^Size = 5' } | ForEach-Object { "    $(Points $_)" } | Join-String -Separator "`n")
$x = Seven $root (@('x', "-o$root${s}deep${s}er${s}odd") + $always + @('--', "$root${s}odd.zip")); Say "  taken out: code $($x.Code) $($x.Err)"
Get-ChildItem -LiteralPath "$root${s}deep" -Recurse -File -Force | ForEach-Object { Say "    $(Points $_.FullName.Substring($root.Length)): $([IO.File]::ReadAllText("$(if (-not $IsLinux) { '\\?\' })$($_.FullName)"))" }
Streamed "$root${s}odd.zip"
$x = Seven $root (@('x', '-so') + $always + @('--', "$root${s}odd.zip")); Say "  the stream: $($x.Text)"

Part 'Links'
$f = [IO.File]::Create("$root${s}links.tar"); $w = [Formats.Tar.TarWriter]::new($f, 'Pax')
foreach ($e in @('RegularFile', 'real.txt', $null), @('SymbolicLink', 'soft.txt', '../../outside.txt'), @('HardLink', 'hard.txt', 'real.txt'), @('SymbolicLink', 'folder link', '../..'), @('RegularFile', 'folder link/through.txt', $null), @('RegularFile', 'last.txt', $null)) {
    $t = [Formats.Tar.PaxTarEntry]::new([Formats.Tar.TarEntryType]$e[0], $e[1]); if ($e[2]) { $t.LinkName = $e[2] } else { $t.DataStream = [IO.MemoryStream]::new($utf8.GetBytes("in $($e[1]);")) }; $w.WriteEntry($t)
}
$w.Dispose(); $f.Dispose()
$l = List "$root${s}links.tar"; $l.Items | ForEach-Object { Say "  $(($_.GetEnumerator() | Where-Object { $_.Value -and $_.Key -in 'Path', 'Size', 'Mode', 'Symbolic Link', 'Hard Link', 'Attributes', 'Folder' } | ForEach-Object { "$($_.Key)=$($_.Value)" }) -join '; ')" }
$x = Seven $root (@('x', '-so') + $always + @('--', "$root${s}links.tar")); Say "  the stream: code $($x.Code) '$($x.Text)' $($x.Err)"
$x = Seven $root (@('x', "-o$root${s}links out") + $always + @('--', "$root${s}links.tar")); Say "  taken out: code $($x.Code) $($x.Err): $((Get-ChildItem -LiteralPath "$root${s}links out" -Force -ErrorAction Ignore | ForEach-Object { "$($_.Name) $($_.LinkType) $($_.Target)" }) -join ', ')"
New-Item -ItemType Directory "$root${s}src${s}real", "$root${s}elsewhere" | Out-Null; 'x' | Set-Content "$root${s}elsewhere${s}secret.txt"; 'x' | Set-Content "$root${s}src${s}real${s}a.txt"
New-Item -ItemType $(if ($IsLinux) { 'SymbolicLink' } else { 'Junction' }) "$root${s}src${s}joined" -Target "$root${s}elsewhere" | Out-Null
$r = Seven $root (@('a', '-tzip') + $always + @('--', "$root${s}src.zip", 'src')); Say "  a folder with a link in it is packed with: $((DotNet zip "$root${s}src.zip") -join ', ')"

Part 'Twins and doubles, chosen by a list'
[IO.File]::WriteAllLines("$root${s}some.txt", [string[]]('twin.txt', 'a file'), $utf8)
$x = Seven $root (@('x', '-so', '-spd') + $always + @("-i@$root${s}some.txt", '--', "$root${s}odd.zip")); Say "  asked for twin.txt and 'a file': '$($x.Text)' code $($x.Code)"

Part 'What goes wrong'
$big = [byte[]]::new(3MB); [Random]::new(1).NextBytes($big); [IO.File]::WriteAllBytes("$from${s}noise.bin", $big)
foreach ($kind in 'zip', '7z', 'tar') {
    $file = "$root${s}whole.$kind"; $r = Seven $from (@('a', "-t$kind", '-mx1') + $always + @('--', $file, 'noise.bin', 'plain.txt')); $b = [IO.File]::ReadAllBytes($file)
    $h = [byte[]]$b.Clone(); foreach ($i in 0..50) { $h[1500000 + $i] = $h[1500000 + $i] -bxor 0x55 }; [IO.File]::WriteAllBytes("$root${s}hurt.$kind", $h)
    [IO.File]::WriteAllBytes("$root${s}cut.$kind", $b[0..2000000])
    foreach ($w in 'whole', 'hurt', 'cut') { $l = List "$root$s$w.$kind"; $x = Seven $root (@('x', '-so') + $always + @('--', "$root$s$w.$kind")); Say "  $w ${kind}: list $($l.Code) ($($l.Items.Count) items) $($l.Err); out $($x.Code), $($x.Out.Length) bytes, $($x.Err)" }
}
[IO.File]::WriteAllText("$root${s}no.zip", 'this is no archive'); $l = List "$root${s}no.zip"; Say "  no archive: $($l.Code) $($l.Err)"
$l = List "$root${s}not there.zip"; Say "  not there: $($l.Code) $($l.Err)"
[IO.File]::WriteAllBytes("$root${s}wrongly named.zip", [IO.File]::ReadAllBytes("$root${s}whole.7z")); $l = List "$root${s}wrongly named.zip"; Say "  a 7z called zip: $($l.Code), $($l.Items.Count) items $($l.Err)"
[IO.File]::WriteAllLines("$root${s}gone.txt", [string[]]('plain.txt', 'not there.txt'), $utf8)
$r = Seven $from (@('a', '-tzip', '-spd') + $always + @("-i@$root${s}gone.txt", '--', "$root${s}gone.zip")); Say "  a file that is gone when packing: code $($r.Code) $($r.Err); made: $(Test-Path "$root${s}gone.zip")"
if (-not $IsLinux) {
    $held = [IO.File]::Open("$from\plain.txt", 'Open', 'ReadWrite', 'None'); [IO.File]::WriteAllLines("$root\held.txt", [string[]]('plain.txt', 'noise.bin'), $utf8)
    $r = Seven $from (@('a', '-tzip', '-spd') + $always + @("-i@$root\held.txt", '--', "$root\held.zip")); Say "  a file in use when packing: code $($r.Code) $($r.Err); in it: $((DotNet zip "$root\held.zip") -join ', ')"; $held.Dispose()
}

Part 'Passwords'
foreach ($way in @('zip', '-psecret'), @('7z', '-psecret'), @('7z', '-psecret', '-mhe=on')) {
    $file = "$root${s}locked$($way.Count).$($way[0])"; $r = Seven $from (@('a', "-t$($way[0])") + $way[1..9] + $always + @('--', $file, 'plain.txt', 'noise.bin'))
    $l = List $file; Say "  $($way -join ' '): list $($l.Code) after $($l.Ms) ms, encrypted: $(($l.Items | ForEach-Object { $_.Encrypted }) -join ''), $($l.Err)"
    foreach ($p in $null, '-p', '-pwrong', '-psecret') { $x = Seven $root (@('x', '-so') + $always + @($p | Where-Object { $_ }) + @('--', $file)) 8000; Say "    out with '$p': $($x.Code) after $($x.Ms) ms, $($x.Out.Length) bytes, $($x.Err)" }
}

Part 'Progress, stopping, speed and memory'
$many = "$root${s}many"; New-Item -ItemType Directory $many | Out-Null
$text = [Text.StringBuilder]::new(); $rand = [Random]::new(2); while ($text.Length -lt 60MB) { [void]$text.Append($rand.Next(100000)).Append(' some words that come again ') }
[IO.File]::WriteAllText("$many${s}text.txt", $text.ToString()); $half = [byte[]]::new(60MB); $rand.NextBytes($half); [IO.File]::WriteAllBytes("$many${s}noise.bin", $half)
$r = Seven $many (@('a', '-tzip', '-mx1', '-sccUTF-8', '-y', '-bsp1', '-bb0') + @('--', "$root${s}progress.zip", '.')); Say "  progress as it comes: $(Points $r.Text.Substring(0, [Math]::Min(900, $r.Text.Length)))"
foreach ($way in @('zip', '-mx1'), @('zip', '-mx5'), @('7z', '-mx1'), @('7z', '-mx3'), @('7z', '-mx5'), @('7z', '-mx5', '-mmt2'), @('7z', '-mx9'), @('tar')) {
    $file = "$root${s}speed $($way -join '').$($way[0])"; $r = Seven $many (@('a', "-t$($way[0])") + @($way | Select-Object -Skip 1) + $always + @('--', $file, '.')) 300000
    $x = Seven $root (@('x', '-so') + $always + @('--', $file)) 300000
    Say "  $($way -join ' '): code $($r.Code), $([int]($r.Ms)) ms, $([int]($r.Peak / 1MB)) MB; $([int]((Get-Item $file).Length / 1MB)) MB; out: code $($x.Code), $($x.Ms) ms, $([int]($x.Peak / 1MB)) MB"
}
New-Item -ItemType Directory "$root${s}stop" | Out-Null
$r = Seven $many (@('a', '-t7z', '-mx9') + $always + @('--', "$root${s}stop${s}stopped.7z", '.')) 1500; Say "  ended by us while packing: code $($r.Code); left: $((Get-ChildItem "$root${s}stop" -Force | ForEach-Object { "$($_.Name) $($_.Length)" }) -join ', ')"
$zero = [byte[]]::new(200MB); [IO.File]::WriteAllBytes("$root${s}zero.bin", $zero); $r = Seven $root (@('a', '-t7z', '-mx1') + $always + @('--', "$root${s}bomb.7z", 'zero.bin')); $l = List "$root${s}bomb.7z"; Say "  200 MB of nothing: $((Get-Item "$root${s}bomb.7z").Length) bytes, the list says $($l.Items[0].Size)"

Part 'TAR in others, and the internet mark'
foreach ($k in 'gzip/tgz', 'bzip2/tbz2', 'xz/txz') {
    $t, $e = $k -split '/'; $r = Seven $root (@('a', "-t$t", '-mx1') + $always + @('--', "$root${s}packed.$e", "$root${s}Pax.tar")); $l = List "$root${s}packed.$e"
    $x = Seven $root (@('x', '-so') + $always + @('--', "$root${s}packed.$e")); $i = Seven $root (@('l', '-slt', '-ba', '-si', '-ttar') + $always) 60000 $x.Out
    Say "  ${e}: in it $(($l.Items | ForEach-Object { $_.Path }) -join ', '), size $($l.Items[0].Size); stream the same as the TAR: $([Linq.Enumerable]::SequenceEqual([byte[]]$x.Out, [IO.File]::ReadAllBytes("$root${s}Pax.tar"))); its list from a stream: $((Items $i.Text).Count) items, code $($i.Code)"
}
if (-not $IsLinux) {
    Set-Content -LiteralPath "$root\marked.zip" -Stream Zone.Identifier "[ZoneTransfer]`r`nZoneId=3"
    foreach ($m in @(), '-snz', '-snz1', '-snz2') { $to = "$root\zone$m"; $x = Seven $root (@('x', "-o$to") + $always + $m + @('--', "$root\marked.zip")); Say "  '$m': code $($x.Code) $($x.Err), marked: $(@(Get-ChildItem -LiteralPath $to -Recurse -File -ErrorAction Ignore | Where-Object { Get-Item -LiteralPath $_.FullName -Stream Zone.Identifier -ErrorAction Ignore }).Count)" }
}

# Only our own new folder.
[IO.Directory]::Delete("$(if (-not $IsLinux) { '\\?\' })$root", $true)
exit 0
