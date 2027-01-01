# Drags files in the real window with the mouse, and to and from another program, and looks at the disk after
# each step. Loaded by files.ps1, which makes and removes the folder and the small drive.
. "$PSScriptRoot/files-shared.ps1"

$play = "$root\play"
$other = "$root\other"
$partner = "$root\partner"
$gifts = "$root\gifts"
New-Item -ItemType Directory $other, $partner, $gifts, "$play\Alpha\One\Deep", "$play\Alpha\Two", "$play\Beta" | Out-Null
foreach ($n in 'apple', 'banana', 'cherry', 'damson') { "text of $n" | Set-Content "$play\$n.txt" }
foreach ($n in 'gift', 'present') { "text of $n" | Set-Content "$gifts\$n.txt" }
'inside' | Set-Content "$play\Alpha\One\inside.txt"

# Where the items are: Alpha, Beta, apple, banana, cherry, damson, and a place without any.
$at = @{ Alpha = 270, 190; Beta = 377, 190; apple = 484, 190; banana = 591, 190; cherry = 698, 190; damson = 805, 190; empty = 500, 450 }
function Lift($name) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "lifting $name"
    $x, $y = $at[$name]
    Point $x $y
    Button 2
    foreach ($d in 3, 6, 9, 12) { Point ($x + $d) $y }
    Start-Sleep -Milliseconds 500
}
function Over($x, $y, $wait = 150) {
    foreach ($d in 6, 3, 1, 0) { Point ($x + $d) $y }
    Start-Sleep -Milliseconds $wait
}
function Upon($name, $wait = 150) { Over $at[$name][0] $at[$name][1] $wait }
function LetGo { Button 4; Start-Sleep -Milliseconds 600 }
function Key($key, $up) { [Native.Mouse]::keybd_event($key, 0, $up, [UIntPtr]::Zero); Start-Sleep -Milliseconds 100 }
function Copied { [Windows.Forms.Clipboard]::Clear(); Send '^c'; ([Windows.Forms.Clipboard]::GetFileDropList() | Split-Path -Leaf) -join ',' }
function Undo($what) { Start-Sleep -Milliseconds 800; Send '^z'; Same $play $all $what; Start-Sleep -Milliseconds 800 }

