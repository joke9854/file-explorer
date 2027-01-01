# Changes files in the real window, with keys and mouse, and looks at the disk after each step.
# Loaded by files.ps1, which makes and removes the folder and the small drive.
. "$PSScriptRoot/files-shared.ps1"

$play = "$root\play"
$other = "$root\other"
$around = "$root\around"
New-Item -ItemType Directory $play, $other, $around, "$play\folder\deep", "$around\kept" | Out-Null
foreach ($n in 'apple', 'banana', 'cherry', 'damson', 'elder') { "text of $n" | Set-Content "$play\$n.txt" }
'in the folder' | Set-Content "$play\folder\inside.txt"
'far below' | Set-Content "$play\folder\deep\far.txt"
'never touched' | Set-Content "$around\kept\file.txt"
New-Item -ItemType Junction "$play\folder\link" -Target $around | Out-Null
$aroundBefore = Look $around

$settings = "$root\settings\settings.txt"
# The clicks below are for tiles with much space between them.
New-Item -ItemType Directory (Split-Path $settings) -Force | Out-Null
"file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
Start-Sized "`"$play`""
Expect 'play' 'start'
$all = Look $play

# To the Recycle Bin and back, one item and then several.
Send 'banana'
In $play
Send '{DEL}'
Until { -not (Test-Path "$play\banana.txt") } 'Del takes a file away'
Shot 'files-deleted'
Send '^z'
Same $play $all 'Ctrl+Z brings it back'
Start-Sleep 1
Send '^y'
Until { -not (Test-Path "$play\banana.txt") } 'Ctrl+Y takes it away again'
# The file is gone a little before the program knows, and until then it says no to Ctrl+Z.
Start-Sleep 1
Send '^z'
Same $play $all 'and back'
Start-Sleep 1
# A change of the size has its place among the operations with files.
Send 'banana'
In $play
Send '{DEL}'
Until { -not (Test-Path "$play\banana.txt") } 'a file goes away before the size changes'
Start-Sleep 1
Send '^{+}'
Send '^{+}'
Start-Sleep 2
Send '^z'
Start-Sleep 1
Check (-not (Test-Path "$play\banana.txt")) 'Ctrl+Z takes the size back first'
Send '^z'
Same $play $all 'and then brings the file back'
Start-Sleep 1
Send '{ESC}'
Send '{HOME}'
Send '+{RIGHT}'
Send '+{RIGHT}'
Shot 'files-several'
In $play
Send '{DEL}'
Until { -not (Test-Path "$play\folder") -and -not (Test-Path "$play\apple.txt") -and -not (Test-Path "$play\banana.txt") } 'three items at once'
Check ((Look $around) -eq $aroundBefore) 'what a junction leads to is still there'
Send '^z'
Same $play $all 'all three are back'
Start-Sleep 1

# With the mouse: single items with Ctrl, and a frame from an empty place around some.
Click 270 200
[Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
Click 484 200
[Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
Send '^c'
$list = [Windows.Forms.Clipboard]::GetFileDropList()
Check (($list | Split-Path -Leaf) -join ',' -eq 'folder,banana.txt') "a click and one with Ctrl: $list"
Point 900 420
Button 2
foreach ($p in @(880, 400), @(800, 340), @(740, 260), @(690, 200)) { Point $p[0] $p[1] }
Shot 'files-frame'
Button 4
Start-Sleep -Milliseconds 400
Send '^c'
$list = [Windows.Forms.Clipboard]::GetFileDropList()
Check (($list | Split-Path -Leaf) -join ',' -eq 'damson.txt,elder.txt') "a frame: $list"
Check ((Look $play) -eq $all) 'selecting changes nothing'

# The buttons of the toolbar go the same way as the keys, and a double click counts once.
function Twice($x, $y) { Point $x $y; foreach ($i in 1..2) { Button 2; Button 4; Start-Sleep -Milliseconds 30 }; Start-Sleep -Milliseconds 400 }
In $play
Click 377 200
Twice 257 97
Until { -not (Test-Path "$play\apple.txt") } 'the button deletes'
Start-Sleep 1.5
Shot 'files-button-deleted'
Check ((Test-Path "$play\banana.txt") -and (Test-Path "$play\cherry.txt")) 'a double click deletes once'
Click 302 97
Same $play $all 'the button for undoing brings it back'
Start-Sleep 1
Click 377 200
Click 158 97
GoToKeeping $other
In $other
Twice 191 97
Until { Test-Path "$other\apple.txt" } 'the buttons copy and paste'
Start-Sleep 1.5
Check (@(Dialogs).Count -eq 0 -and @(Get-ChildItem $other -Name).Count -eq 1) 'a double click pastes once'
Send '^z'
Until { @(Get-ChildItem $other -Name).Count -eq 0 } 'the pasted one is gone again'
Start-Sleep 1
GoToKeeping $play
Click 377 200
Click 224 97
Send 'ananas'
Send '{ENTER}'
Until { (Test-Path "$play\ananas.txt") -and -not (Test-Path "$play\apple.txt") } 'the button renames'
Start-Sleep 1
Click 302 97
Same $play $all 'and back'
Start-Sleep 1
Click 52 97
Shot 'files-menu-new'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep 1
Send 'made with the button'
Send '{ENTER}'
Until { Test-Path "$play\made with the button" } 'a new folder from the menu'
Start-Sleep 1
Send '^z'
Send '^z'
Same $play $all 'which is gone again'
Start-Sleep 1

# Permanently: the question comes first, and Enter means no.
Send 'cherry'
In $play
Send '+{DEL}'
Asked 'Shift+Del asks'
Shot 'files-permanently'
Send '{ENTER}'
Start-Sleep 1
Check ((Test-Path "$play\cherry.txt") -and @(Dialogs).Count -eq 0) 'Enter means no'
Send '+{DEL}'
Asked 'it asks again'
Send '{ESC}'
Start-Sleep 1
Check ((Test-Path "$play\cherry.txt") -and @(Dialogs).Count -eq 0) 'Esc means no'
# What is selected next is what the next key is about, and not what the question was about.
Send 'damson'
Send '^c'
$list = [Windows.Forms.Clipboard]::GetFileDropList()
Check ($list.Count -eq 1 -and $list[0] -eq "$play\damson.txt") "another item after the question: $list"
Send '{ESC}'
Send 'cherry'
Send '+{DEL}'
Asked 'and again'
Send '{LEFT}'
Send '{ENTER}'
Until { -not (Test-Path "$play\cherry.txt") } 'yes deletes permanently'
$all = Look $play

# Renaming: the extension stays, wrong and taken names change nothing.
Send '{ESC}'
Send 'damson'
In $play
Send '{F2}'
Shot 'files-rename'
Send 'plum'
Send '{DEL}'
Send '.'
Send '{ENTER}'
Until { Test-Path "$play\plum.txt" } 'a new name' 3
Send '^z'
Same $play $all 'the old name is back'
Start-Sleep 1
Send '{F2}'
Send 'elder'
Send '{ENTER}'
Start-Sleep 1
Shot 'files-taken'
Send '{ESC}'
Check ((Look $play) -eq $all) 'a name that is taken replaces nothing'
Send '{F2}'
Send 'a:b'
Send '{ENTER}'
Shot 'files-wrong-name'
Send '{ESC}'
Check ((Look $play) -eq $all) 'a name that is not possible'
Send '{F2}'
Send 'DAMSON'
Send '{ENTER}'
Until { (Get-ChildItem $play -Name) -ccontains 'DAMSON.txt' } 'only capital letters'
Send '^z'
Until { (Get-ChildItem $play -Name) -ccontains 'damson.txt' } 'and small ones again'
Start-Sleep 1

# A name that ends with a dot, with another file beside it that Windows takes for it. Only written out in full it can be made and found.
function In-Full { @([IO.Directory]::GetFiles("\\?\$play", 'zebra*') | Split-Path -Leaf | Sort-Object) -join ',' }
[IO.File]::WriteAllText("$play\zebra", 'another')
[IO.File]::WriteAllText("\\?\$play\zebra.", 'mine')
Start-Sleep 1
Send 'zebra.'
Send '{DEL}'
Start-Sleep 1
Shot 'files-dot'
Check ((In-Full) -eq 'zebra,zebra.') "it is not deleted, and neither is the other one: $(In-Full)"
Send '{F2}'
Send '^a'
Send 'zebra2'
Send '{ENTER}'
Until { (In-Full) -eq 'zebra,zebra2' } 'but it can be renamed'
Check ((Get-Content "$play\zebra2") -eq 'mine' -and (Get-Content "$play\zebra") -eq 'another') 'and is the right one'
Send '^z'
Until { (In-Full) -eq 'zebra,zebra.' } 'undone as well'
foreach ($n in 'zebra', 'zebra.') { [IO.File]::Delete("\\?\$play\$n") }
Same $play $all 'nothing else has changed'
Start-Sleep 1
Send '{ESC}'

# Where something is typed, the keys for files only work on the text.
Send 'elder'
Send '^f'
Send 'eld'
Send '{HOME}{DEL}'
Send '^a{DEL}'
Send '+{DEL}'
Send '{F2}'
Send '^z'
Start-Sleep 1
Check ((Look $play) -eq $all -and @(Dialogs).Count -eq 0) 'keys in the search box change no files'
Send '{ESC}'
Send '{ESC}'
Send 'elder'
Send '^l'
Send '{DEL}'
Send '+{DEL}'
Start-Sleep 1
Send '{ESC}'
Check ((Look $play) -eq $all -and @(Dialogs).Count -eq 0) 'nor in the path bar'

# A new folder, named and entered.
In $play
Send '^+n'
Start-Sleep 1
Shot 'files-new-folder'
Send 'fresh'
Send '{ENTER}'
Until { Test-Path "$play\fresh" } 'a new folder with its name'
Start-Sleep 1
Send '{ENTER}'
Expect 'fresh' 'it is selected and opens'
Send '%{LEFT}'
Expect 'play' 'back'
Send '^z'
Send '^z'
Until { (Look $play) -eq $all } 'undoing the name and then the folder'

# Copying and moving, with the clipboard that all programs share.
Send '{ESC}'
Send 'apple'
Send '^c'
$list = [Windows.Forms.Clipboard]::GetFileDropList()
Check ($list.Count -eq 1 -and $list[0] -eq "$play\apple.txt") 'other programs can paste it'
Send '^v'
Until { @(Get-ChildItem "$play\apple*").Count -eq 2 } 'a copy in the same folder'
Start-Sleep 1
Send '^z'
Same $play $all 'the copy is gone again'
GoTo $other 'other'
[Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@("$play\apple.txt", "$play\folder"))
In $other
Send '^v'
Until { (Test-Path "$other\apple.txt") -and (Test-Path "$other\folder\deep\far.txt") } 'files from another program'
Start-Sleep 1
Check ((Look $play) -eq $all) 'copying leaves the originals'
Check ((Look $around) -eq $aroundBefore) 'and what a junction leads to'
# Something with this name is there now, with other contents.
'other text' | Set-Content "$other\apple.txt"
Start-Sleep 1
$others = Look $other
foreach ($way in 'Esc', 'Skip', 'Replace') {
    [Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@("$play\apple.txt"))
    In $other
    Send '^v'
    Asked "a name that is taken: Windows asks ($way)"
    Shot "files-conflict-$way"
    if ($way -eq 'Esc') {
        # The window of the first question is hidden then, and that must not hide the second.
        Send '{ESC}'
        Send '^v'
        Asked 'Windows can ask again at once'
        Shot 'files-conflict-again'
        Send '{ESC}'
    } else { Answer $way "the answer '$way'" }
    Start-Sleep 1
    if ($way -eq 'Replace') {
        Until { (Get-Content "$other\apple.txt") -eq 'text of apple' } 'replaced when told to'
    } else {
        Check ((Look $other) -eq $others) "'$way' replaces nothing"
    }
    Check ((Look $play) -eq $all) "the original is still there ($way)"
}
In $other
$front = [Native.Mouse]::GetForegroundWindow()
Check ($front -eq (Window)) 'afterwards our window is in front again'
Send '^z'
Start-Sleep 1
Shot 'files-no-undo'
Check ((Get-Content "$other\apple.txt") -eq 'text of apple') 'replacing cannot be undone, and says so'

# Cut and paste, and back.
GoTo $play 'play'
Send 'elder'
Send '^x'
Shot 'files-cut'
$effect = [Windows.Forms.Clipboard]::GetDataObject().GetData('Preferred DropEffect')
Check ($effect.ReadByte() -eq 2) 'other programs see that it was cut'
GoToKeeping $other
In $other
Send '^v'
Until { (Test-Path "$other\elder.txt") -and -not (Test-Path "$play\elder.txt") } 'cut and pasted'
Start-Sleep 1
Check (-not [Windows.Forms.Clipboard]::ContainsFileDropList()) 'the clipboard does not lead to where it was'
Send '^z'
Same $play $all 'moved back'

# Another program may hold the clipboard for a moment, as the clipboard history does after each copy.
Add-Type -TypeDefinition '
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Holder {
    [DllImport("user32.dll")] static extern bool OpenClipboard(IntPtr w);
    [DllImport("user32.dll")] static extern bool CloseClipboard();
    [DllImport("user32.dll")] static extern bool EmptyClipboard();
    [DllImport("user32.dll")] static extern IntPtr SetClipboardData(uint format, IntPtr memory);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalAlloc(uint how, UIntPtr size);
    [DllImport("kernel32.dll")] static extern IntPtr GlobalLock(IntPtr m);
    [DllImport("kernel32.dll")] static extern bool GlobalUnlock(IntPtr m);
    // Holds it so many milliseconds, and may put a text on it at the end.
    public static void Hold(int time, string text) {
        var held = new ManualResetEvent(false);
        new Thread(() => {
            while (!OpenClipboard(IntPtr.Zero)) Thread.Sleep(1);
            held.Set();
            Thread.Sleep(time);
            if (!String.IsNullOrEmpty(text)) {
                EmptyClipboard();
                var chars = (text + "\0").ToCharArray();
                var memory = GlobalAlloc(2, (UIntPtr)(chars.Length * 2));
                Marshal.Copy(chars, 0, GlobalLock(memory), chars.Length);
                GlobalUnlock(memory);
                SetClipboardData(13, memory);
            }
            CloseClipboard();
        }).Start();
        held.WaitOne();
    }
}'
function Older { [Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@("$play\apple.txt")) }
GoTo $play 'play'
Older
Send 'damson'
In $play
[Holder]::Hold(600, '')
Send '^(cv)'
Until { Test-Path "$play\damson - Copy.txt" } 'copying waits for the clipboard, and pasting for copying'
Start-Sleep 1
Check (-not (Test-Path "$play\apple - Copy.txt")) 'the older files on the clipboard are not pasted'
if (Test-Path "$play\damson - Copy.txt") { Send '^z' }
Same $play $all 'the copy is gone again'
Start-Sleep 1
Older
Send 'damson'
[Holder]::Hold(2500, '')
Send '^(cv)'
Start-Sleep 1.3
Shot 'files-clipboard-busy'
Start-Sleep 2
Check ((Look $play) -eq $all) 'nothing is pasted when copying did not work'
Send 'damson'
[Holder]::Hold(500, 'newer')
Send '^c'
Start-Sleep 1
Shot 'files-clipboard-newer'
Check ([Windows.Forms.Clipboard]::GetText() -eq 'newer') 'what is newer stays on the clipboard'
Older
Send 'damson'
[Holder]::Hold(600, '')
Send '^v'
Until { Test-Path "$play\apple - Copy.txt" } 'pasting waits for the clipboard'
Start-Sleep 1
if (Test-Path "$play\apple - Copy.txt") { Send '^z' }
Same $play $all 'and that is gone again'
Start-Sleep 1
# The same with text, in a name that is being typed.
Send 'damson'
Send '{F2}'
Send '^a'
[Holder]::Hold(2500, '')
Send '^x'
Start-Sleep 1.3
Shot 'files-clipboard-busy-text'
Start-Sleep 1.5
Send '{END}2{ENTER}'
Until { Test-Path "$play\damson.txt2" } 'text that could not be copied is not cut'
Send '^z'
Same $play $all 'the old name is back again'
Start-Sleep 1
Send 'damson'
Send '{F2}'
Send '^a'
[Holder]::Hold(500, '')
Send '^x'
Start-Sleep 1
Send '{END}^v4{ENTER}'
Until { Test-Path "$play\damson.txt4" } 'text is cut as soon as it is on the clipboard'
Send '^z'
Same $play $all 'and the old name is back'
Start-Sleep 1

# Undoing can fail for a reason that passes.
function Name($from, $to) {
    Send $from
    In $play
    Send '{F2}'
    Send "$to{ENTER}"
    Until { Test-Path "$play\$to.txt" } "$from is now $to"
    Start-Sleep 1
}
function Refused($what) {
    Send '^z'
    Asked "Windows says that it is in use ($what)"
    Send '{ESC}'
    Start-Sleep 1
}
Name 'apple' 'pear'
Name 'damson' 'lemon'
$use = [IO.File]::Open("$play\lemon.txt", 'Open', 'Read', 'None')
Refused 'once'
Shot 'files-undo-refused'
$use.Close()
Send '^z'
Until { Test-Path "$play\damson.txt" } 'undoing works when the file is no longer in use'
Check (Test-Path "$play\pear.txt") 'and nothing else was undone meanwhile'
Start-Sleep 1
Send '^z'
Until { Test-Path "$play\apple.txt" } 'then the step before'
Start-Sleep 1
if (Test-Path "$play\lemon.txt") { Rename-Item "$play\lemon.txt" 'damson.txt' }
Same $play $all 'all names are back'
Name 'apple' 'pear'
Name 'damson' 'lemon'
$use = [IO.File]::Open("$play\lemon.txt", 'Open', 'Read', 'None')
Refused 'first'
if (Test-Path "$play\pear.txt") {
    Refused 'second'
    Refused 'third'
    Shot 'files-undo-given-up'
    Send '^z'
}
Until { Test-Path "$play\apple.txt" } 'after three times it no longer bars the way'
$use.Close()
if (Test-Path "$play\lemon.txt") { Rename-Item "$play\lemon.txt" 'damson.txt' }
Same $play $all 'and all is as before'
Start-Sleep 1

# Where there is no Recycle Bin, undoing a copy asks first. This machine is its own server, which has none.
$stick = "$root\stick"
$server = "\\localhost\$($stick[0])`$$($stick.Substring(2))"
New-Item -ItemType Directory $stick, "$root\source" | Out-Null
'was there before' | Set-Content "$stick\before.txt"
foreach ($n in 'one', 'two') { "source $n" | Set-Content "$root\source\$n.txt" }
if (-not (Test-Path "$server\before.txt")) { throw 'This machine does not offer its drives to itself' }
$sources = Look "$root\source"
$empty = Look $stick
GoTo $server 'stick'
$files = [Windows.Forms.DataObject]::new()
$files.SetFileDropList([Collections.Specialized.StringCollection]@("$root\source\one.txt", "$root\source\two.txt"))
[Windows.Forms.Clipboard]::SetDataObject($files, $true)
In $stick
Send '^v'
Until { (Test-Path "$stick\one.txt") -and (Test-Path "$stick\two.txt") } 'copied to a place without a Recycle Bin'
Start-Sleep 1
$copied = Look $stick
function In-Front { try { $e = [Windows.Automation.AutomationElement]::FocusedElement.Current; "'$($e.Name)' ($($e.ClassName), $((Get-Process -Id $e.ProcessId).Name))" } catch { "nothing: $_" } }
# More often than something may fail. Until 0.8.9 Esc did not close it once in about 150 times.
foreach ($no in @('{ENTER}') + @('{ESC}') * 12 + '{ENTER}') {
    Send '^z'
    Asked "undoing asks first, answered with $no"
    Shot 'files-undo-asks'
    $front = In-Front
    Send $no
    Start-Sleep 1
    if (@(Dialogs).Count) { "the question is still there: in front was $front, now $(In-Front)"; Shot 'files-undo-still-asks' }
    Check ((Look $stick) -eq $copied -and @(Dialogs).Count -eq 0) 'which means no, and nothing is deleted'
}
Shot 'files-undo-declined'
Send '^z'
Asked 'it still asks'
Send '{LEFT}'
Send '{ENTER}'
Until { (Look $stick) -eq $empty } 'yes deletes the copies and nothing else'
Start-Sleep 1
Check ((Look "$root\source") -eq $sources) 'the originals are as they were'
Check (@(Dialogs).Count -eq 0) 'and it asked only once'
Send '^+n'
Until { Test-Path "$stick\New folder" } 'a new folder there'
Start-Sleep 1
Send '{ESC}'
Send '^z'
Asked 'undoing that asks too'
Shot 'files-undo-asks-folder'
Send '{LEFT}'
Send '{ENTER}'
Until { (Look $stick) -eq $empty } 'and it is gone'
Start-Sleep 1

