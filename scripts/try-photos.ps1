# Part of `try.ps1`: the process that makes thumbnails of photos, with files that are huge, damaged or gone, and when it is ended in its work.
function Open-On($folder, $size, $atOnce) {
    "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nhidden no`nstart home`nspace wide`npictures $size`n" | Set-Content $settings -NoNewline
    # Usually that waits a second, in which many thumbnails are made.
    if ($atOnce) { $script:app = Start-Process $exe "--settings `"$settings`" `"$folder`"" -PassThru; return }
    Start-App "`"$folder`""
    [Native.Mouse]::SetCursorPos(900, 650) | Out-Null
}
function New-Folder($name) { (New-Item -ItemType Directory "$root/$name").FullName }
$settingsBefore = Get-Content $settings -Raw
$said = [Collections.Generic.List[string]]::new()

# Where no photos are, it is not needed.
$plain = New-Folder 'without photos'
foreach ($n in 'one.txt', 'two.docx', 'three.exe') { "$n" | Set-Content "$plain/$n" }
Open-On $plain 48
Start-Sleep 1
Send '%{HOME}'
Start-Sleep 2
Check (@(Others 'photo-helper').Count -eq 0) 'an ordinary start does not start the process for photos'
Stop-App 'after an ordinary start'

# Pictures of 50 megapixels in types that cannot be read at a fraction of their size.
$large = New-Folder 'new large'
$tiff = [Drawing.Imaging.ImageFormat]::Tiff
$png = [Drawing.Imaging.ImageFormat]::Png
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making large pictures'
Paint "$large/a.png" 8660 5774 (20, 200, 120) $png
$pulse.at = [DateTime]::UtcNow
Paint "$large/b.tif" 8660 5774 (200, 90, 20) $tiff
foreach ($n in 1..3) { [IO.File]::Copy("$large/a.png", "$large/a$n.png"); [IO.File]::Copy("$large/b.tif", "$large/b$n.tif") }
$pulse.at = [DateTime]::UtcNow
Open-On $large 48
$most, $ids, $clock = 0, @{}, [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalSeconds -lt 12) {
    foreach ($p in Others 'photo-helper') {
        $ids[$p.ProcessId] = 1
        $now = Get-Process -Id $p.ProcessId -ErrorAction Ignore
        if ($now) { $most = [Math]::Max($most, $now.PeakPagedMemorySize64) }
    }
    Start-Sleep -Milliseconds 100
}
$pulse.at = [DateTime]::UtcNow
Check ($most -gt 0 -and $most -le 257MB) "the process for photos keeps to its limit with large pictures: $([Math]::Round($most / 1MB)) MB"
Check ($ids.Count -le 3) 'and is not started again and again'
Check (Seen (20, 200, 120) 20) 'a large PNG has a thumbnail'
Check (Seen (200, 90, 20) 20) 'and a large TIFF'
Shot 'photos-of-50-megapixels'
$said.Add("four PNG and four TIFF of 50 megapixels: $([Math]::Round($most / 1MB)) MB at most, $($ids.Count) process(es)")
Stop-App 'after large pictures'

# Damaged ones of each type: cut off in the middle, and with nonsense after the first bytes.
$bad = New-Folder 'new damaged'
$good = $colours.landscape
$formats = [ordered]@{ jpg = $jpeg; png = $png; gif = [Drawing.Imaging.ImageFormat]::Gif; tif = $tiff; bmp = [Drawing.Imaging.ImageFormat]::Bmp }
$random = [Random]::new(1)
foreach ($type in $formats.Keys) {
    [Scenes]::Nature("$root/whole.$type", $formats[$type], 1200, 900)
    $bytes = [IO.File]::ReadAllBytes("$root/whole.$type")
    [IO.File]::WriteAllBytes("$bad/cut.$type", $bytes[0..([int]($bytes.Length / 3))])
    $nonsense = [byte[]]::new($bytes.Length)
    $random.NextBytes($nonsense)
    [Array]::Copy($bytes, $nonsense, 60)
    [IO.File]::WriteAllBytes("$bad/nonsense.$type", $nonsense)
    $pulse.at = [DateTime]::UtcNow
}
Paint "$bad/whole.jpg" 1200 900 $good $jpeg
$badBefore = Get-ChildItem $bad | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }
Open-On $bad 48
Check (Seen $good) 'a good picture among damaged ones has a thumbnail'
# Two more tries within 7 seconds, and 20 seconds without work.
Start-Sleep 32
Check (@(Others 'photo-helper').Count -eq 0) 'damaged ones are not tried again and again'
Shot 'photos-damaged'
Check (-not (Compare-Object $badBefore (Get-ChildItem $bad | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }))) 'and nothing about them was changed'
Stop-App 'after damaged ones'

# A large photo with a smaller one behind it, as cameras save them. Here both have other colours, so that one sees which was used. In the second
# the photo is longer than its index says, as after a program has changed it, and then the smaller one shows how it was before.
$saved = New-Folder 'new saved'
Paint "$root/full.jpg" 4000 3000 (40, 90, 200) $jpeg
Paint "$root/small.jpg" 1600 1200 (210, 60, 40) $jpeg
Paint "$root/other.jpg" 1600 1200 (30, 160, 60) $jpeg
function With-Saved($to, $from, $extra) {
    [byte[]] $full = [IO.File]::ReadAllBytes("$root/full.jpg")
    [byte[]] $small = [IO.File]::ReadAllBytes($from)
    $first = $full.Length + 66
    # One entry for each of the two, with what kind it is, its length, and where it is from behind the mark.
    $index = [Collections.Generic.List[byte]]::new()
    $index.AddRange([byte[]] (0x49, 0x49, 0x2A, 0, 8, 0, 0, 0, 1, 0, 2, 0xB0, 7, 0))
    foreach ($n in 32, 26, 0, 0x20030000, $first, 0, 0, 0x010002, $small.Length, ($first - 10), 0) { $index.AddRange([BitConverter]::GetBytes([uint32] $n)) }
    $long = $index.Count + 6
    $all = [IO.File]::Create($to)
    $all.Write($full, 0, 2)
    $all.Write([byte[]] (0xFF, 0xE2, ($long -shr 8), ($long -band 255), 0x4D, 0x50, 0x46, 0), 0, 8)
    $all.Write($index.ToArray(), 0, $index.Count)
    $all.Write($full, 2, $full.Length - 2)
    if ($extra) { $all.Write([byte[]]::new($extra), 0, $extra) }
    $all.Write($small, 0, $small.Length)
    $all.Dispose()
    if ($index.Count -ne 58) { throw "The index takes $($index.Count) bytes." }
}
With-Saved "$saved/whole.jpg" "$root/small.jpg" 0
With-Saved "$saved/changed.jpg" "$root/other.jpg" 500
Open-On $saved 48
Check (Seen (210, 60, 40)) 'a large photo gets its thumbnail from the smaller one in it'
Check (Seen (40, 90, 200)) 'but one that was changed since gets it from the photo'
Check (-not (Seen (30, 160, 60) 1)) 'and not from what is no longer right'
Shot 'photos-with-smaller-ones'
Stop-App 'after photos with smaller ones in them'

# Photos as large as those of a phone, of four kinds.
$base = New-Folder 'kinds'
foreach ($k in 0..3) {
    if ($k % 2) { [Scenes]::Nature("$base/$k.jpg", $jpeg, 4000 + 8 * $k, 3000) } else { [Scenes]::Page("$base/$k.jpg", $jpeg, 4000 + 8 * $k, 3000) }
    $pulse.at = [DateTime]::UtcNow
}
function Photos($name, $count) {
    $folder = New-Folder $name
    foreach ($n in 0..($count - 1)) { [IO.File]::Copy("$base/$($n % 4).jpg", "$folder/IMG $($n.ToString('000'))_$($n % 4).jpg") }
    $folder
}
# Files that go and files that grow while they are read.
$moving = Photos 'new moving' 48
Open-On $moving 48 $true
foreach ($i in 1..100) { if (Others 'photo-helper') { break }; Start-Sleep -Milliseconds 20 }
foreach ($n in 40..47 + 8..15) { Remove-Item "$moving/IMG $($n.ToString('000'))_$($n % 4).jpg" -ErrorAction Ignore }
foreach ($n in 16..31) { try { $f = [IO.File]::Open("$moving/IMG $($n.ToString('000'))_$($n % 4).jpg", 'Append', 'Write', 'ReadWrite'); $f.Write([byte[]]::new(300000), 0, 300000); $f.Dispose() } catch { "$n is in use" } }
$left = @(Get-ChildItem $moving).Count
Start-Sleep 5
$app.Refresh(); $windows[$app.Id] = $app.MainWindowHandle
Shot 'photos-moving'
Check (-not $app.HasExited) "files go and grow while thumbnails are made: $left of 48 are left"
# Left at once, and then nothing holds on to the folder.
$leave = Photos 'new to leave' 200
GoTo $leave 'new to leave'
Send '%{HOME}'
Start-Sleep 2
$folderFree = $true
try { [IO.Directory]::Move($leave, "$root/new and left") } catch { $folderFree = $false }
Check $folderFree 'a folder of photos that was left at once can be renamed'
Stop-App 'after leaving'

# Ended in the middle of its work. A thumbnail that Windows has just made and the same one from its store differ a little, because the
# store keeps it compressed. So those just made are compared with those just made, and stored ones with stored ones.
$fresh = @(foreach ($k in 0..3) { , [Thumbnail]::Points("$base\$k.jpg".Replace('/', '\'), $true) })
Start-Sleep 1
$stored = @(foreach ($k in 0..3) { , [Thumbnail]::Points("$base\$k.jpg".Replace('/', '\'), $false) })
$apart = (0..3 | ForEach-Object { [Thumbnail]::Apart($fresh[$_], $stored[$_]) } | Measure-Object -Maximum).Maximum
$there, $gone, $ended, $worst = 0, 0, 0, @{ stored = 0; fresh = 0; again = 0 }
foreach ($i in 0..11) {
    $folder = Photos "new ended $i" 40
    Open-On $folder 48 $true
    $helper = $null
    foreach ($t in 1..200) { $helper = Others 'photo-helper' | Select-Object -First 1; if ($helper) { break }; Start-Sleep -Milliseconds 10 }
    Start-Sleep -Milliseconds (40 * $i)
    if ($helper) { Stop-Process -Id $helper.ProcessId -Force -ErrorAction Ignore; $ended++ }
    # The window as well, before it has the rest made in another way.
    Stop-Process -Id $app.Id -Force
    $app.WaitForExit()
    Start-Sleep -Milliseconds 300
    foreach ($file in Get-ChildItem $folder) {
        $k = [int]$file.BaseName.Split('_')[-1]
        $now = [Thumbnail]::Points($file.FullName, $false)
        if ($null -ne $now) { $there++; $worst.stored = [Math]::Max($worst.stored, [Thumbnail]::Apart($now, $stored[$k])); continue }
        $gone++
        $worst.fresh = [Math]::Max($worst.fresh, [Thumbnail]::Apart([Thumbnail]::Points($file.FullName, $true), $fresh[$k]))
    }
    Start-Sleep -Milliseconds 500
    foreach ($file in Get-ChildItem $folder) {
        $now = [Thumbnail]::Points($file.FullName, $false)
        $worst.again = [Math]::Max($worst.again, $(if ($null -eq $now) { 1000 } else { [Thumbnail]::Apart($now, $stored[[int]$file.BaseName.Split('_')[-1]]) }))
    }
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "ended $i"
}
$line = "ended $ended times in its work: $there thumbnails were stored and differ by $($worst.stored) at most from stored ones; $gone were missing, and made then they differ by $($worst.fresh) from ones just made, and by $($worst.again) from stored ones afterwards. Just made against stored: $apart"
$said.Add($line)
$line
"::notice title=Photos in a process of their own::$($said -join '%0A')"
Check ($there -gt 0 -and $gone -gt 0) 'some were stored before the end and some were not'
Check ($worst.stored -eq 0 -and $worst.again -eq 0) 'what is stored is whole after the process was ended'
Check ($worst.fresh -eq 0) 'and Windows makes the missing ones as always'
# What comes next goes on from here.
$settingsBefore | Set-Content $settings -NoNewline
