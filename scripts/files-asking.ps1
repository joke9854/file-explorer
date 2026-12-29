# Only to learn something: Esc twice did not close our question before deleting for good, in about 150 times, although "Cancel" had
# the keys. This asks it many times. In turns, the window is looked at through UI Automation before the key, as the tests do, or not.
. "$PSScriptRoot/files-shared.ps1"
Add-Type -Namespace Native -Name Question -MemberDefinition '
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr FindWindowW(string kind, string title);
[DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr window);
[DllImport("user32.dll")] public static extern IntPtr GetForegroundWindow();'
function Question { $w = [Native.Question]::FindWindowW('#32770', 'Delete permanently'); if ($w -ne 0 -and [Native.Question]::IsWindowVisible($w)) { $w } else { 0 } }
$settings = "$root\settings.txt"
$stick = "$root\stick"
$server = "\\localhost\$($stick[0])`$$($stick.Substring(2))"
New-Item -ItemType Directory $stick, "$root\source" | Out-Null
foreach ($n in 'one', 'two') { "source $n" | Set-Content "$root\source\$n.txt" }
Start-Sized "`"$server`""
$files = [Windows.Forms.DataObject]::new()
$files.SetFileDropList([Collections.Specialized.StringCollection]@("$root\source\one.txt", "$root\source\two.txt"))
[Windows.Forms.Clipboard]::SetDataObject($files, $true)
In $stick
Send '^v'
Until { (Test-Path "$stick\one.txt") -and (Test-Path "$stick\two.txt") } 'copied to a place without a Recycle Bin'
Start-Sleep 1
$copied = Look $stick
$ways = 'not looked at', 'looked at before', 'looked at just before'
$stayed = @{}
$times = 0
$clock = [Diagnostics.Stopwatch]::StartNew()
while ($clock.Elapsed.TotalMinutes -lt 8.5) {
    $way = $ways[$times % 3]
    $times++
    Send '^z'
    foreach ($i in 1..50) { if ((Question) -ne 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -eq 0) { throw 'no question came' }
    if ($way -ne 'not looked at') { Dialogs | Out-Null }
    Start-Sleep -Milliseconds 500
    $front = [Native.Question]::GetForegroundWindow() -eq (Question)
    if ($way -eq 'looked at just before') { try { [Windows.Automation.AutomationElement]::FocusedElement.Current.Name | Out-Null } catch { } }
    [Windows.Forms.SendKeys]::SendWait('{ESC}')
    foreach ($i in 1..20) { if ((Question) -eq 0) { break }; Start-Sleep -Milliseconds 50 }
    if ((Question) -ne 0) {
        $stayed[$way]++
        [Windows.Forms.SendKeys]::SendWait('{ESC}')
        Start-Sleep -Milliseconds 700
        "stayed at time ${times}, ${way}, in front: $front, closed by a second Esc: $((Question) -eq 0)"
        if ((Question) -ne 0) { Shot 'asking-stays'; throw 'a second Esc does not close it either' }
    }
    Start-Sleep -Milliseconds 300
}
foreach ($way in $ways) { "::notice title=Esc::${way}: stayed $([int]$stayed[$way]) of about $([int]($times / 3)) times" }
Check ((Look $stick) -eq $copied) 'nothing was deleted'
Stop-App 'after asking many times'