# Another program renames the folder above the one that is shown.
New-Item -ItemType Directory "$root\project\photos" | Out-Null
'photo' | Set-Content "$root\project\photos\one.txt"
GoTo "$root\project\photos" 'photos'
Start-Sleep 1
$renamed = try { Rename-Item "$root\project" 'renamed' -ErrorAction Stop; 'yes' } catch { "no: $_" }
Check ($renamed -eq 'yes') "the folder above an open one can be renamed: $renamed"
Start-Sleep 2
Shot 'files-folder-gone'
Expect (Split-Path $root -Leaf) 'the nearest folder above is shown instead'
GoTo "$root\renamed\photos" 'photos'
Start-Sleep 1
'later' | Set-Content "$root\renamed\photos\two.txt"
# Right after that, as installers do. In the moment in which the folder is read it can still be refused.
foreach ($try in 1..5) {
    try { Rename-Item "$root\renamed" 'project' -ErrorAction Stop; "renamed at try $try"; break } catch { Start-Sleep -Milliseconds 100 }
}
Check (Test-Path "$root\project") 'also right after something in it changed'
GoTo "$root\project\photos" 'photos'
Start-Sleep 1
Send 'two'
Send '{DEL}'
Until { -not (Test-Path "$root\project\photos\two.txt") } 'and the new file in it was seen'
GoTo $play 'play'
Start-Sleep 1
Remove-Item "$root\project", "$root\renamed" -Recurse -Force -ErrorAction Ignore
GoTo $other 'other'

