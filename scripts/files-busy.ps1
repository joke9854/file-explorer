# Who keeps a folder busy: that we do not, that the program names who does, and that it only asks them to close. Hiding files is here as well.
# Loaded by files.ps1, which makes and removes the folder.
. "$PSScriptRoot/files-shared.ps1"
. "$PSScriptRoot/files-look.ps1"
Add-Type -Path "$PSScriptRoot/busy.cs"
$play = "$root\play"
$ours = "$root\ours"
New-Item -ItemType Directory "$play\folder\inside", $ours, "$root\settings" | Out-Null
foreach ($n in 'apple', 'banana') { "text of $n" | Set-Content "$play\$n.txt" }
$picture = [Drawing.Bitmap]::new(600, 400)
$picture.Save("$play\zebra.png", [Drawing.Imaging.ImageFormat]::Png)
$picture.Dispose()
# Long enough to compress that it can be looked at meanwhile.
$large = [byte[]]::new(150MB); [Random]::new(1).NextBytes($large)
[IO.File]::WriteAllBytes("$play\folder\inside\large.bin", $large)
$large = $null

function Ours { @(Get-CimInstance Win32_Process -Filter "Name = 'comet.exe'") }
# The program must not stay in the folder from which it was started.
function Is-Free($what) {
    $stay = @([Busy]::Working($ours) | Where-Object { $_ -match 'comet' })
    Check ($stay.Count -eq 0) "${what}: no process of ours stays in the folder it was started from $stay"
    $can = try { Rename-Item $ours 'ours 2'; Rename-Item "$root\ours 2" 'ours'; $true } catch { "    $_" | Out-Host; $false }
    Check $can "${what}: it can be renamed"
}
function Menu-Of($name) {
    In $play
    Start-Sleep 1
    Send $name
    Start-Sleep -Milliseconds 700
    Send '+{F10}'
    Opens "the menu of $name"
}
$marks = [IO.FileAttributes]
function Is-Hidden($name) { ([IO.File]::GetAttributes("$play\$name") -band $marks::Hidden) -ne 0 }

'--- where our processes stay'
"file-explorer settings 1`npreview open`nspace wide`n" | Set-Content "$root\settings\settings.txt" -NoNewline
$exe = (Get-Item $exe).FullName
# Also paths that are not whole are meant from that folder.
$app = Start-Process $exe '--settings ..\settings\settings.txt ..\play' -WorkingDirectory $ours -PassThru
foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
$windows[$app.Id] = $app.MainWindowHandle
[Native.Mouse]::MoveWindow((Window), 4, 4, 1000, 700, $true) | Out-Null
Start-Sleep 1
Expect 'play' 'a path that is not whole still opens'
$all = Look $play
Is-Free 'a window'
$wait = Start-Process $exe '--wait --settings ..\settings\waiting.txt' -WorkingDirectory $ours -PassThru
Send 'zebra'
Start-Sleep 3
Menu-Of 'zebra'
$kinds = Ours | ForEach-Object { $_.CommandLine }
$kinds | ForEach-Object { "    $_" }
Check (@($kinds).Count -ge 4) 'the one beside the clock, the one for the menu and one for the preview or thumbnails run too'
Is-Free 'all of them'
Shot 'busy-menu'
Press 0x1B
Menu-Of 'folder'
Choose 'Compress to'
Choose 'ZIP file'
Until { @(Ours | Where-Object CommandLine -Like '*--archiver*').Count -gt 0 } 'an archive is made'
Is-Free 'meanwhile'
Until { Test-Path "$play\folder.zip" } 'the archive is there' 60
Start-Sleep 1
Send '^z'
# Comparing reads all files, and a file that is being read cannot be deleted.
Until { -not (Test-Path "$play\folder.zip") } 'undoing takes the archive away'
Same $play $all 'undone'
Check (Test-Path "$root\settings\settings.txt") 'the settings are where they were meant to be'
if (-not $wait.HasExited) { Stop-Process -Id $wait.Id -Force }
Stop-App 'after looking at our processes'

