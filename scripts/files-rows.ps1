# Which rows our own right-click menus have and in what order, chosen in the settings, and Alt+Enter for Properties.
# Loaded by files.ps1, which makes and removes the folder.
. "$PSScriptRoot/files-shared.ps1"
. "$PSScriptRoot/files-look.ps1"
Add-Type -Name Screen -Namespace Native -MemberDefinition '
[DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr how);
[DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint what, int on, IntPtr more, uint tell);'
$play = "$root\play"
$settings = "$root\settings\settings.txt"
New-Item -ItemType Directory "$play\folder\inside", (Split-Path $settings) | Out-Null
foreach ($n in 'apple', 'banana') { "text of $n" | Set-Content "$play\$n.txt" }
$at = @{ folder = 272, 176; apple = 384, 176 }
$empty = 700, 500
function Settings { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) }
# The names of the rows that are asked about, in the order in which they are in the menu.
function Of($those) { (Names | Where-Object { $_ -in $those }) -join ', ' }
function Is-Order($those, $what) { $now = Of $those; Check ($now -eq ($those -join ', ')) "${what}: $now" }
# Opens the page with one of its lists. The keys are at the choice of the list then.
function Open-Page($list) {
    Send '^,'
    Until { (Settings) -ne 0 -and [Native.Mouse]::GetForegroundWindow() -eq (Settings) } 'the settings are open'
    Send '{END}'; Send '{UP}'; Send '{TAB}'; Send '{HOME}'
    foreach ($i in 1..3) { if ($i -le $list) { Send '{RIGHT}' } }
}
function Close-Page { Send '{ESC}'; Until { (Settings) -eq 0 } 'the settings are closed' }
# It is written up to 3 seconds after a change.
function Line($which) { Start-Sleep 3.5; @(@(Get-Content $settings) -match "^menu $which ") -join ' | ' }
function In-Page($x, $y, $by = 1) {
    $p = [Drawing.Point]::new($x * $by, $y * $by)
    [Native.Mouse]::ClientToScreen((Settings), [ref]$p) | Out-Null
    [Native.Mouse]::SetCursorPos($p.X, $p.Y) | Out-Null
    Start-Sleep -Milliseconds 80
}
function Right-Empty($what) { Point $empty[0] $empty[1]; Button 8; Start-Sleep -Milliseconds 60; Button 0x10; Opens $what }
function Sheet-Of($name, $what) {
    Until { [Native.Mouse]::FindWindowW('#32770', "$name Properties") -ne 0 } $what
    $sheet = [Native.Mouse]::FindWindowW('#32770', "$name Properties")
    Start-Sleep -Milliseconds 700
    Shot "alt-enter-$name"
    [Native.Mouse]::PostMessageW($sheet, 0x10, 0, 0) | Out-Null
    Until { [Native.Mouse]::FindWindowW('#32770', "$name Properties") -eq 0 } 'and closes again'
    [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
    Start-Sleep -Milliseconds 400
}

"file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
Start-Sized "`"$play`""
Expect 'play' 'start'
$all = Look $play

'--- as it was'
$file = 'Open', 'Open with', 'Copy as path', 'Add to favourites', 'Put in a new folder', 'Compress to', 'More programs', 'Hide', 'Who is using it?', 'Properties', 'Menu of Windows'
Right 'apple' 'the menu of a file'
Is-Order $file 'the usual order'
Shot 'rows-usual-file'
Press 0x1B
Right-Empty 'the menu of the folder'
$place = 'New', 'Paste', 'Undo', 'Order by', 'Group by', 'Grid', 'List', 'Use the standard view', 'Select all', 'Refresh', 'More programs', 'Properties', 'Menu of Windows'
Is-Order $place 'the usual order'
Shot 'rows-usual-place'
Press 0x1B

'--- with the keys'
Open-Page 0
Start-Sleep 1
Shot 'rows-page-files'
# The second row, "Open with", is switched off, and the first one goes below it.
Send '{TAB}'; Send '{TAB}'
Send '{ENTER}'
Send '+{TAB}'
Send '+%{DOWN}'
Shot 'rows-page-keys'
Close-Page
$line = Line 'files'
Check ($line -like 'menu files -with open *') "it is kept: $line"
Right 'apple' 'the menu after that'
Check (@((Names) -eq 'Open with').Count -eq 0) 'a row that is switched off is not there'
Is-Order @($file | Where-Object { $_ -ne 'Open with' }) 'the others are'
Press 0x1B
Right 'folder' 'the menu of a folder'
Is-Order @('Open', 'Open in new tab', 'Copy as path', 'Properties', 'Menu of Windows') 'which has a list of its own'
Press 0x1B

'--- with the mouse'
Open-Page 0
# "Add to favourites" by its dots, above all others. Esc first, which leaves everything as it was.
foreach ($no in $true, $false) {
    In-Page 222 437
    Button 2
    foreach ($y in 420, 380, 300, 215) { In-Page 222 $y }
    Shot "rows-drag-$no"
    if ($no) { Send '{ESC}'; Check ((Settings) -ne 0) 'Esc only ends the dragging' }
    Button 4
    Start-Sleep -Milliseconds 400
    $line = Line 'files'
    $good = if ($no) { $line -like 'menu files -with open *' } else { $line -like 'menu files favourite -with open *' }
    Check $good "$(if ($no) { 'nothing moves' } else { 'it is moved' }): $line"
}
# To the end of the list, which the page has to scroll for.
In-Page 222 235
Button 2
In-Page 222 300; In-Page 222 480; In-Page 222 512
Start-Sleep 3
Shot 'rows-drag-scrolls'
Button 4
$line = Line 'files'
Check ($line -like 'menu files -with open * windows favourite') "the page moves along: $line"
Shot 'rows-page-end'
Close-Page
Right 'apple' 'the menu after dragging'
Is-Order @('Open', 'Copy as path', 'Properties', 'Menu of Windows', 'Add to favourites') 'in the new order'
Shot 'rows-moved'
Press 0x1B

'--- what cannot be hidden, and what still works by its key'
@(Get-Content $settings) -replace '^menu files .*', 'menu files -windows -path -properties' | Set-Content "$root\changed.txt"
Stop-App 'before the settings are changed'
Copy-Item "$root\changed.txt" $settings
Start-Sized "`"$play`""
Expect 'play' 'start with other settings'
Right 'apple' 'the menu with rows switched off'
Check (@((Names) -eq 'Menu of Windows').Count -eq 1) 'the menu of Windows is there, whatever the settings say'
Check ((Of @('Copy as path', 'Properties')) -eq '') 'the others are not'
Press 0x1B
Send 'apple'
Start-Sleep 1
Set-Clipboard 'nothing'
Send '^+c'
Until { (Get-Clipboard -Raw) -like '*apple.txt*' } 'its key still copies the path'
Send '%{ENTER}'
Sheet-Of 'apple' 'Alt+Enter still opens the properties'

'--- back'
Open-Page 0
# Backwards from the names of the pages: the last row is the button.
Send '+{TAB}'; Send '+{TAB}'
Send '{ENTER}'
Shot 'rows-page-back'
Close-Page
$line = Line 'files'
Check ($line -eq '') "nothing is written any more: $line"
Right 'apple' 'the menu as it was'
Is-Order $file 'the usual order again'
Press 0x1B

'--- Alt+Enter'
Send '{ESC}'
Point 700 500; Button 2; Button 4
Start-Sleep 1
Send '%{ENTER}'
Sheet-Of 'play' 'with nothing selected it is about the folder'
Send 'folder'
Start-Sleep 1
Send '%{ENTER}'
Sheet-Of 'folder' 'a folder that is selected'
Check ((Title) -eq 'play') 'and it is not opened'
# Back past the edge of the sidebar, whose last place is the small drive.
Send '+{TAB}'; Send '+{TAB}'; Send '{END}'
Shot 'alt-enter-sidebar'
Send '%{ENTER}'
Sheet-Of 'small (V:)' 'a place in the sidebar when the keys are there'
Send '{ESC}'
# While a name is typed it does nothing of its own.
Send 'apple'
Start-Sleep 1
Send '{F2}'
Send '%{ENTER}'
Start-Sleep 2
Check ([Native.Mouse]::FindWindowW('#32770', 'apple Properties') -eq 0) 'not while a name is typed'
Send '{ESC}'
Same $play $all 'no file has changed'
Stop-App 'after the keys'

'--- pictures'
foreach ($look in @('en', 'dark'), @('it', 'dark'), @('it', 'light')) {
    $env:FILE_EXPLORER_TEST_LANGUAGE = $look[0]
    "file-explorer settings 1`nlook grid name up first`nspace wide`ntheme $($look[1])`n" | Set-Content $settings -NoNewline
    Start-Sized "`"$play`""
    Open-Page 0
    foreach ($n in 0..3) {
        if ($n) { Send '{RIGHT}' }
        # The page about programs asks them all at first.
        Start-Sleep $(if ($n -eq 3) { 6 } else { 1 })
        Shot "rows-$($look -join '-')-$n"
    }
    Send '{HOME}'
    In-Page 400 400
    foreach ($i in 1..30) { [Native.Mouse]::mouse_event(0x800, 0, 0, -120, [UIntPtr]::Zero); Start-Sleep -Milliseconds 20 }
    Start-Sleep 1
    Shot "rows-$($look -join '-')-end"
    Close-Page
    Stop-App "after $look"
}
# Italian, as large as on a laptop.
[Native.Screen]::SetThreadDpiAwarenessContext(-4) | Out-Null
[Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
try {
    $env:FILE_EXPLORER_TEST_LANGUAGE = 'it'
    Start-Sleep 3
    Start-Sized "`"$play`""
    Open-Page 0
    Shot 'rows-it-125-files'
    Send '{RIGHT}'; Send '{RIGHT}'
    Shot 'rows-it-125-place'
    Close-Page
    Stop-App 'at 125%'
} finally {
    Remove-Item env:FILE_EXPLORER_TEST_LANGUAGE
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
}
