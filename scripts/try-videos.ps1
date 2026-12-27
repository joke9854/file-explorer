# Part of `try.ps1`: thumbnails that take long, as those of videos can with a codec of another maker. A small program that is as slow
# as its files say stands for that codec. Windows loads it in the same way.
$slow = 'C:\slow-thumbs'
$id = '{6F0F9B1E-5C2D-4B7A-9E1B-5B8F3C0A7D11}'
$wrong = [Collections.Generic.List[string]]::new()
Remove-Item $slow -Recurse -Force -ErrorAction Ignore
New-Item -ItemType Directory $slow | Out-Null
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making the slow program'
rustc --edition 2024 --crate-type cdylib -O scripts/slow-thumbs.rs -o "$slow\slow_thumbs.dll"
if ($LASTEXITCODE) { throw 'the slow program could not be built' }
# Loaded by another process with other rights, which must be able to write there too.
icacls $slow /grant '*S-1-1-0:(OI)(CI)F' /grant '*S-1-15-2-1:(OI)(CI)F' /setintegritylevel '(OI)(CI)low' | Out-Null
$classes = 'HKLM:\Software\Classes'
New-Item "$classes\CLSID\$id\InprocServer32" -Force -Value "$slow\slow_thumbs.dll" | Out-Null
New-ItemProperty "$classes\CLSID\$id\InprocServer32" ThreadingModel -Value Both | Out-Null
New-Item "$classes\.slowthumb\ShellEx\{E357FCCD-A995-4576-B01F-234630154E96}" -Force -Value $id | Out-Null
function Slow-Files($name, $times) {
    $folder = (New-Item -ItemType Directory "$root/$name").FullName
    $n = 0
    foreach ($time in $times) { $n++; [IO.File]::WriteAllText("$folder\video $($n.ToString('00')).slowthumb", "$time $($folder.GetHashCode())-$n") }
    $folder
}
function Slow-Log { if (Test-Path "$slow\log.txt") { Get-Content "$slow\log.txt"; Remove-Item "$slow\log.txt" } }
# What Windows does with them, without our program: one at a time and four at a time, short and long ones.
$told = [Collections.Generic.List[string]]::new()
foreach ($try in @(1, 300, 6), @(4, 300, 12), @(1, 3000, 3), @(4, 3000, 8), @(1, 12000, 2)) {
    $threads, $time, $count = $try
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "$count thumbnails of $time ms"
    $folder = Slow-Files "asked $threads $time" (@($time) * $count)
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $answers = [Thumbnail]::AskAll([string[]](Get-ChildItem $folder).FullName, $threads)
    $told.Add("$count of $time ms, $threads at a time: $($clock.ElapsedMilliseconds) ms, $($answers -join ', ')")
    Start-Sleep 2
    Slow-Log | ForEach-Object { "slow program: $_" }
}
# One that works from the third time on. Does Windows ask again at all?
$folder = Slow-Files 'asked again' @('100 2', '100 2')
foreach ($how in 0, 4) {
    $file = (Get-ChildItem $folder)[$how / 4].FullName
    $answers = foreach ($i in 1..4) { $h = if ($i -eq 1) { 0 } else { $how }; [Thumbnail]::Ask($file, $h); Start-Sleep 1 }
    $told.Add("fails twice, asked again $(if ($how) { 'with force' } else { 'as usual' }): $($answers -join ', '); stored: $([Thumbnail]::Ask($file, 1))")
    Slow-Log | ForEach-Object { "slow program: $_" }
}
$told
"::notice title=Slow thumbnails::$($told -join '%0A')"
# A whole screen of them in our program, opened once and then left alone. Without its line and round corners each counts for 231.
Add-Type -Path ./scripts/screen.cs -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.Core, System.Private.Windows.GdiPlus -IgnoreWarnings -WarningAction Ignore
function Slow-Seen { [Math]::Round([Screen]::Count(214, 104, 780, 550, 230, 20, 200) / 231) }
foreach ($try in @('short', 20, 400), @('long', 6, 4000), @('refused', 8, '100 1'), @('failing', 8, '100 2')) {
    $what, $count, $time = $try
    $folder = Slow-Files "new $what" (@($time) * $count)
    Open-On $folder 48
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $limit = if ($what -eq 'short') { 45 } else { 80 }
    do { Start-Sleep -Milliseconds 300; $pulse.at = [DateTime]::UtcNow; $seen = Slow-Seen } while ($seen -lt $count -and $clock.Elapsed.TotalSeconds -lt $limit)
    Send '{F12}'
    Shot "videos-$what"
    Slow-Log | ForEach-Object { "slow program: $_" }
    Check ($seen -ge $count) "all $count thumbnails of $time ms come by themselves after opening a folder once: $seen after $([int]$clock.Elapsed.TotalSeconds) s"
    if ($what -eq 'refused') { Check ($clock.Elapsed.TotalSeconds -lt 4) 'those that Windows refuses at once are asked for again at once' }
    Stop-App "after $what videos"
}
# Pictures that are not as they were asked for, as some codecs give them: larger, with 24 bits, upside down, and too large for us.
function Odd-Files($name) {
    $folder = (New-Item -ItemType Directory "$root/$name").FullName
    foreach ($kind in '1920 1080 32', '1920 -1080 24', '1280 720 24', '3840 -2160 32', '320 -180 24', '6000 3000 32') { [IO.File]::WriteAllText("$folder\$($kind -replace ' ', '_').slowthumb", "50 0 x $kind") }
    $folder
}
$told = foreach ($file in Get-ChildItem (Odd-Files 'asked odd')) {
    $pulse.at = [DateTime]::UtcNow
    $points = [Thumbnail]::Points($file.FullName, $true)
    $first = $file.BaseName.Replace('_', ' ')
    if ($null -eq $points) { "$first`: nothing"; continue }
    $forced = [Thumbnail]::Points($file.FullName, $true, $true)
    "$first`: with force $(if ($null -eq $forced) { 'nothing' } else { "$([BitConverter]::ToInt32($forced, 0)) x $([BitConverter]::ToInt32($forced, 4))" })"
    "$first`: Windows gives $([BitConverter]::ToInt32($points, 0)) x $([BitConverter]::ToInt32($points, 4)), and what it stored is $(if ($null -eq ($kept = [Thumbnail]::Points($file.FullName, $false))) { 'nothing' } else { "$([BitConverter]::ToInt32($kept, 0)) x $([BitConverter]::ToInt32($kept, 4))" })"
}
$told
"::notice title=Pictures of other sizes than asked for::$($told -join '%0A')"
$folder = Odd-Files 'new odd'
Open-On $folder 48
Start-Sleep 6
Shot 'videos-odd'
Send '{F12}'
Shot 'videos-odd-figures'
# Each has pink above green, in all six places of the first row.
$picture = [Drawing.Bitmap]::new("$PWD/out/videos-odd.png")
foreach ($n in 0..5) {
    $x = 282 + 107 * $n
    $rows = @{ pink = [Collections.Generic.List[int]]::new(); green = [Collections.Generic.List[int]]::new() }
    foreach ($y in 130..200) {
        $c = $picture.GetPixel($x, $y)
        if ([Math]::Abs($c.R - 230) -lt 12 -and $c.G -lt 40 -and [Math]::Abs($c.B - 200) -lt 12) { $rows.pink.Add($y) }
        if ($c.R -lt 45 -and [Math]::Abs($c.G - 170) -lt 12 -and [Math]::Abs($c.B - 70) -lt 12) { $rows.green.Add($y) }
    }
    Check ($rows.pink.Count -gt 5 -and $rows.green.Count -gt 5 -and $rows.pink[-1] -lt $rows.green[0]) "picture $($n + 1) of an odd size is there and upright: $($rows.pink.Count) and $($rows.green.Count) rows"
}
$picture.Dispose()
Stop-App 'after pictures of odd sizes'
Slow-Log | ForEach-Object { "slow program: $_" }
# One that never gets ready does not go on for ever, and nobody waits for it after leaving.
$folder = Slow-Files 'new hopeless' @(60000)
Open-On $folder 48
Start-Sleep 2
Send '%{HOME}'
Start-Sleep 1
$free = $true
try { [IO.Directory]::Move($folder, "$root/hopeless and left") } catch { $free = $false }
"a folder with a video that never gets ready can be renamed after leaving: $free"
Stop-App 'after leaving a slow one'
Remove-Item "$classes\CLSID\$id", "$classes\.slowthumb" -Recurse -Force
$settingsBefore | Set-Content $settings -NoNewline
$wrongVideos = $wrong
$wrong = $null
