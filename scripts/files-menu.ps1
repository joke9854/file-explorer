# Uses the right-click menu in the real window and looks at the disk after each step. Loaded by files.ps1, which
# makes and removes the folder and the small drive.
. "$PSScriptRoot/files-shared.ps1"

$play = "$root\play"
New-Item -ItemType Directory "$play\folder" | Out-Null
foreach ($n in 'apple', 'banana', 'cherry', 'damson') { "text of $n" | Set-Content "$play\$n.txt" }
# folder, apple, banana, cherry, damson
$at = @{ folder = 272, 155; apple = 398, 155; banana = 524, 155; cherry = 650, 155; damson = 776, 155; empty = 500, 450 }
$A = [Windows.Automation.AutomationElement]

# The menus that are open, the first one first. They may belong to either process.
function Menus {
    $kind = [Windows.Automation.PropertyCondition]::new($A::ClassNameProperty, '#32768')
    try { @($A::RootElement.FindAll('Children', $kind)) } catch { }
}
function Entries {
    $kind = [Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty, [Windows.Automation.ControlType]::MenuItem)
    foreach ($m in Menus) { try { $m.FindAll('Descendants', $kind) } catch { } }
}
function Names { @(Entries | ForEach-Object { try { $_.Current.Name } catch { } }) }
function Opens($what, $seconds = 15) {
    $began = Get-Date
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    while (((Get-Date) - $began).TotalSeconds -lt $seconds) {
        if (@(Entries).Count -gt 0) { "ok: $what, after $([int]((Get-Date) - $began).TotalMilliseconds) ms"; Start-Sleep -Milliseconds 300; return }
        Start-Sleep -Milliseconds 20
    }
    Check $false $what
}
function Right($name, $what) {
    Point $at[$name][0] $at[$name][1]
    Button 8
    Start-Sleep -Milliseconds 60
    Button 0x10
    Opens $what
}
# Clicks on an entry, as a person does. The names may come with their keys.
function Choose($name) {
    foreach ($try in 1..20) {
        foreach ($e in Entries) {
            try {
                if (($e.Current.Name -split "`t")[0] -ne $name) { continue }
                $r = $e.Current.BoundingRectangle
                [Native.Mouse]::SetCursorPos($r.X + $r.Width / 2, $r.Y + $r.Height / 2) | Out-Null
                Start-Sleep -Milliseconds 150
                Button 2; Button 4
                Start-Sleep -Milliseconds 600
                "ok: chose '$name'"
                return
            } catch { }
        }
        Start-Sleep -Milliseconds 100
    }
    Check $false "there is no '$name' among: $((Names) -join ' | ')"
    Send '{ESC}'
}
function Makers { @(Get-CimInstance Win32_Process -Filter "Name = 'file-explorer.exe'" | Where-Object { $_.CommandLine -like '*--menu-helper*' }) }
function Undo($what) { Start-Sleep -Milliseconds 800; Send '^z'; Same $play $all $what; Start-Sleep -Milliseconds 800 }
function Copied { ([Windows.Forms.Clipboard]::GetFileDropList() | Split-Path -Leaf) -join ',' }

