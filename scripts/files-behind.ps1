# Part of `files-drag.ps1`: the window lies behind that of another program, and files are dragged from it there. The other program is open,
# and its window does not stay above all others here, as it does for the rest.
$its = [Native.Mouse]::FindWindowW([NullString]::Value, 'partner')
Add-Type -Namespace Native -Name Order -MemberDefinition '
[DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr window, IntPtr after, int x, int y, int w, int h, uint how);'
# Without moving it or changing its size.
function Above($where) { [Native.Order]::SetWindowPos($its, $where, 0, 0, 0, 0, 3) | Out-Null }
function Covers { [long] $p = [long]540 -shl 32 -bor 780; [Native.Under]::WindowFromPoint($p) -eq $its }
function Its-Front { [Native.Mouse]::GetForegroundWindow() -eq $its }
# While the button is down Windows may name no window at all as the one in front, so what counts is that it is not ours and that ours is covered.
function Stays($what) {
    $front = [Native.Mouse]::GetForegroundWindow()
    Check ($front -ne (Window) -and (Covers)) "$what (in front: $(if ($front -eq $its) { 'the other one' } else { $front }), covered: $(Covers))"
}
function Our-Front { [Native.Mouse]::GetForegroundWindow() -eq (Window) }
# Ours is in front, then the other one.
function Behind {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = 'putting the window behind another one'
    [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
    Start-Sleep -Milliseconds 300
    Above 0
    [Native.Mouse]::SetForegroundWindow($its) | Out-Null
    Start-Sleep -Milliseconds 500
    Check ((Its-Front) -and (Covers)) 'the other program is in front'
}
Above (-2)
In $play
Behind
Point $at.apple[0] $at.apple[1]
Button 2
Start-Sleep -Milliseconds 400
Stays 'a press on a file leaves the window where it is'
Shot 'drag-behind-pressed'
LetGo
Check ((Our-Front) -and -not (Covers)) 'let go, it comes to the front'
Check ((Copied) -eq 'apple.txt') 'and the file is selected, as with any click'
Behind
Lift 'banana'
Stays 'nor does it come to the front while it drags'
[Native.Mouse]::SetCursorPos(770, 530) | Out-Null
Start-Sleep -Milliseconds 100
Partner
Shot 'drag-behind'
LetGo
Check ((Heard 'taken')[-1] -eq "$play\banana.txt") 'the other program gets what was dragged from behind it'
Check ((Its-Front) -and (Covers)) 'and is still in front'
Behind
Lift 'cherry'
Upon 'empty'
LetGo
Check ((Its-Front) -and (Covers)) 'let go over its own folder, it stays behind as well'
# The keys go to the program in front, so it is only told here whether Windows hears Esc.
Behind
Lift 'cherry'
[Native.Mouse]::SetCursorPos(770, 530) | Out-Null
Send '{ESC}'
Partner
LetGo
"    Esc while dragging from behind $(if (Test-Path "$partner\taken.txt") { 'is not heard' } else { 'cancels' })"
Remove-Item "$partner\taken.txt" -ErrorAction Ignore
Behind
Point 500 450
Button 2
Start-Sleep -Milliseconds 400
Check ((Our-Front) -and -not (Covers)) 'a press on an empty place brings it to the front at once'
LetGo
Behind
Point 90 40
Button 2
Start-Sleep -Milliseconds 400
Check ((Our-Front) -and -not (Covers)) 'and so does one on a tab'
LetGo
Behind
Point $at.Alpha[0] $at.Alpha[1]
foreach ($i in 1, 2) { Button 2; Button 4; Start-Sleep -Milliseconds 60 }
Expect 'Alpha' 'a double click from behind opens the folder'
Check (Our-Front) 'in front'
GoTo $play 'play'
Check ((Look $play) -eq $all) 'nothing was moved'
Above (-1)
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Start-Sleep -Milliseconds 500
