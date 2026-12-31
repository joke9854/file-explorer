# The Recycle Bin in the sidebar: dropping files on it, its menu, emptying it and opening it. Loaded by files-drag.ps1. Emptying is only ever
# tried with the Recycle Bin of the small drive that files.ps1 has made, never with that of a real one.
. "$PSScriptRoot/files-look.ps1"
Add-Type -AssemblyName Microsoft.VisualBasic
$at = @{ Alpha = 270, 190; Beta = 377, 190; apple = 484, 190; banana = 591, 190; cherry = 698, 190; damson = 805, 190; empty = 500, 450; Bin = 90, 379 }
"file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
Start-Sized "`"$play`""
Expect 'play' 'start for the Recycle Bin'
$all = Look $play
In $play
Lift 'apple'
Upon 'Bin' 400
Shot 'bin-drag'
LetGo
Until { -not (Test-Path "$play\apple.txt") } 'dropped on the Recycle Bin'
Start-Sleep 1
Check ((Look $play) -eq (($all -split "`n" | Where-Object { $_ -notlike '\apple.txt *' }) -join "`n")) 'only this one is gone'
Undo 'and back from it'
Lift 'Alpha'
Upon 'Bin'
Send '{ESC}'
LetGo
Check ((Look $play) -eq $all) 'Esc above it deletes nothing'
Lift 'Alpha'
Upon 'Bin'
LetGo
Until { -not (Test-Path "$play\Alpha") } 'a folder too'
Undo 'the folder is back with everything in it'
Stop-App 'after dropping on it'

# From here on the program knows only the Recycle Bin of the small drive.
$env:FILE_EXPLORER_TEST_BIN = 'V:\'
$waste = 'V:\waste'
New-Item -ItemType Directory $waste | Out-Null
foreach ($n in 'one', 'two', 'three', 'four') { "text of $n" | Set-Content "$waste\$n.txt" }
function In-Bin($drive) { @(Get-ChildItem "$drive\`$Recycle.Bin" -Recurse -Force -File -ErrorAction Ignore | Where-Object Name -Like '$R*').Count }
$realBefore = In-Bin 'C:'
$already = In-Bin 'V:'
"In the Recycle Bin of the small drive: $already, of the real one: $realBefore"
# The icon, whose lid tells whether something is in it. The mouse is elsewhere meanwhile.
function Icon {
    Point 600 560
    Start-Sleep 1
    $p = [Drawing.Point]::new(16, 368)
    [Native.Mouse]::ClientToScreen((Window), [ref]$p) | Out-Null
    $picture = [Drawing.Bitmap]::new(24, 24)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($p.X, $p.Y, 0, 0, $picture.Size)
    $all = foreach ($x in 0..23) { foreach ($y in 0..23) { $picture.GetPixel($x, $y).ToArgb() } }
    $picture.Dispose()
    $all -join ' '
}
function Others-Delete($file) { [Microsoft.VisualBasic.FileIO.FileSystem]::DeleteFile($file, 'OnlyErrorDialogs', 'SendToRecycleBin') }
Start-Sized "`"$waste`""
Expect 'waste' 'the small drive'
Start-Sleep 2
function Ask-Empty($what) {
    Right 'Bin' $what
    Choose "Empty Recycle Bin$([char]0x2026)"
    Asked 'emptying asks first'
}
# What the tests before this one have left there, on their own drive.
if ($already) {
    Ask-Empty 'the menu, for what is there from before'
    Send '{LEFT}'
    Send '{ENTER}'
    Until { (In-Bin 'V:') -eq 0 } 'it is empty to begin with'
    Start-Sleep 2
}
$empty = Icon
Shot 'bin-empty'
Right 'Bin' 'the menu of the empty one'
$entry = Entries | Where-Object Name -Like 'Empty Recycle Bin*'
Check ($entry -and -not $entry.Can) 'there is nothing to empty'
Shot 'bin-menu-empty'
Press 0x1B
# Another program deletes something.
Others-Delete "$waste\one.txt"
Check ((In-Bin 'V:') -eq 1) 'another program has put a file into it'
Start-Sleep 2
$full = Icon
Shot 'bin-full'
Check ($full -ne $empty) 'the icon follows'
# By our own key, which can be undone.
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Send 'two'
Expect 'waste' 'still there'
Send '{DEL}'
Until { -not (Test-Path "$waste\two.txt") -and (In-Bin 'V:') -eq 2 } 'Del puts another one into it'
Start-Sleep 1
foreach ($no in '{ENTER}', '{ESC}') {
    Ask-Empty "the menu, for $no"
    if ($no -eq '{ENTER}') { Shot 'bin-asks' }
    Send $no
    Start-Sleep 1
    Check ((In-Bin 'V:') -eq 2 -and @(Dialogs).Count -eq 0) "$no means no, and all is still in it"
}
# Something comes into it while the question is there, so what was said is no longer true.
Ask-Empty 'the menu once more'
Others-Delete "$waste\three.txt"
Start-Sleep 1
Send '{LEFT}'
Send '{ENTER}'
Start-Sleep 2
Shot 'bin-changed'
Check ((In-Bin 'V:') -eq 3) 'when it has changed meanwhile, nothing is deleted'
Ask-Empty 'the menu for a yes'
Send '{LEFT}'
Send '{ENTER}'
Until { (In-Bin 'V:') -eq 0 } 'yes empties it'
Start-Sleep 2
Shot 'bin-emptied'
Check ((Icon) -eq $empty) 'and the icon says so'
Check ((In-Bin 'C:') -eq $realBefore) 'the Recycle Bin of the other drive is as it was'
# The step for the deleted file leads nowhere now, and must do nothing.
Send '^z'
Start-Sleep 1
Shot 'bin-undo-says-gone'
Check (((Get-ChildItem $waste -Name) -join ',') -eq 'four.txt') 'undoing brings nothing back and does no harm'
# A click opens the window of Windows.
$explorer = New-Object -ComObject Shell.Application
$there = @($explorer.Windows()).Count
Click 90 379
Until { @($explorer.Windows()).Count -gt $there } 'a click opens the window of Windows' 15
$front = { $id = [uint32]0; [Native.Under]::GetWindowThreadProcessId([Native.Mouse]::GetForegroundWindow(), [ref]$id) | Out-Null; (Get-Process -Id $id -ErrorAction Ignore).ProcessName }
Until { (& $front) -eq 'explorer' } 'and it is in front'
Start-Sleep 2
Shot 'bin-opened'
$titles = @($explorer.Windows() | ForEach-Object { $_.LocationName })
Check ($titles -contains 'Recycle Bin') "which shows the Recycle Bin: $($titles -join ', ')"
@($explorer.Windows() | ForEach-Object { $_ }) | Where-Object LocationName -EQ 'Recycle Bin' | ForEach-Object { try { $_.Quit() } catch { } }
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Expect 'waste' 'and our window stays where it was'
Stop-App 'after the Recycle Bin'
Remove-Item env:FILE_EXPLORER_TEST_BIN
Remove-Item $waste -Recurse
