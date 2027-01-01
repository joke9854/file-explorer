# The Recycle Bin in the sidebar: dropping files on it, its menu, emptying it, and its page. Loaded by files-drag.ps1. Emptying is only ever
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
# A click opens it here.
function Deleted { @(Get-ChildItem 'V:\$Recycle.Bin\*\$R*' -Force -ErrorAction Ignore).Count }
foreach ($n in 'red', 'green', 'blue', 'grey', 'pink') { "text of $n" | Set-Content "$waste\$n.txt" }
New-Item -ItemType Directory "$waste\sub", "$waste\old" | Out-Null
'text of brown' | Set-Content "$waste\old\brown.txt"
Start-Sleep 1
$whole = Look $waste
foreach ($n in 'red', 'green', 'old') { Send '{ESC}'; Start-Sleep -Milliseconds 700; Send $n; Send '{DEL}'; Until { -not (Get-ChildItem $waste "$n*") } "$n is deleted"; Start-Sleep 1 }
Click 90 379
Expect 'Recycle Bin' 'a click opens its page'
Start-Sleep 1
Shot 'bin-page'
function Pick-Deleted($name) { Send '{ESC}'; Start-Sleep -Milliseconds 700; Send $name }
function Still($what) { Start-Sleep 1; Check ((Look $waste) -eq $now -and (Deleted) -eq $count) $what }
# Neither opened nor renamed there, and nothing comes into it by pasting or as a new folder.
$now = Look $waste; $count = Deleted
Check ($count -eq 3) "three are in it: $count"
$others = @(Get-Process | Where-Object MainWindowHandle -NE 0).Count
Pick-Deleted 'red'
Send '{ENTER}'
Shot 'bin-page-enter'
Send '{F2}'
Send '{ESC}'
Send '^+n'
$files = [Collections.Specialized.StringCollection]::new()
$files.Add("$waste\four.txt") | Out-Null
[Windows.Forms.Clipboard]::SetFileDropList($files)
Send '^v'
Still 'Enter, F2, a new folder and pasting do nothing there'
Check (@(Get-Process | Where-Object MainWindowHandle -NE 0).Count -eq $others) 'and no program has started'
Expect 'Recycle Bin' 'still on its page'
# The button, undoing and doing it again.
Pick-Deleted 'red'
Click 80 102
Until { Test-Path "$waste\red.txt" } 'the button restores'
Start-Sleep 1
"Left of its note: $(@(Get-ChildItem 'V:\$Recycle.Bin\*\$I*' -Force).Count) notes for $(Deleted) files"
Shot 'bin-page-restored'
Send '^z'
Until { -not (Test-Path "$waste\red.txt") -and (Deleted) -eq 3 } 'undone, it is in the Recycle Bin again'
Start-Sleep 1
Send '^y'
Until { Test-Path "$waste\red.txt" } 'and once more'
Start-Sleep 1
# The menu has nothing of other programs.
Pick-Deleted 'old'
Press 0x5D
Opens 'the menu of a deleted folder'
Start-Sleep 2
Shot 'bin-page-menu'
Check (((Names) -join ',') -eq 'Restore,Cut,Delete permanently') "only our own entries: $((Names) -join ', ')"
Choose 'Restore'
Until { Test-Path "$waste\old\brown.txt" } 'a folder comes back with what is in it'
Start-Sleep 1
Pick-Deleted 'green'
Click 80 102
Until { (Look $waste) -eq $whole } 'all is as it was'
# What another program deletes appears, and goes back.
Others-Delete "$waste\blue.txt"
Start-Sleep 2
$now = Look $waste; $count = Deleted
'another blue' | Set-Content "$waste\blue.txt"
$now = Look $waste
Pick-Deleted 'blue'
Click 80 102
Asked 'a name that is taken is asked about'
Shot 'bin-page-taken'
Send '{ESC}'
Until { @(Dialogs).Count -eq 0 } 'Esc closes the question'
Still 'and restores nothing'
Click 80 102
Asked 'it asks again'
Send '{LEFT}'
Send '{ENTER}'
Until { (Get-Content "$waste\blue (2).txt" -ErrorAction Ignore) -eq 'text of blue' -and (Get-Content "$waste\blue.txt") -eq 'another blue' } 'with a yes it is beside the other one'
Start-Sleep 1
Send '^z'
Until { (Look $waste) -eq $now -and (Deleted) -eq $count } 'undone, only the other one is left'
Start-Sleep 1
# For good, and only after a yes.
foreach ($no in '{ENTER}', '{ESC}') {
    Pick-Deleted 'blue'
    Send '{DEL}'
    Asked 'Del asks there'
    if ($no -eq '{ENTER}') { Shot 'bin-page-asks' }
    Send $no
    Still "$no means no"
}
Send '{DEL}'
Asked 'Del asks again'
Send '{LEFT}'
Send '{ENTER}'
Until { (Deleted) -eq $count - 1 } 'yes deletes it'
Start-Sleep 1
Shot 'bin-page-deleted'
Send '^z'
Start-Sleep 2
Check ((Look $waste) -eq $now -and (Deleted) -eq $count - 1) 'which cannot be undone, and nothing else is'
# Cut there and pasted elsewhere. Other programs find no files on the clipboard.
Others-Delete "$waste\grey.txt"
Start-Sleep 2
Pick-Deleted 'grey'
Send '^x'
Check (-not [Windows.Forms.Clipboard]::ContainsFileDropList()) 'other programs cannot take it from the clipboard'
GoToKeeping "$waste\sub"
Send '^v'
Until { (Test-Path "$waste\sub\grey.txt") -and (Deleted) -eq $count - 1 } 'pasted, it is in the other folder'
Start-Sleep 1
Shot 'bin-pasted'
Send '^z'
Until { -not (Test-Path "$waste\sub\grey.txt") -and (Deleted) -eq $count } 'undone, it is back in the Recycle Bin'
Start-Sleep 1
Send '%{LEFT}'
Expect 'Recycle Bin' 'back leads to its page'
Stop-App 'on its page'
Start-Sleep 1
# The last session knows it. Beside it a folder, to which it can be dragged.
(Get-Content $settings -Raw) -replace 'start home', 'start tabs' | Set-Content $settings -NoNewline
Start-App ''
Expect 'Recycle Bin' 'it opens again where it was'
Stop-App 'after opening again'
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace wide`nstart tabs`nshown 0`ntab 0.5 1`npane list deleted down - - - - :bin`npane grid name up - - - - $waste\sub`n" | Set-Content $settings -NoNewline
Start-Sized ''
Expect 'sub' 'the page and a folder beside each other'
Start-Sleep 1
$at.Deleted = 305, 204
Lift 'Deleted'
Over 800 560 400
Shot 'bin-page-drag'
Send '{ESC}'
LetGo
Check (-not (Test-Path "$waste\sub\grey.txt") -and (Deleted) -eq $count) 'Esc leaves it there'
Lift 'Deleted'
Over 800 560 400
LetGo
Until { (Test-Path "$waste\sub\grey.txt") -and (Deleted) -eq $count - 1 } 'dragged to the folder beside it'
Start-Sleep 1
Shot 'bin-page-dragged'
Check ((In-Bin 'C:') -eq $realBefore) 'the Recycle Bin of the other drive is still as it was'
Stop-App 'after the page'
Start-Sized "`"$waste`""
Expect 'waste' 'once more'
# The window of Windows is still there for those who want it.
$explorer = New-Object -ComObject Shell.Application
$there = @($explorer.Windows()).Count
Right 'Bin' 'the menu again'
Choose 'Open in Windows Explorer'
Until { @($explorer.Windows()).Count -gt $there } 'the menu opens the window of Windows' 15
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
