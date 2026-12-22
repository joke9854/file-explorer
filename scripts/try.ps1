# Runs the built program against test folders, takes a picture and measures it.
$ErrorActionPreference = 'Stop'
$exe = 'target/release/file-explorer.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-try-$PID"
New-Item -ItemType Directory out, "$root/names", "$root/big" -Force | Out-Null

1..50000 | ForEach-Object { [IO.File]::Create("$root/big/file number $_ with a fairly long name.txt").Dispose() }
foreach ($n in 'Projects 2026', 'vacanze_estate_sardegna_2025_originali') {
    New-Item -ItemType Directory "$root/names/$n" | Out-Null
}
foreach ($n in 'Quarterly financial report - final version (revised after review) 2026.xlsx',
    'IMG_20261222_184530_HDR_portrait_edited_copy_final_final.jpg', 'short.txt', 'invoice.pdf',
    'Meeting notes about the kitchen renovation.docx', "Citt$([char]0xE0) pi$([char]0xF9) bella.txt",
    'photo2.png', 'photo10.png', "$([char]0x65E5)$([char]0x672C)$([char]0x8A9E).txt",
    "party $([char]::ConvertFromUtf32(0x1F389)).png") {
    New-Item -ItemType File "$root/names/$n" | Out-Null
}

$p = Start-Process $exe "`"$root/names`"" -PassThru
Start-Sleep 5
if ($p.HasExited) { throw "It closed by itself, code $($p.ExitCode)" }
Add-Type -AssemblyName System.Drawing, System.Windows.Forms
[Windows.Forms.SendKeys]::SendWait('{F12}quart')
Start-Sleep 2
$screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
$picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
[Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
$picture.Save("$PWD/out/grid.png")
$p.CloseMainWindow() | Out-Null
if (-not $p.WaitForExit(5000)) { $p.Kill(); throw 'It did not close' }
if ($p.ExitCode -ne 0) { throw "It ended with code $($p.ExitCode)" }

$p = Start-Process $exe "--bench `"$PWD/out/bench.txt`" `"$root/big`"" -PassThru
if (-not $p.WaitForExit(60000)) { $p.Kill(); throw 'Measuring did not finish' }
$report = Get-Content out/bench.txt -Raw
if ($report -notmatch 'items: 50000') { throw "Wrong number of items: $report" }
$report
"::notice title=Measured on a GitHub machine without a graphics card::$($report.Trim() -replace "`r?`n", '%0A')"
Remove-Item $root -Recurse