# The window can be used while many files are copied, and closes only afterwards.
# Three items of which one is there already: skipping is not told like a failure.
New-Item -ItemType Directory "$root\three", "$root\three\both", "$other\both" | Out-Null
foreach ($n in 'first', 'second', 'apple') { "three $n" | Set-Content "$root\three\$n.txt" }
foreach ($n in 'one', 'two', 'same') { "from $n" | Set-Content "$root\three\both\$n.txt" }
'mine' | Set-Content "$other\both\same.txt"
function Paste-These($names) {
    $these = [Collections.Specialized.StringCollection]::new()
    foreach ($n in $names) { [void]$these.Add("$root\three\$n") }
    [Windows.Forms.Clipboard]::SetFileDropList($these)
    In $other
    Send '^v'
    Asked "Windows asks about one of: $names"
}
Paste-These 'first.txt', 'second.txt', 'apple.txt'
Answer 'Skip' 'one of three is skipped'
Until { (Test-Path "$other\first.txt") -and (Test-Path "$other\second.txt") } 'the other two are copied'
Check ((Get-Content "$other\apple.txt") -eq 'text of apple') 'the skipped one is as it was'
Start-Sleep 1
Shot 'files-skipped-item'
Paste-These 'both'
Answer 'Skip' 'a file in a folder is skipped'
Until { (Test-Path "$other\both\one.txt") -and (Test-Path "$other\both\two.txt") } 'the rest of the folder is copied'
Check ((Get-Content "$other\both\same.txt") -eq 'mine') 'the skipped file is as it was'
Start-Sleep 1
Shot 'files-skipped-inside'
Paste-These 'first.txt', 'both'
Send '{ESC}'
Start-Sleep 1
Shot 'files-stopped'
Check ((Get-Content "$other\both\same.txt") -eq 'mine') 'stopping replaces nothing'
# While Windows asks, another file is chosen. What is copied then must not take the selection away.
Paste-These 'apple.txt'
Click 700 420
Send 'second'
Answer 'Replace' 'replaced after another file was chosen'
Until { (Get-Content "$other\apple.txt") -eq 'three apple' } 'it is replaced'
Start-Sleep 1
Shot 'files-selection-kept'
Check ([Native.Mouse]::GetForegroundWindow() -eq (Window)) 'our window is in front again after the question'
Send '{DEL}'
Until { -not (Test-Path "$other\second.txt") } 'Del is for the file that was chosen'
Check (Test-Path "$other\apple.txt") 'and not for the one that was copied'
foreach ($name in 'later', 'named', 'spared', 'undone') { "$name" | Set-Content "$other\$name.txt" }
$many = "$root\many"
New-Item -ItemType Directory $many | Out-Null
foreach ($n in 1..15000) { [IO.File]::WriteAllText("$many\file $n.txt", "number $n") }
$manyBefore = Look $many