'--- who is using it'
# A program with a window, in a folder. It asks something the first time it is to close, as others do about work that is not saved.
$holder = "$root\holder.ps1"
@'
param($said)
Add-Type -AssemblyName System.Windows.Forms
$form = [Windows.Forms.Form]@{ Text = 'Holder'; Left = 1010; Top = 20; Width = 200; Height = 200; StartPosition = 'Manual' }
$form.Add_FormClosing({ param($s, $e) Add-Content $said 'asked'; if (@(Get-Content $said).Count -lt 2) { $e.Cancel = $true } })
[Windows.Forms.Application]::Run($form)
'@ | Set-Content $holder
function Hold($said) {
    $pwsh = (Get-Process -Id $PID).Path
    $script:form = Start-Process $pwsh "-NoProfile -WindowStyle Hidden -File `"$holder`" `"$said`"" -WorkingDirectory "$play\folder\inside" -PassThru
    Until { [Native.Mouse]::FindWindowW([NullString]::Value, 'Holder') -ne 0 } 'another program is in the folder' 30
    Start-Sleep 1
    [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
    Start-Sleep -Milliseconds 500
    Check ([Native.Mouse]::GetForegroundWindow() -eq (Window)) 'our window is in front'
}
function Asked-Times($said) { @(Get-Content $said -ErrorAction Ignore).Count }
Start-Sized "`"$play`""
Expect 'play' 'start'
# Another window that only shows the folder is in nobody's way. The list must name only the other program.
$second = Start-Process $exe "--settings `"$root\settings\second.txt`" `"$play\folder`"" -PassThru
foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $second.Refresh(); if ($second.MainWindowHandle -ne 0) { break } }
Check ($second.MainWindowHandle -ne 0) 'a second window of ours shows the folder'
Start-Sleep 2
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Menu-Of 'folder'
Choose 'Who is using it?'
Start-Sleep 2
Shot 'busy-list-comet'
Send '{ESC}'
Hold "$root\said 1.txt"
Menu-Of 'folder'
$names = Names
Check ($names -contains 'Who is using it?' -and $names -contains 'Hide' -and $names -notcontains 'Show again') "the menu has the rows: $($names -join ' | ')"
Shot 'busy-menu-row'
Choose 'Who is using it?'
Start-Sleep 2
Shot 'busy-list'
if (-not $second.HasExited) { Stop-Process -Id $second.Id -Force }
# "OK" is chosen at first. Before it are the two buttons of the only program.
Send '+{TAB}'
Send '{ENTER}'
Until { (Asked-Times "$root\said 1.txt") -eq 1 } '"Close" asks it'
Start-Sleep 2
Check (-not $form.HasExited) 'and does not end it'
Shot 'busy-list-asked'
Send '+{TAB}'
Send '+{TAB}'
Send '{ENTER}'
Until { [Native.Mouse]::GetForegroundWindow() -eq [Native.Mouse]::FindWindowW([NullString]::Value, 'Holder') } '"Go to its window" goes there'
Shot 'busy-gone-there'
[Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
Start-Sleep 1

'--- something fails because of it'
$now = Look $play
In $play
Send 'folder'
Send '{DEL}'
Asked 'Windows says that the folder is in use'
Shot 'busy-windows-says'
Send '{ESC}'
Start-Sleep 2
Shot 'busy-message'
Same $play $now 'nothing was deleted'
Click ((Width) - 75) ((Height) - 65)
Start-Sleep 2
Shot 'busy-list-from-message'
Send '+{TAB}'
Send '{ENTER}'
Until { $form.HasExited } 'the button of the message leads to the same list, and the program closes when it wants to'
Start-Sleep 3
Shot 'busy-list-nobody'
Send '{ENTER}'
Start-Sleep 1
In $play
Send 'folder'
Send '{DEL}'
Until { -not (Test-Path "$play\folder") } 'now it can be deleted'
Start-Sleep 1
Send '^z'
Same $play $now 'and is back'
# Someone who holds something and has no window.
$use = [IO.File]::Open("$play\banana.txt", 'Open', 'Read', 'None')
Menu-Of 'banana'
Choose 'Who is using it?'
Start-Sleep 2
Shot 'busy-list-file'
Send '{ESC}'
$use.Close()
Start-Sleep 1

'--- hiding'
$before = [IO.File]::GetAttributes("$play\apple.txt")
Menu-Of 'apple'
Choose 'Hide'
Until { Is-Hidden 'apple.txt' } 'it is hidden'
Start-Sleep 1
Shot 'hidden'
Click ((Width) - 50) ((Height) - 65)
Until { -not (Is-Hidden 'apple.txt') } 'the button of the message shows it again'
Check ([IO.File]::GetAttributes("$play\apple.txt") -eq $before) 'and its marks are as before'
Start-Sleep 1
Menu-Of 'folder'
Choose 'Hide'
Asked 'a folder that is not empty: what about its contents?'
Shot 'hide-question'
Send '{ESC}'
Start-Sleep 1
Check (-not (Is-Hidden 'folder')) 'Esc hides nothing'
Menu-Of 'folder'
Choose 'Hide'
Asked 'it asks again'
Send '{ENTER}'
Until { Is-Hidden 'folder' } 'Enter: only the folder is hidden'
Check (-not (Is-Hidden 'folder\inside') -and -not (Is-Hidden 'folder\inside\large.bin')) 'and nothing in it'
Start-Sleep 1
# It is no longer in the list: typing its name selects nothing else, and Delete has nothing to do.
In $play
Send 'folder'
Send '{DEL}'
Start-Sleep 1
Check ((Look $play) -eq $now) 'what is no longer shown cannot be deleted'
Send '^h'
Start-Sleep 1
Send '^a'
Send '+{F10}'
Opens 'the menu of all'
$names = Names
Check ($names -contains 'Hide 3 items' -and $names -contains 'Show 1 item again') "hidden and not hidden ones have both rows: $($names -join ' | ')"
Shot 'hidden-and-not'
Choose 'Show 1 item again'
Until { -not (Is-Hidden 'folder') } 'it is no longer hidden'
Check (-not (Is-Hidden 'apple.txt')) 'the others stay as they were'
Start-Sleep 1
Send '^z'
Until { Is-Hidden 'folder' } 'Ctrl+Z hides it again'
Start-Sleep 1
Send '^z'
Until { -not (Is-Hidden 'folder') } 'and the one before shows it'
Same $play $now 'nothing else has changed'

'--- everything inside'
New-Item -ItemType Directory "$play\many" | Out-Null
foreach ($i in 1..20000) { [IO.File]::Create("$play\many\$i.txt").Dispose() }
Start-Sleep 2
function So-Many { @([IO.Directory]::EnumerateFiles("$play\many") | Where-Object { ([IO.File]::GetAttributes($_) -band $marks::Hidden) -ne 0 }).Count }
Menu-Of 'many'
Choose 'Hide'
Asked 'it asks about a large folder'
$clock = [Diagnostics.Stopwatch]::StartNew()
Send '{RIGHT}{ENTER}'
Start-Sleep -Milliseconds 600
Shot 'hide-many'
Until { (So-Many) -eq 20000 } 'everything inside is hidden' 60
"::notice title=Hiding 20,000 files::$([Math]::Round($clock.Elapsed.TotalSeconds, 1)) s at most, and the window took $([int]((Get-Process -Id $app.Id).PrivateMemorySize64 / 1MB)) MB afterwards"
Start-Sleep 2
Shot 'hide-many-done'
Send '^z'
Until { (So-Many) -eq 0 -and -not (Is-Hidden 'many') } 'Ctrl+Z shows all of it again' 60
Start-Sleep 2
Menu-Of 'many'
Choose 'Hide'
Asked 'once more, to stop it'
Send '{RIGHT}{ENTER}'
Start-Sleep -Milliseconds 700
Send '{ESC}'
Start-Sleep 3
$so = So-Many
Shot 'hide-stopped'
"    $so of 20000 were hidden when it stopped"
Check ($so -lt 20000) 'Esc stops it halfway'
Send '^z'
Until { (So-Many) -eq 0 -and -not (Is-Hidden 'many') } 'and Ctrl+Z takes back those that were done' 60
Stop-App 'after hiding'
