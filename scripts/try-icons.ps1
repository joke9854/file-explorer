# Part of `try.ps1`: folders and icons beside each other in the grid. Runs at the end, when this script already counts in real dots.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = if (Test-Path $settings) { Get-Content $settings -Raw }

# A folder that only has a name in another language looks like all others, and one with another icon keeps it. Some name the usual icon as their own.
$kinds = (New-Item -ItemType Directory "$root/all kinds").FullName
foreach ($n in 'a plain', 'b named', 'c usual', 'd own', 'e pictures') { New-Item -ItemType Directory "$kinds/$n" | Out-Null }
function Desktop-Ini($folder, $line) {
    "[.ShellClassInfo]`r`n$line" | Set-Content "$folder/desktop.ini"
    [IO.File]::SetAttributes("$folder/desktop.ini", 'Hidden, System')
    (Get-Item $folder).Attributes += 'ReadOnly'
}
Desktop-Ini "$kinds/b named" 'LocalizedResourceName=@%SystemRoot%\system32\shell32.dll,-21770'
Desktop-Ini "$kinds/c usual" 'IconResource=%SystemRoot%\system32\imageres.dll,-3'
Desktop-Ini "$kinds/d own" 'IconResource=%SystemRoot%\system32\shell32.dll,43'
foreach ($i in 1..3) { Paint "$kinds/e pictures/$i.jpg" 900 600 (40, (70 * $i), 160) $jpeg }
Desktop-Ini "$kinds/e pictures" 'LocalizedResourceName=@%SystemRoot%\system32\shell32.dll,-21779'
Paint "$kinds/photo.jpg" 1500 1000 (200, 30, 120) $jpeg
foreach ($n in 'letter.docx', 'table.xlsx', 'notes.txt', 'paper.pdf', 'archive.zip', 'song.mp3') { [IO.File]::WriteAllBytes("$kinds/$n", [byte[]]::new(900)) }
foreach ($n in 'regedit.exe', 'explorer.exe', 'notepad.exe') { Copy-Item "$env:SystemRoot/$n" "$kinds/$n" }
$link = $shell.CreateShortcut("$kinds/shortcut.lnk")
$link.TargetPath = "$env:SystemRoot\regedit.exe"
$link.Save()

$home1 = "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace wide`n"
# Whether what is in the first tile is also in tile $n, without the names. Tiles are not a whole number of dots wide.
function Like-First($picture, $n) {
    $all = [Drawing.Bitmap]::new("$PWD/out/$picture.png")
    $p = [Drawing.Point]::new(0, 0)
    [Native.Mouse]::ClientToScreen((Window), [ref]$p) | Out-Null
    # The yellow of folders: where it begins in the first row, for each of them.
    $yellow = { param($c) $c.R -gt 180 -and $c.G -gt 120 -and $c.B -lt 130 }
    $starts = @(); $empty = 99
    foreach ($x in ($p.X + 210)..($p.X + 940)) {
        $here = $false
        foreach ($y in ($p.Y + 128)..($p.Y + 180)) { if (& $yellow $all.GetPixel($x, $y)) { $here = $true; break } }
        if ($here) { if ($empty -gt 20) { $starts += $x }; $empty = 0 } else { $empty++ }
    }
    $script:starts = $starts
    $other = 0; $dots = 0
    if ($starts.Count -ge $n) {
        foreach ($dx in 0..34) {
            foreach ($y in ($p.Y + 124)..($p.Y + 176)) {
                $a = $all.GetPixel($starts[0] + $dx, $y); $b = $all.GetPixel($starts[$n - 1] + $dx, $y)
                $dots++
                if ([Math]::Abs($a.R - $b.R) + [Math]::Abs($a.G - $b.G) + [Math]::Abs($a.B - $b.B) -gt 60) { $other++ }
            }
        }
    }
    $all.Dispose()
    "folders begin at $starts; tile $n has $other of $dots other dots than the first" | Out-Host
    $dots -gt 0 -and $other -lt 0.02 * $dots
}
$env:FILE_EXPLORER_LOOK = 'dark'
"${home1}pictures 48`n" | Set-Content $settings -NoNewline
Start-App "`"$kinds`""
Point 600 660
Start-Sleep 3
Shot 'kinds-dark-48'
Check (Like-First 'kinds-dark-48' 2) 'a folder that only has a name of its own looks like all others'
Check (Like-First 'kinds-dark-48' 3) 'and so does one that names the usual icon as its own'
Stop-App 'after the folders of all kinds'
foreach ($scale in 100, 125) {
    if ($scale -eq 125) {
        [Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
        Start-Sleep 2
    }
    foreach ($look in 'dark', 'light') {
        $env:FILE_EXPLORER_LOOK = $look
        foreach ($size in 48, 70, 128) {
            "${home1}pictures $size`n" | Set-Content $settings -NoNewline
            Start-App "`"$kinds`""
            if ($scale -eq 125 -and $size -eq 48) { "the window has $([Native.Screen]::GetDpiForWindow($app.MainWindowHandle)) dpi" }
            Point 600 560
            Start-Sleep 3
            Shot "kinds-$look-$size-$scale"
            if ($scale -eq 100 -and $size -eq 70) {
                # The same in the list, the preview and the tabs.
                Send '^g'
                Send '%p'
                Send 'b named'
                Start-Sleep 2
                Shot "kinds-$look-named"
                Send '{ESC}'
                Start-Sleep -Milliseconds 700
                Send 'd own'
                Start-Sleep 2
                Shot "kinds-$look-own"
            }
            Stop-App "after icons of $size in $look at $scale%"
        }
    }
    if ($scale -eq 100) {
        # The folders of Windows itself, some of which only have a name in another language.
        "${home1}pictures 70`npreview open`n" | Set-Content $settings -NoNewline
        Start-App "`"$env:SystemDrive/`""
        Start-Sleep 3
        Shot 'kinds-windows'
        Stop-App 'after the folders of Windows'
    }
}
[Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
Start-Sleep 2
$env:FILE_EXPLORER_LOOK = 'dark'
if ($settingsBefore) { $settingsBefore | Set-Content $settings -NoNewline } else { Remove-Item $settings -ErrorAction Ignore }
$wrongIcons = $wrong
$wrong = $null
