# Part of `try.ps1`: the boxes for selecting several files without Ctrl. What is selected is told by what Ctrl+C takes.
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$boxes = (New-Item -ItemType Directory "$root/boxes").FullName
foreach ($n in 'Alpha', 'Beta') { New-Item -ItemType Directory "$boxes/$n" | Out-Null }
foreach ($n in 'apple', 'banana', 'cherry', 'damson') { "text of $n" | Set-Content "$boxes/$n.txt" }
function Boxes-Now { @(Get-ChildItem $boxes -Recurse -Force | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks)" }) -join "`n" }
$boxesBefore = Boxes-Now
function Taken {
    Set-Clipboard 'nothing'
    Send '^c'
    Start-Sleep -Milliseconds 300
    (@([Windows.Forms.Clipboard]::GetFileDropList()) | Split-Path -Leaf | Sort-Object) -join ','
}
function Taken-Is($names, $what) { $now = Taken; Check ($now -eq $names) "$what`: $now" }
function Hold($key, $do) {
    [Native.Mouse]::keybd_event($key, 0, 0, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    & $do
    [Native.Mouse]::keybd_event($key, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
}
$plain = "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nspace wide`n"
$plain | Set-Content $settings -NoNewline
Start-App "`"$boxes`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Start-Sleep 1
# The boxes lie at the top left of the tiles, which are 107 apart, and in the list before the pictures.
$box = @{ Alpha = 235, 138; Beta = 342, 138; apple = 449, 138; banana = 556, 138; cherry = 663, 138; damson = 770, 138 }
function Tick($name) { Click $box[$name][0] $box[$name][1]; Start-Sleep -Milliseconds 600 }
Point 449 138
Start-Sleep -Milliseconds 300
Shot 'boxes-under-the-mouse'
Tick 'apple'
Tick 'cherry'
Taken-Is 'apple.txt,cherry.txt' 'two boxes select two files'
Point 600 560
Start-Sleep 1
Shot 'boxes-ticked'
Tick 'apple'
Taken-Is 'cherry.txt' 'a second click takes one out'
Hold 0x11 { Click 591 190 }
Taken-Is 'banana.txt,cherry.txt' 'and a click with Ctrl adds to them'
Click 484 190
Taken-Is 'apple.txt' 'a click beside the box selects this one alone'
Hold 0x10 { Tick 'damson' }
Taken-Is 'apple.txt,banana.txt,cherry.txt,damson.txt' 'with Shift it selects up to there'
Click 500 450
# Two quick clicks are two clicks.
Point 342 138
Button 2; Button 4; Button 2; Button 4
Start-Sleep 1
Expect 'boxes' 'two quick clicks open nothing'
Taken-Is '' 'and leave it as it was'
# Dragging does not begin on it.
Drag 449 138 @((440, 145), (400, 170), (300, 190), (270, 190))
Start-Sleep 1
Check ((Boxes-Now) -eq $boxesBefore) 'nothing is dragged by its box'
Click 500 450
# The frame, alone and with what was selected before.
Tick 'Beta'
Drag 640 400 @((630, 390), (600, 300), (570, 200))
Taken-Is 'banana.txt' 'a frame begins anew'
Send '{ESC}'
Click 500 450
Tick 'Beta'
Hold 0x11 { Drag 640 400 @((630, 390), (600, 300), (570, 200)) }
Taken-Is 'banana.txt,Beta' 'and with Ctrl it adds to the boxes'
Click 500 450
# In the list.
Send '^g'
Start-Sleep 1
Point 242 240
Start-Sleep -Milliseconds 300
Shot 'boxes-list'
Click 242 240
Start-Sleep -Milliseconds 600
Click 242 308
Taken-Is 'apple.txt,cherry.txt' 'two boxes in the list'
Point 600 560
Start-Sleep 1
Shot 'boxes-list-ticked'
Send '^g'
Start-Sleep 1
# In both panes. What is selected on the other side stays, and its box is grey.
Send '^p'
Start-Sleep 1
Send '^a'
Taken-Is 'Alpha,apple.txt,banana.txt,Beta,cherry.txt,damson.txt' 'the second pane has a selection of its own'
Send '{F6}'
Taken-Is 'apple.txt,cherry.txt' 'and the first keeps what its boxes selected'
Shot 'boxes-two-panes'
Send '^p'
Start-Sleep 1
# Switched off, the room in the list goes too.
Click 500 450
Set-Row 'Mouse' 2 @('{ENTER}') 'settings-boxes'
Start-Sleep 1
Tick 'cherry'
Tick 'apple'
Taken-Is 'apple.txt' 'without boxes a click there is a usual one'
Send '^g'
Start-Sleep 1
Shot 'boxes-off-list'
Stop-App 'after the boxes'
Check (@((Get-Content $settings) -match '^boxes no$').Count -eq 1) 'the switch is kept'
Check ((Boxes-Now) -eq $boxesBefore) 'nothing among the files has changed'
$settingsBefore | Set-Content $settings -NoNewline
$wrongBoxes = $wrong
$wrong = $null

# On the laptop everything is a quarter larger. Used where `try.ps1` has this scaling.
function Ticks-At-125 {
    GoTo $boxes 'boxes'
    Start-Sleep 1
    foreach ($name in 'Beta', 'banana') { Click ([int](1.25 * $box[$name][0])) ([int](1.25 * $box[$name][1])); Start-Sleep -Milliseconds 600 }
    Shot 'boxes-125'
    Taken-Is 'banana.txt,Beta' 'the boxes at 125%'
    GoTo $names 'names'
    Send 'quart'
    Start-Sleep 1
}