$settings = "$root\settings\settings.txt"
# The clicks below are for tiles with much space between them.
New-Item -ItemType Directory (Split-Path $settings) -Force | Out-Null
"file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
Start-Sized "`"$play`""
Expect 'play' 'start'
$all = Look $play

# What is no drag.
In $play
Point 484 190
Button 2
Point 486 191
Point 484 192
LetGo
Check ((Copied) -eq 'apple.txt') 'a small slip is a click'
Lift 'apple'
Upon 'Alpha'
Shot 'drag-over-folder'
Send '{ESC}'
LetGo
Check ((Look $play) -eq $all) 'Esc cancels'
Lift 'apple'
Upon 'empty'
Shot 'drag-over-own-folder'
LetGo
Check ((Look $play) -eq $all) 'moving to where it is does nothing'
Lift 'Alpha'
Upon 'Alpha'
LetGo
Check ((Look $play) -eq $all) 'nor does a folder into itself'

# What is highlighted is what can be dragged: below a name of one line nothing is, and a frame begins there.
Click 500 450
Point 530 245
Button 2
foreach ($p in @(545, 235), @(570, 215), @(591, 200)) { Point $p[0] $p[1] }
Shot 'drag-frame-below-a-name'
LetGo
Check ((Copied) -eq 'apple.txt,banana.txt') 'a frame that begins below a name'
Check ((Look $play) -eq $all) 'which moves nothing'
# At the edge of what is highlighted, far from the picture and the name, but not on the box for selecting above.
Click 500 450
$at.apple = 440, 165
Lift 'apple'
Upon 'Alpha'
LetGo
Until { (Test-Path "$play\Alpha\apple.txt") -and -not (Test-Path "$play\apple.txt") } 'dragged by the edge of its tile'
$at.apple = 484, 190
Undo 'and back from there'
# In the list, a row that is not selected is dragged by its picture and name. Beside them a frame begins.
Send '^g'
Start-Sleep 1
Click 500 450
Point 700 240
Button 2
foreach ($p in @(690, 255), @(670, 290), @(660, 310)) { Point $p[0] $p[1] }
Shot 'drag-frame-in-the-list'
LetGo
Check ((Copied) -eq 'apple.txt,banana.txt,cherry.txt') 'a frame that begins beside a name in the list'
Click 500 450
Click 300 240
Start-Sleep 1
$at.apple = 700, 240
Lift 'apple'
Over 300 172
Shot 'drag-a-selected-row'
LetGo
Until { (Test-Path "$play\Alpha\apple.txt") -and -not (Test-Path "$play\apple.txt") } 'a selected row is dragged from anywhere'
$at.apple = 484, 190
Undo 'and back into the list'
Send '^g'
Start-Sleep 1

# Into a folder.
In $play
Lift 'apple'
Upon 'Alpha'
LetGo
Until { (Test-Path "$play\Alpha\apple.txt") -and -not (Test-Path "$play\apple.txt") } 'moved into a folder'
Undo 'and back'
Lift 'apple'
Upon 'Alpha'
Key 0x11 0
Start-Sleep -Milliseconds 200
Shot 'drag-ctrl'
LetGo
Key 0x11 2
Until { (Test-Path "$play\Alpha\apple.txt") -and (Test-Path "$play\apple.txt") } 'copied with Ctrl'
Undo 'the copy is gone'
Lift 'Alpha'
Upon 'Beta'
LetGo
Until { (Test-Path "$play\Beta\Alpha\One\inside.txt") -and -not (Test-Path "$play\Alpha") } 'a folder into another'
Undo 'the folder is back'

# Several.
Click 484 190
Key 0x11 0
Click 698 190
Key 0x11 2
Lift 'cherry'
Upon 'Beta'
Shot 'drag-several'
LetGo
Until { (Test-Path "$play\Beta\apple.txt") -and (Test-Path "$play\Beta\cherry.txt") -and (Test-Path "$play\banana.txt") } 'two at once'
Undo 'both are back'
Click 484 190
Key 0x11 0
Click 698 190
Click 484 190
Key 0x11 2
Check ((Copied) -eq 'cherry.txt') 'a click with Ctrl takes one out again'
Key 0x11 0
Click 484 190
Key 0x11 2
Click 698 190
Check ((Copied) -eq 'cherry.txt') 'a click on one of several selects it alone'
Key 0x11 0
Click 484 190
Key 0x11 2
Click 500 450
Check ((Copied) -eq '') 'a click beside them selects nothing'
Send '^+a'
Check ((Copied) -eq 'apple.txt,cherry.txt') 'Ctrl+Shift+A brings the selection back'

# Through the panels. Pressing again too soon would be a double click.
In $play
Click 484 190
Start-Sleep 1
Lift 'apple'
Upon 'Alpha' 1000
Shot 'drag-panel'
Over 400 139 1000
Shot 'drag-panel-deeper'
Over 540 139
Shot 'drag-panel-deepest'
LetGo
Until { Test-Path "$play\Alpha\One\Deep\apple.txt" } 'moved to a folder two panels deep'
Undo 'and back from there'

# Something with this name is there.
'another apple' | Set-Content "$play\Alpha\apple.txt"
$both = Look $play
Start-Sleep 1
Lift 'apple'
Upon 'Alpha'
LetGo
Asked 'dragging asks before it replaces'
Send '{ESC}'
Start-Sleep 1
Check ((Look $play) -eq $both) 'Esc replaces nothing'
Remove-Item "$play\Alpha\apple.txt"

# Tabs.
Send '^t'
Start-Sleep 1
GoTo $other 'other'
Click 80 22
Expect 'play' 'the first tab'
Lift 'banana'
Over 290 22
Shot 'drag-tab'
LetGo
Until { (Test-Path "$other\banana.txt") -and -not (Test-Path "$play\banana.txt") } 'to a tab'
Expect 'play' 'the tab only opens after a while'
Undo 'back from the tab'
Lift 'banana'
Over 290 22 1300
Expect 'other' 'held over it, the tab opens'
Upon 'empty' 700
Shot 'drag-tab-opened'
LetGo
Until { (Test-Path "$other\banana.txt") -and -not (Test-Path "$play\banana.txt") } 'to the folder in the tab'
Undo 'back from there'

# Another drive.
GoTo 'V:\' 'V:'
Click 80 22
Expect 'play' 'the first tab again'
Lift 'banana'
Over 290 22
Shot 'drag-drive'
LetGo
Until { Test-Path 'V:\banana.txt' } 'to another drive'
Start-Sleep 1
Check ((Look $play) -eq $all) 'that copies'
Send '^z'
Until { -not (Test-Path 'V:\banana.txt') } 'and can be undone'
Start-Sleep 1
Lift 'banana'
Over 290 22
Key 0x10 0
Start-Sleep -Milliseconds 200
LetGo
Key 0x10 2
Until { (Test-Path 'V:\banana.txt') -and -not (Test-Path "$play\banana.txt") } 'with Shift it moves'
Undo 'and comes back'

# Many at once.
New-Item -ItemType Directory "$root\crowd" | Out-Null
foreach ($n in 1..800) { "number $n" | Set-Content "$root\crowd\$n.txt" }
$crowd = Look "$root\crowd"
Click 290 22
GoTo $other 'other'
Click 80 22
GoTo "$root\crowd" 'crowd'
Start-Sleep 1
Send '^a'
Lift 'apple'
Over 290 22
Shot 'drag-crowd'
LetGo
Until { @(Get-ChildItem $other -Name).Count -eq 800 -and @(Get-ChildItem "$root\crowd" -Name).Count -eq 0 } '800 files' 60
Start-Sleep 2
Send '^z'
Until { @(Get-ChildItem $other -Name).Count -eq 0 } 'and back' 60
Start-Sleep 2
Check ((Look "$root\crowd") -eq $crowd) 'all 800 as they were'
GoTo $play 'play'

# Two panes.
Click 926 97
Start-Sleep 1
GoTo $other 'other'
Shot 'drag-two-panes'
$single = $at
$at = @{ apple = 522, 230 }
Lift 'apple'
Over 800 560
Shot 'drag-other-pane'
LetGo
Until { (Test-Path "$other\apple.txt") -and -not (Test-Path "$play\apple.txt") } 'to the other pane'
Undo 'and back to the first'
$at = $single
Click 926 97
Start-Sleep 1
GoTo $play 'play'

# To another program and from it.
$form = Start-Process pwsh "-NoProfile -File `"$PSScriptRoot\drag-partner.ps1`" `"$partner`"" -PassThru -WindowStyle Hidden
$pulse.partner = $form.Id
Until { [Native.Mouse]::FindWindowW([NullString]::Value, 'partner') -ne 0 } 'the other program' 30
Start-Sleep 1
function Partner { [Native.Mouse]::SetCursorPos(780, 540) | Out-Null; Start-Sleep -Milliseconds 200 }
function Heard($file) { Until { Test-Path "$partner\$file.txt" } "the other program tells ($file)" 20; @(Get-Content "$partner\$file.txt" -ErrorAction Ignore); Remove-Item "$partner\$file.txt" -ErrorAction Ignore }
Lift 'apple'
[Native.Mouse]::SetCursorPos(770, 530) | Out-Null
Start-Sleep -Milliseconds 100
Partner
Shot 'drag-to-program'
LetGo
$heard = Heard 'taken'
"It got: $($heard -join ', ')"
Check ($heard[-1] -eq "$play\apple.txt") 'another program gets the file'
Check ((Look $play) -eq $all) 'and it stays here'
. "$PSScriptRoot/files-behind.ps1"
$giftsBefore = Look $gifts
function Give($order, $to) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "from another program: $order"
    $order | Set-Content "$partner\order.txt"
    Partner
    Button 2
    foreach ($d in 10, 20, 30) { [Native.Mouse]::SetCursorPos(780 - $d, 540 - $d) | Out-Null; Start-Sleep -Milliseconds 80 }
    Upon $to 400
    Shot "drag-from-program-$($order[0] -replace '\W', '-')"
    LetGo
}
Give @('Copy', "$gifts\gift.txt", "$gifts\present.txt") 'Alpha'
"The other program heard: $(Heard 'given')"
Check ((Test-Path "$play\Alpha\gift.txt") -and (Test-Path "$play\Alpha\present.txt")) 'files from another program are there before it hears of it'
Check ((Look $gifts) -eq $giftsBefore) 'and stay where they were'
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Undo 'the copies are gone'
Give @('Copy, Move', "$gifts\gift.txt") 'Alpha'
$heard = Heard 'given'
Check ("$($heard[-1])" -eq 'None') "it does not hear 'Move', so it deletes nothing: $heard"
Check ((Get-Content "$play\Alpha\gift.txt") -eq 'text of gift' -and -not (Test-Path "$gifts\gift.txt")) 'moved from another program'
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Undo 'and back to it'
Check ((Look $gifts) -eq $giftsBefore) 'as it was'
# Windows asks, and the answer is no: then the other program must not delete its file either.
'another gift' | Set-Content "$play\Alpha\gift.txt"
$both = Look $play
Give @('Copy, Move', "$gifts\gift.txt") 'Alpha'
Asked 'it asks about files from another program'
Shot 'drag-from-program-asked'
Answer 'Skip' 'skipped'
"The other program heard: $(Heard 'given')"
Check ((Look $gifts) -eq $giftsBefore -and (Look $play) -eq $both) 'then nothing has changed on either side'
Remove-Item "$play\Alpha\gift.txt"
# On the Recycle Bin: only what may be moved goes into it, and the other program hears nothing that would make it delete as well.
$at.Bin = 90, 379
Give @('Copy', "$gifts\gift.txt") 'Bin'
Check ("$((Heard 'given')[-1])" -eq 'None' -and (Look $gifts) -eq $giftsBefore) 'what may only be copied does not go into the Recycle Bin'
Give @('Copy, Move', "$gifts\gift.txt") 'Bin'
$heard = Heard 'given'
Check ("$($heard[-1])" -eq 'None') "it does not hear 'Move' here either: $heard"
Until { -not (Test-Path "$gifts\gift.txt") } 'a file of another program goes into the Recycle Bin'
Check ((Look $play) -eq $all) 'and nothing of ours'
# It is the first one on the page of the Recycle Bin now. No other program gets it from there.
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Click 90 379
Expect 'Recycle Bin' 'the page of the Recycle Bin'
Start-Sleep 2
$at.Deleted = 305, 172
Lift 'Deleted'
[Native.Mouse]::SetCursorPos(770, 530) | Out-Null
Start-Sleep -Milliseconds 100
Partner
Shot 'drag-out-of-the-bin'
LetGo
Start-Sleep 1
Check (-not (Test-Path "$partner\taken.txt") -and (Title) -eq 'Recycle Bin') 'another program gets nothing out of the Recycle Bin'
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Send '%{LEFT}'
Expect 'play' 'back from it'
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Start-Sleep 1
Send '^z'
Until { (Look $gifts) -eq $giftsBefore } 'undone, it is back where it was'
Start-Sleep 1
Give @('text') 'Alpha'
Check ((Heard 'given')[-1] -eq 'None') 'what is no file is not taken'
Check ((Look $play) -eq $all) 'and changes nothing'
$form.Kill()
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Start-Sleep 1
Stop-App 'after dragging'
Start-Sleep 1

# In the list with a narrow column of names, rows end with the last column. Right of it is no file.
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nlook list name up first`nspace wide`nstart tabs`nshown 0`ntab 0.5 0`npane list name up 280 - - - $play`n" | Set-Content $settings -NoNewline
Start-Sized ''
Expect 'play' 'start with a narrow column'
$all = Look $play
Click 300 240
Shot 'drag-narrow-row'
Check ((Copied) -eq 'apple.txt') 'a click on a narrow row selects it'
Click 900 240
Check (-not (Copied)) 'a click right of the columns selects nothing'
Point 900 240
Button 2
foreach ($p in @(890, 255), @(870, 290), @(850, 310)) { Point $p[0] $p[1] }
Shot 'drag-frame-right-of-the-columns'
LetGo
Check (-not (Copied)) 'a frame that touches no row selects nothing'
Point 900 240
Button 2
foreach ($p in @(890, 255), @(700, 290), @(600, 310)) { Point $p[0] $p[1] }
LetGo
Check ((Copied) -eq 'apple.txt,banana.txt,cherry.txt') 'one that reaches the rows selects them'
Check ((Look $play) -eq $all) 'and nothing has moved'
Stop-App 'after the narrow column'
. "$PSScriptRoot/files-bin.ps1"