function Asking {
    $w = [Native.Mouse]::FindWindowW('OperationStatusWindow', [NullString]::Value)
    $w -ne 0 -and [Native.Mouse]::IsWindowVisible($w)
}

# The button in a message is for what the message says, and never for something newer.
$some = "$root\some"
New-Item -ItemType Directory $some, "$other\crowd" | Out-Null
foreach ($k in 1..3000) { [IO.File]::WriteAllText("$some\file $k.txt", "number $k") }
foreach ($k in 1..1000) { [IO.File]::WriteAllText("$other\crowd\file $k.txt", "number $k") }
$someBefore = Look $some
Start-Sleep 1
$otherBefore = Look $other
$notice = 932, 628
function Delete-One($name) {
    In $other
    Send $name
    Send '{DEL}'
    Until { -not (Test-Path "$other\$name*") } "deleted: $name"
}
Delete-One 'spared'
Start-Sleep 1
Shot 'files-message'
Click $notice[0] $notice[1]
Same $other $otherBefore 'the button in the message undoes it'
Start-Sleep 1
[Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@($some))
# The copy waits already when the message comes, or it starts while the message is there.
foreach ($way in 'waits', 'comes later') {
    if ($way -eq 'waits') {
        In $other
        Send 'crowd'
        # With the mouse, since a window of Windows may be in front for a moment and get the keys.
        Point 191 97
        [Windows.Forms.SendKeys]::SendWait('{DEL}')
        Button 2; Button 4
        Start-Sleep -Milliseconds 200
        Shot 'files-message-before'
        $gone = "$other\crowd"
    } else {
        Delete-One 'spared'
        Start-Sleep 1
        Send '^v'
        $gone = "$other\spared.txt"
    }
    Until { Test-Path "$other\some\*" } "the copy goes on ($way)"
    Check (-not (Test-Path $gone)) "after the deletion ($way)"
    Shot "files-message-old-$($way -replace ' ', '-')"
    Click $notice[0] $notice[1]
    $so = @(Get-ChildItem "$other\some" -Name).Count
    Check ($so -lt 3000) "the click came while it was copied ($way): $so of 3000"
    Shot "files-message-clicked-$($way -replace ' ', '-')"
    Until { @(Get-ChildItem "$other\some" -Name).Count -eq 3000 } "all is copied ($way)" 60
    # If the click had been taken for the copy, it would be undone now.
    Start-Sleep 5
    Check ((Look "$other\some") -eq $someBefore) "the click did not undo the copy ($way)"
    Check (-not (Test-Path $gone)) "nor anything else ($way)"
    In $other
    Send '^z'
    Until { -not (Test-Path "$other\some") } "Ctrl+Z undoes the copy ($way)" 60
    # The folder is gone well before the program is told that this is done.
    Start-Sleep 8
    Send '^z'
    Same $other $otherBefore "and then the deletion ($way)"
    Start-Sleep 3
}
# While Windows deletes, its own window is in front before it can be seen, and must not get the keys.
foreach ($wait in 50, 100, 150, 200, 300) {
    In $other
    Send 'spared'
    [Windows.Forms.SendKeys]::SendWait('{DEL}')
    Start-Sleep -Milliseconds $wait
    [Windows.Forms.SendKeys]::SendWait('named')
    Start-Sleep 1
    Send '^c'
    $list = [Windows.Forms.Clipboard]::GetFileDropList()
    Check (($list | Split-Path -Leaf) -eq 'named.txt') "keys $wait ms after Del are for our window: $list"
    Start-Sleep 1
    Send '^z'
    Same $other $otherBefore "as before ($wait ms)"
    Start-Sleep 1
}
# But what can be seen gets them, above all a question.
'text of another' | Set-Content "$root\named.txt"
[Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@($some, "$root\named.txt"))
foreach ($i in 1..3) {
    In $other
    Send '^v'
    Until { (Asking) -and (Test-Path "$other\some\file 3000.txt") } "a question after copying ($i)" 40
    Start-Sleep 1
    $front = [Native.Mouse]::GetForegroundWindow()
    Check ($front -eq [Native.Mouse]::FindWindowW('OperationStatusWindow', [NullString]::Value)) "it is in front ($i)"
    Send '{ESC}'
    Until { -not (Asking) } "and gets the keys ($i)"
    Start-Sleep 2
    Remove-Item "$other\some" -Recurse -ErrorAction Ignore
    Start-Sleep 1
}
Same $other $otherBefore 'nothing else was changed'
# The message goes while the mouse button is down, and right before a click.
Delete-One 'spared'
Point $notice[0] $notice[1]
Start-Sleep 6
Button 2
Start-Sleep 3
Button 4
Start-Sleep 1
Click $notice[0] $notice[1]
Start-Sleep 1
Check (-not (Test-Path "$other\spared.txt")) 'a click for a message that is gone does nothing'
Send '^z'
Same $other $otherBefore 'and Ctrl+Z still works'
Start-Sleep 1
# The folder changes while a menu is open, or while a button is held down. Going up selects the folder we were in.
$rootBefore = @(Get-ChildItem $root -Name) -join ','
$name = Split-Path $root -Leaf
In $other
Click 52 97
Send '%{UP}'
Expect $name 'up while the menu is open'
Shot 'files-menu-elsewhere'
Click 90 141
Start-Sleep 1
Shot 'files-menu-elsewhere-clicked'
Check ((@(Get-ChildItem $root -Name) -join ',') -eq $rootBefore) 'the menu makes no folder in another place'
Send '{ESC}'
Send '%{LEFT}'
Expect 'other' 'back'
Send 'spared'
Point 257 97
Button 2
Send '%{UP}'
Button 4
Start-Sleep 2
Shot 'files-button-elsewhere'
Check ((@(Get-ChildItem $root -Name) -join ',') -eq $rootBefore) 'the button deletes nothing in another place'
Same $other $otherBefore 'nor where it was pressed'
Send '%{LEFT}'
Expect 'other' 'back again'
Remove-Item "$other\crowd" -Recurse