$settings = "$root\settings\settings.txt"
Start-App "`"$play`""
Expect 'play' 'start'
$all = Look $play
Check ((Makers).Count -eq 0) 'nothing is started for the menu before it is needed'

Right 'apple' 'the first menu of a file'
Shot 'menu-file'
$names = Names
"A file: $($names -join ' | ')"
foreach ($n in 'Cut', 'Copy', 'Delete', 'Rename', 'Properties') { Check (@($names | Where-Object { $_ -like "$n*" }).Count -gt 0) "it has '$n'" }
Check ((Makers).Count -eq 1) 'it is made by another process'
Makers | ForEach-Object { "That takes $([int]((Get-Process -Id $_.ProcessId).PrivateMemorySize64 / 1MB)) MB of memory" }
Send '{ESC}'
Start-Sleep 1
Check (@(Menus).Count -eq 0 -and (Look $play) -eq $all) 'Esc closes it and changes nothing'
Check ([Native.Mouse]::GetForegroundWindow() -eq (Window)) 'our window is in front again'
Right 'folder' 'the second menu, of a folder'
Shot 'menu-folder'
"A folder: $((Names) -join ' | ')"
Click 500 450
Start-Sleep -Milliseconds 500
Check (@(Menus).Count -eq 0) 'a click elsewhere closes it'

# Our own entries.
In $play
Right 'apple' 'for deleting'
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") } 'deleted'
Undo 'our own undo brings it back'
Click 398 155
[Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
Click 650 155
[Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
Right 'cherry' 'for two files'
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") -and -not (Test-Path "$play\cherry.txt") } 'both deleted'
Check (Test-Path "$play\banana.txt") 'and not the one between'
Undo 'both are back'
Right 'banana' 'for deleting permanently'
[Native.Mouse]::keybd_event(0x10, 0, 0, [UIntPtr]::Zero)
Choose 'Delete'
[Native.Mouse]::keybd_event(0x10, 0, 2, [UIntPtr]::Zero)
Asked 'with Shift it asks first'
Send '{ENTER}'
Start-Sleep 1
Check ((Look $play) -eq $all) 'and Enter means no'
Right 'banana' 'for renaming'
Choose 'Rename'
Send 'plum{ENTER}'
Until { Test-Path "$play\plum.txt" } 'renamed'
Undo 'the old name is back'
Right 'banana' 'for copying'
Choose 'Copy'
Until { (Copied) -eq 'banana.txt' } 'copied'
Right 'folder' 'for pasting into a folder'
Choose 'Paste'
Until { Test-Path "$play\folder\banana.txt" } 'pasted into the folder'
Undo 'and gone again'
Right 'cherry' 'for cutting'
Choose 'Cut'
Until { (Copied) -eq 'cherry.txt' } 'cut'
Check ((Look $play) -eq $all) 'which moves nothing yet'
Right 'empty' 'the menu of the folder itself'
Shot 'menu-inside'
"The folder itself: $((Names) -join ' | ')"
Send '{ESC}'
Right 'banana' 'for copying again'
Choose 'Copy'
Until { (Copied) -eq 'banana.txt' } 'copied again'
Right 'empty' 'for pasting here'
Choose 'Paste'
Until { @(Get-ChildItem $play -Filter 'banana*').Count -eq 2 } 'pasted here'
Undo 'and gone again too'

# New things: a folder is ours, the rest is done by Windows.
Right 'empty' 'for a new folder'
Choose 'New'
Start-Sleep 1
Shot 'menu-new'
Choose 'Folder'
Send 'fresh{ENTER}'
Until { Test-Path "$play\fresh" } 'a new folder with its name'
Start-Sleep -Milliseconds 800
Send '^z'
Send '^z'
Same $play $all 'undone'
Start-Sleep 1

# The keyboard.
Send 'damson'
Send '+{F10}'
Opens 'from the keyboard'
Shot 'menu-keyboard'
Choose 'Delete'
Until { -not (Test-Path "$play\damson.txt") } 'it is about the selected file'
Undo 'back'

# A folder opens here, a file where Windows opens it.
Right 'folder' 'for opening'
Choose 'Open'
Expect 'folder' 'a folder opens in our window'
Send '%{LEFT}'
Expect 'play' 'back again'

# An entry of Windows, with a window that has to stay.
Right 'apple' 'for the properties'
Choose 'Properties'
Until { [Native.Mouse]::FindWindowW('#32770', 'apple.txt Properties') -ne 0 } 'the properties of the file'
Shot 'menu-properties'
Stop-App 'while an entry still has a window'
Start-Sleep 12
$sheet = [Native.Mouse]::FindWindowW('#32770', 'apple.txt Properties')
Check ($sheet -ne 0) 'that window stays when ours is closed'
[Native.Mouse]::PostMessageW($sheet, 0x10, 0, 0) | Out-Null
Until { (Makers).Count -eq 0 } 'then the other process ends by itself' 25

# When the other process fails, there is a simple menu.
Start-App "`"$play`""
Expect 'play' 'start again'
Right 'apple' 'the menu once more'
Makers | ForEach-Object { Stop-Process -Id $_.ProcessId -Force }
Start-Sleep 1
Check (-not $app.HasExited -and @(Menus).Count -eq 0) 'the window goes on when the other process ends'
Right 'apple' 'a new one takes its place'
Send '{ESC}'
Start-Sleep -Milliseconds 500
Stop-App 'at the end'
$env:FILE_EXPLORER_TEST_CRASH = 'menu'
Start-App "`"$play`""
Remove-Item Env:FILE_EXPLORER_TEST_CRASH
Expect 'play' 'start with a menu that always fails'
Right 'apple' 'the simple menu'
Shot 'menu-simple'
Check ((Names) -join ',' -eq 'Open,Cut,Copy,Delete,Rename') "its entries: $((Names) -join ',')"
Choose 'Delete'
Until { -not (Test-Path "$play\apple.txt") } 'and it works too'
Undo 'with undo'
Stop-App 'after the simple menu'
Until { (Makers).Count -eq 0 } 'nothing is left running' 25
