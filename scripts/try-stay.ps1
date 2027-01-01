# Part of `try.ps1`: thumbnails that stay for a while after their folder was left, and folders whose list is read while the mouse rests on them.
$wrong = [Collections.Generic.List[string]]::new()
$stay = New-Folder 'stay'
New-Item -ItemType Directory "$stay/inside" | Out-Null
$red, $blue, $green = (210, 40, 30), (40, 60, 215), (30, 170, 70)
Paint "$stay/inside/changes.png" 900 700 $red $png
Paint "$stay/inside/goes.png" 900 700 $green $png
Open-On $stay 48
Send '{HOME}{ENTER}'
Expect 'inside' 'into a folder with pictures'
Point 700 640
Check ((Seen $red) -and (Seen $green)) 'both pictures have thumbnails'
Send '%{UP}'
Start-Sleep 1
Send '{ENTER}'
Check ((Seen $red 1) -and (Seen $green 1)) 'they are there when one comes back'
Send '%{UP}'
# Now they are other files, with the same names.
Paint "$stay/inside/changes.png" 700 900 $blue $png
Remove-Item "$stay/inside/goes.png"
Send '{ENTER}'
Expect 'inside' 'back once more'
Start-Sleep 1
Check (-not (Seen $red 1)) 'a picture that has changed meanwhile is not shown as it was'
Check (-not (Seen $green 1)) 'nor is one that is gone'
Check (Seen $blue) 'the new one is shown'
# The mouse rests on the folder, which is read. A file that comes after that must be there as well.
Send '%{UP}'
Point 280 180
Start-Sleep -Milliseconds 700
Paint "$stay/inside/late.png" 900 700 $green $png
Button 2; Button 4; Button 2; Button 4
Expect 'inside' 'a double click after resting on a folder'
Point 700 640
Check (Seen $green) 'a file that came after the folder was read in advance is shown'
Send '{F12}'
Shot 'folder-read-in-advance'
Send '{F12}'
Send '%{UP}'
Point 280 180
Start-Sleep -Milliseconds 700
$free = $true
try { [IO.Directory]::Move("$stay/inside", "$stay/renamed") } catch { $free = $false }
Check $free 'a folder on which the mouse rests can be renamed'
Start-Sleep 1
# It may still be known as it was before.
Button 2; Button 4; Button 2; Button 4
Expect 'renamed' 'and opened with its new name'
# The same where the arrow keys stop, and with the first click alone.
foreach ($way in 'keys', 'click') {
    Send '%{UP}'
    Expect 'stay' 'up again'
    Point 700 640
    Send '{ESC}'
    Remove-Item "$stay/renamed/late.png" -ErrorAction Ignore
    Start-Sleep 1
    if ($way -eq 'keys') { Send '{HOME}' } else { Point 280 180; Button 2; Button 4 }
    Start-Sleep -Milliseconds 700
    Paint "$stay/renamed/late.png" 900 700 $green $png
    Send '{ENTER}'
    Expect 'renamed' "a folder chosen by $way opens"
    Point 700 640
    Check (Seen $green) "a file that came after it was read in advance is shown ($way)"
}
Send '{F12}'
Shot 'folder-read-in-advance-by-keys'
Send '{F12}'
Stop-App 'after resting on folders'
# Scrolling with the middle button: red is at the top, blue at the end.
$long = New-Folder 'long'
Paint "$long/a red.png" 900 700 $red $png
foreach ($n in 1..400) { "$n" | Set-Content "$long/file $n.txt" }
Paint "$long/z blue.png" 900 700 $blue $png
Open-On $long 48
function Page { $picture = [Drawing.Bitmap]::new(700, 450); [Drawing.Graphics]::FromImage($picture).CopyFromScreen(220, 150, 0, 0, $picture.Size); $file = New-TemporaryFile; $picture.Save($file, $png); (Get-FileHash $file).Hash; Remove-Item $file }
function Stands { $first = Page; Start-Sleep -Milliseconds 400; $first -eq (Page) }
Point 600 300
Check (Seen $red) 'the first file before scrolling'
Button 0x20; Button 0x40
Point 600 360
Start-Sleep 1
Shot 'scrolling-by-the-middle-button'
Check (-not (Stands)) 'after a click with the middle button the view goes on by itself'
Check (-not (Seen $red 1)) 'downwards, when the mouse is below'
Point 600 640
Check (Seen $blue 15) 'faster farther away, to the end'
Point 600 302
Check (Stands) 'near to where it began, it stands still'
Point 600 200
Start-Sleep -Milliseconds 700
Button 2; Button 4; Button 2; Button 4
Start-Sleep -Milliseconds 700
Check (Stands) 'a click ends it'
Expect 'long' 'and that click opens nothing'
Send '{HOME}'
Check (Seen $red) 'back at the top'
Point 600 300
Button 0x20
Point 600 340; Point 600 420
Start-Sleep 1
Check (-not (Stands)) 'it also scrolls while the button is held'
Button 0x40
Start-Sleep -Milliseconds 300
Check (Stands) 'until it is let go'
Button 0x20; Button 0x40
Point 600 480
Start-Sleep -Milliseconds 300
Send '{ESC}'
Start-Sleep -Milliseconds 300
Check (Stands) 'Esc ends it as well'
Stop-App 'after scrolling with the middle button'
$settingsBefore | Set-Content $settings -NoNewline
$wrongStay = $wrong
$wrong = $null