# Typing goes on while the window with the progress comes into view. A key that was meant for our window must not press "Cancel" there.
[Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@($many))
$typed = foreach ($key in 'q', ' ', '{ENTER}', 'q', ' ', '{ENTER}') {
    In $other
    Send '{ESC}'
    [Windows.Forms.SendKeys]::SendWait('^v')
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "typing '$key' while files are copied"
    $came = $null
    # Until a second after it can be seen.
    while ($clock.ElapsedMilliseconds -lt 12000 -and ($null -eq $came -or $clock.ElapsedMilliseconds -lt $came + 1000)) {
        [Windows.Forms.SendKeys]::SendWait($key)
        if ($null -eq $came -and (Asking)) { $came = $clock.ElapsedMilliseconds }
        Start-Sleep -Milliseconds 30
    }
    $behind = [Native.Mouse]::GetForegroundWindow() -eq (Window)
    Shot 'files-typing'
    $first = @(Get-ChildItem "$other\many" -Name).Count
    Start-Sleep -Milliseconds 700
    $then = @(Get-ChildItem "$other\many" -Name).Count
    $goes = $then -gt $first -or $then -eq 15000
    "typing '$key': the window came after $came ms, ours was in front at the end: $behind, $first and then $then files, not stopped: $goes"
    # Whatever is left of it is stopped now, by the window in front.
    if (Asking) { Send '{ESC}' }
    foreach ($i in 1..100) { if (-not (Asking)) { break }; Start-Sleep -Milliseconds 200 }
    Start-Sleep 1
    Remove-Item "$other\many" -Recurse -ErrorAction Ignore
    Start-Sleep 1
}
$typed
"::notice title=Typing while files are copied::$($typed -join '%0A')"
Check ($typed.Count -eq 6 -and -not ($typed -match 'not stopped: False')) 'typing stops no copying'
# But Esc must stop it: in the very moment the window comes, and also straight after typing, once it could be seen for a second.
foreach ($typing in $false, $true) {
    In $other
    Send '{ESC}'
    [Windows.Forms.SendKeys]::SendWait('^v')
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $came = $null
    while ($clock.ElapsedMilliseconds -lt 12000 -and ($null -eq $came -or ($typing -and $clock.ElapsedMilliseconds -lt $came + 1100))) {
        if ($typing) { [Windows.Forms.SendKeys]::SendWait('q') }
        if ($null -eq $came -and (Asking)) { $came = $clock.ElapsedMilliseconds }
        Start-Sleep -Milliseconds 20
    }
    # One that comes a moment too early only counts for our window, so it is pressed again, as a person would.
    $clock.Restart()
    $presses = 0
    while ((Asking) -and $clock.ElapsedMilliseconds -lt 5000) { [Windows.Forms.SendKeys]::SendWait('{ESC}'); $presses++; Start-Sleep -Milliseconds 100 }
    Check (-not (Asking) -and $clock.ElapsedMilliseconds -lt 2000) "Esc stops the copying after $($clock.ElapsedMilliseconds) ms and $presses presses$(if ($typing) { ', straight after typing' })"
    Start-Sleep 2
    Check (@(Get-ChildItem "$other\many" -Name -ErrorAction Ignore).Count -lt 15000) 'and not all were copied'
    Remove-Item "$other\many" -Recurse -ErrorAction Ignore
    Start-Sleep 1
}
Same $other ((($otherBefore -split "`n") -notmatch '^.crowd') -join "`n") 'and nothing else happened'

[Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@($many))
In $other
Send '^v'
Start-Sleep 2
$front = [Native.Mouse]::GetForegroundWindow()
"While copying: our window takes input: $([Native.Mouse]::IsWindowEnabled((Window))), is in front: $($front -eq (Window))"
Check ([Native.Mouse]::IsWindowEnabled((Window))) 'Windows does not lock the window meanwhile'
# The window with the progress may be in front, so first a click beside the items.
Shot 'files-copying'
Click 700 420
# What can take long waits for the copying. Esc or Ctrl+Z cancels it, and a new name does not wait.
Send 'spared'
Send '{DEL}'
Shot 'files-waiting'
Send '{ESC}'
Shot 'files-cancelled'
Send 'undone'
Send '{DEL}'
Send '^z'
Send 'later'
Send '{DEL}'
Send 'named'
Send '{F2}'
Send 'renamed'
Send '{ENTER}'
Until { Test-Path "$other\renamed.txt" } 'a new name does not wait'
Check (Test-Path "$other\later.txt") 'deleting waits'
Check (@(Get-ChildItem "$other\many" -Name).Count -lt 15000) 'all of that while files are copied'
Send '%{UP}'
$name = Split-Path $root -Leaf
Expect $name 'the window works while files are copied'
Shot 'files-busy'
Close
Start-Sleep 1
Check (-not $app.HasExited) 'it does not close in the middle'
Shot 'files-closing'
$pulse.at = [DateTime]::UtcNow.AddSeconds(60)
Check ($app.WaitForExit(90000) -and $app.ExitCode -eq 0) 'it closes when all is copied'
Check ((Look "$other\many") -eq $manyBefore -and (Look $many) -eq $manyBefore) 'all files were copied'
Check (-not (Test-Path "$other\later.txt")) 'what waited is done before it closes'
Check ((Test-Path "$other\spared.txt") -and (Test-Path "$other\undone.txt")) 'what was cancelled is not done'

# A large folder is counted in the preview while it is renamed and deleted. That must not wait or fail.
$counted = "$root\counted"
New-Item -ItemType Directory "$counted\many" | Out-Null
foreach ($n in 1..3000) { New-Item -ItemType Directory "$counted\many\part $n" | Out-Null; [IO.File]::WriteAllText("$counted\many\part $n\x.txt", 'x') }
$settingsHere = Get-Content $settings -Raw
"file-explorer settings 1`npreview open`n" | Set-Content $settings -NoNewline
Start-Sized "`"$counted`""
Send '{HOME}'
In $counted
Send '{F2}'
Send 'few'
Send '{ENTER}'
Until { (Test-Path "$counted\few") -and -not (Test-Path "$counted\many") } 'a folder is renamed while it is counted' 5
Start-Sleep 1
Send '^z'
Until { Test-Path "$counted\many" } 'and gets its name back' 5
Start-Sleep 1
Send '{HOME}'
Start-Sleep -Milliseconds 300
In $counted
Send '{DEL}'
Until { -not (Test-Path "$counted\many") } 'and is deleted while it is counted' 60
Until { @(Dialogs).Count -eq 0 } 'and no window stays'
Shot 'files-counted'
Stop-App 'after changing what is counted'
$settingsHere | Set-Content $settings -NoNewline

# A drive that is taken away in the middle of moving something to it.
$crashes = @()
# Windows' window crashed the program when it got another key after the answer, so all of these are tried.
function StopAsking($way) {
    Check (Asking) "Windows tells that the drive is gone ($way)"
    if ($way -like '*click') {
        $r = [Drawing.Rectangle]::Empty
        [Native.Mouse]::GetWindowRect([Native.Mouse]::FindWindowW('OperationStatusWindow', [NullString]::Value), [ref]$r) | Out-Null
        # "Cancel" is the last button; the third and fourth number are the right and lower edge.
        [Native.Mouse]::SetCursorPos($r.Width - 74, $r.Height - 72) | Out-Null
        Start-Sleep -Milliseconds 200
        Button 2; Button 4
        if ($way -eq 'double click') { Button 2; Button 4; Start-Sleep -Milliseconds 300; Button 2; Button 4 }
    } elseif ($way -eq 'Esc held') {
        Send '{ESC 15}'
    } elseif ($way -eq 'Esc often') {
        foreach ($i in 1..5) { Send '{ESC}' }
    } else { Send '{ESC}' }
    Start-Sleep -Milliseconds 300
    Check (-not (Asking)) "it no longer asks ($way)"
}
$ways = 'Esc', 'Esc often', 'Esc held', 'click', 'double click'
foreach ($turn in $ways) {
    "--- $turn"
    Remove-Item 'V:\large', "$root\large" -Recurse -Force -ErrorAction Ignore
    New-Item -ItemType Directory "$root\large" | Out-Null
    # Many small ones, so that it takes long enough.
    $count = 4000
    foreach ($n in 1..$count) { [IO.File]::WriteAllText("$root\large\$n.txt", "$n".PadLeft(3000)) }
    $moving = [Windows.Forms.DataObject]::new()
    $moving.SetFileDropList([Collections.Specialized.StringCollection]@("$root\large"))
    $moving.SetData('Preferred DropEffect', [IO.MemoryStream]::new([byte[]](2, 0, 0, 0)))
    [Windows.Forms.Clipboard]::SetDataObject($moving, $true)
    Start-App "V:\"
    Expect 'V:' 'the small drive'
    Send '^v'
    Until { Test-Path 'V:\large\*' } 'the first files arrive'
    $pulse.at = [DateTime]::UtcNow.AddSeconds(30)
    Disk "select vdisk file=`"$disk`"", 'detach vdisk'
    $attached = $false
    Start-Sleep 3
    Shot "files-drive-gone-$($turn -replace ' ', '-')"
    StopAsking $turn
    $left = [Collections.Generic.HashSet[string]]@(Get-ChildItem "$root\large" -Name -ErrorAction Ignore)
    "$($left.Count) of $count are still where they were"
    Check ($left.Count -gt 0) 'the drive went away in the middle'
    Disk "select vdisk file=`"$disk`"", 'attach vdisk'
    $attached = $true
    Start-Sleep 2
    $whole = [Collections.Generic.HashSet[string]]::new()
    foreach ($f in Get-ChildItem 'V:\large' -ErrorAction Ignore) {
        if ((Get-Content $f.FullName -Raw) -eq $f.BaseName.PadLeft(3000)) { $whole.Add($f.Name) | Out-Null }
    }
    $lost = 1..$count | ForEach-Object { "$_.txt" } | Where-Object { -not $left.Contains($_) -and -not $whole.Contains($_) }
    Check (-not $lost) "no file is lost or cut short when the drive goes away: $($lost | Select-Object -First 10)"
    try { Stop-App 'after the drive went away'; 'it ended well' } catch { "crash: $_"; $crashes += $turn }
}
Check (-not $crashes) "no crash; turns with one: $($crashes -join '; ')"
Check ((Look $around) -eq $aroundBefore) 'nothing around was touched'
