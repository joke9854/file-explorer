# Runs the built program against test folders, checks that each feature works, takes pictures
# and measures it. Where the program went is read from the title of its window.
$ErrorActionPreference = 'Stop'
$exe = 'target/release/file-explorer.exe'
$root = Join-Path ([IO.Path]::GetTempPath()) "file-explorer-try-$PID"
$names = "$root/names"
$version = (cargo metadata --no-deps --format-version 1 | ConvertFrom-Json).packages[0].version
$properties = (Get-Item $exe).VersionInfo
if ($properties.FileVersion -ne $version -or $properties.ProductVersion -ne $version) {
    throw "The file properties say '$($properties.FileVersion)' instead of $version"
}
"ok: version $version in the file properties"
if (-not (Select-String -Path CHANGELOG.md -SimpleMatch "## $version")) { throw "CHANGELOG.md does not mention $version" }
New-Item -ItemType Directory out, $names, "$root/big", "$root/target folder" -Force | Out-Null

1..50000 | ForEach-Object { [IO.File]::Create("$root/big/file number $_ with a fairly long name.txt").Dispose() }
foreach ($n in 'Projects 2026', 'vacanze_estate_sardegna_2025_originali', 'Folder with its own icon') {
    New-Item -ItemType Directory "$names/$n" | Out-Null
}
foreach ($n in 'Quarterly financial report - final version (revised after review) 2026.xlsx',
    'IMG_20261222_184530_HDR_portrait_edited_copy_final_final.jpg', 'short.txt', 'invoice.pdf',
    'Meeting notes about the kitchen renovation.docx', "Citt$([char]0xE0) pi$([char]0xF9) bella.txt",
    'photo2.png', 'photo10.png', "$([char]0x65E5)$([char]0x672C)$([char]0x8A9E).txt",
    "party $([char]::ConvertFromUtf32(0x1F389)).png") {
    [IO.File]::WriteAllBytes("$names/$n", [byte[]]::new((Get-Random -Maximum 3000000)))
}
Copy-Item "$env:SystemRoot/regedit.exe" "$names/program.exe"
# Marked as being somewhere else, so it must show the plain icon of programs.
Copy-Item "$env:SystemRoot/regedit.exe" "$names/online only.exe"
[IO.File]::SetAttributes("$names/online only.exe", 'Offline')
$special = "$names/Folder with its own icon"
"[.ShellClassInfo]`r`nIconResource=%SystemRoot%\system32\shell32.dll,43" | Set-Content "$special/desktop.ini"
(Get-Item $special).Attributes += 'ReadOnly'
$shell = New-Object -ComObject WScript.Shell
$link = $shell.CreateShortcut((Join-Path $names 'go there.lnk'))
$link.TargetPath = (Get-Item "$root/target folder").FullName
$link.Save()
(Get-Item "$names/Projects 2026").LastWriteTime = '2001-02-03 04:05'
function Snapshot { Get-ChildItem $names -Recurse -Force | ForEach-Object { "$($_.FullName) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } }
$before = Snapshot

Add-Type -AssemblyName System.Drawing, System.Windows.Forms
Add-Type -Namespace Native -Name Mouse -MemberDefinition '
[DllImport("user32.dll")] public static extern bool SetCursorPos(int x, int y);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);' -ReferencedAssemblies System.Drawing.Primitives, System.Drawing

function Send($keys) { [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 400 }
function Point($x, $y) {
    $p = [Drawing.Point]::new($x, $y)
    [Native.Mouse]::ClientToScreen($app.MainWindowHandle, [ref]$p) | Out-Null
    [Native.Mouse]::SetCursorPos($p.X, $p.Y) | Out-Null
    Start-Sleep -Milliseconds 50
}
function Button($flag) { [Native.Mouse]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero) }
function Click($x, $y) { Point $x $y; Button 2; Button 4; Start-Sleep -Milliseconds 400 }
function MiddleClick($x, $y) { Point $x $y; Button 0x20; Button 0x40; Start-Sleep -Milliseconds 400 }
function Drag($x, $y, $to) { Point $x $y; Button 2; foreach ($p in $to) { Point $p[0] $p[1] }; Button 4; Start-Sleep -Milliseconds 400 }
# The third and fourth number are the right and lower edge.
function Place { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetWindowRect($app.MainWindowHandle, [ref]$r) | Out-Null; "$($r.X) $($r.Y) $($r.Width) $($r.Height)" }
function Width { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetClientRect($app.MainWindowHandle, [ref]$r) | Out-Null; $r.Width }
function Check($good, $what) {
    if (-not $good) { Shot 'failed'; throw "Wrong: $what" }
    "ok: $what"
}
function Shot($name) {
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$PWD/out/$name.png")
}
function Expect($title, $what) {
    foreach ($i in 1..30) {
        $app.Refresh()
        if ($app.HasExited) { throw "It closed by itself during: $what" }
        if ($app.MainWindowTitle -eq $title) { "ok: $what"; return }
        Start-Sleep -Milliseconds 100
    }
    Shot 'failed'
    throw "$what`: expected to be in '$title' but it is in '$($app.MainWindowTitle)'"
}

$app = Start-Process $exe "`"$names`"" -PassThru
Start-Sleep 4
Expect 'names' 'start'
Send '^i'
Send 'quart'
Start-Sleep 1
Shot 'grid'

# Live updates: a folder made by someone else can be found and opened.
New-Item -ItemType Directory "$names/zz fresh arrival" | Out-Null
Start-Sleep -Milliseconds 800
Send 'zz fr'
Send '{ENTER}'
Expect 'zz fresh arrival' 'live update'
# Showing a folder must not keep others from deleting it.
Remove-Item "$names/zz fresh arrival"
if (Test-Path "$names/zz fresh arrival") { throw 'The open folder could not be deleted' }
Start-Sleep -Milliseconds 800
Shot 'deleted'
Send '{BACKSPACE}'
Expect 'names' 'up'

# Sorting, in the grid and in the list.
Send '%2'
Send '%2'
Send '{HOME}'
Send '{ENTER}'
Expect 'Projects 2026' 'oldest first'
Send '{BACKSPACE}'
Expect 'names' 'up again'
Send '^g'
Send '%2'
Send '{END}'
Send '%4'
Send 'quart'
Start-Sleep 1
Shot 'list'
Send '%3'
Send '{ESC}'
# Small steps, as a touchpad sends them.
Point 400 300
foreach ($i in 1..4) { [Native.Mouse]::mouse_event(0x800, 0, 0, -30, [UIntPtr]::Zero); Start-Sleep -Milliseconds 20 }
Start-Sleep 1
Shot 'list-by-type'
Send '%1'

# In the list a long name is cut; resting the mouse on it shows all of it.
Send '^i'
Send '{HOME}'
Point 300 270
Point 301 271
Start-Sleep 1
Shot 'tooltip'
# Dragging the line after the title "Name" moves "Date modified" to where "Name" was.
Drag 401 97 @((390, 97), (360, 97), (330, 97))
Shot 'narrow-column'
Click 350 97
Send '%2'
Send '{HOME}'
Send '{ENTER}'
Expect 'Projects 2026' 'a column was made narrower'
Send '{BACKSPACE}'
Expect 'names' 'up from the narrow list'
Send '%1'
Point 330 97
foreach ($i in 1..2) { Button 2; Button 4 }
Start-Sleep -Milliseconds 400
Shot 'fitted-column'
Send '^i'

Send 'go th'
Send '{ENTER}'
Expect 'target folder' 'shortcut to a folder'

# The path bar, by keyboard and mouse. Pasting avoids characters that SendKeys treats specially.
Set-Clipboard "`"$(Join-Path $root 'names')`""
Send '^l'
Send '^v'
Send '{ENTER}'
Expect 'names' 'pasted path'
Send '^l'
Send 'C:\does not exist'
Send '{ENTER}'
Shot 'wrong-path'
Send '{ESC}'
Send '^l'
Send '{%}SystemRoot{%}/System32/drivers/etc/hosts'
Send '{ENTER}'
Expect 'etc' 'path to a file, with a variable'
Click 160 60
Expect 'This PC' 'click on a part of the path'
Send '^g'
Start-Sleep 1
Shot 'drives'
Click 60 135
Expect 'Desktop' 'click in the sidebar'
Send '%{LEFT}'
Expect 'This PC' 'back'

# A drive that is taken away while it is open. Everything about it is forgotten, so back leads to
# the folder before it.
subst X: (Get-Item "$root/target folder").FullName
if ($LASTEXITCODE) { throw 'The extra drive could not be made' }
New-Item -ItemType Directory "$root/target folder/inside" | Out-Null
Send '^l'
Send 'X:\inside'
Send '{ENTER}'
Expect 'inside' 'folder on an extra drive'
subst X: /D
Expect 'This PC' 'the drive of the open folder is gone'
Start-Sleep 1
Shot 'drive-gone'
Send '%{LEFT}'
Expect 'etc' 'back does not lead to the drive that is gone'

# Tabs, by keyboard and mouse. They are 200 wide and start at 8.
Send '^l'
Send '^v'
Send '{ENTER}'
Expect 'names' 'ready for tabs'
Send 'projects'
Send '^t'
Expect (Split-Path $env:USERPROFILE -Leaf) 'new tab'
Send '^+{TAB}'
Expect 'names' 'previous tab'
Send '{ENTER}'
Expect 'Projects 2026' 'the tab still has its selection'
Send '%{LEFT}'
Expect 'names' 'and its history'
Send '{HOME}'
Start-Sleep -Milliseconds 800
MiddleClick 280 200
Expect 'names' 'a middle click opens a tab without leaving this one'
Click 300 24
Expect 'Folder with its own icon' 'the tab made by a middle click'
Click 60 24
Expect 'names' 'click on a tab'
Point 60 24
Button 2
foreach ($x in 80, 120, 200, 260) { Point $x 24 }
Start-Sleep -Milliseconds 300
Shot 'tab-dragged'
Button 4
Start-Sleep -Milliseconds 300
Send '^1'
Expect 'Folder with its own icon' 'the dragged tab is the second now'
MiddleClick 60 24
Expect 'names' 'a middle click closes a tab'
Send '^+t'
Expect 'Folder with its own icon' 'and it can be opened again'
Click 192 24
Expect 'names' 'the cross closes a tab'
Click 430 24
Expect (Split-Path $env:USERPROFILE -Leaf) 'the button for a new tab'
Send '^w'
foreach ($i in 1..18) { Send '^t' }
Shot 'many-tabs'
foreach ($i in 1..18) { Send '^w' }
Send '^1'
Expect 'names' 'back at the first tab'

# The title bar is ours, but it must behave like that of other windows.
$place = Place
Drag 700 20 @((710, 30), (730, 50), (740, 60))
Check ($place -ne (Place)) 'the window can be moved by its title bar'
$right = Width
Point ($right - 69) 18
Start-Sleep 2
Shot 'snap-menu'
Click ($right - 69) 18
Start-Sleep 1
Check ([Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'the button maximises'
Shot 'maximised'
$right = Width
# The very top of the screen belongs to the tabs.
Click 300 0
Expect (Split-Path $env:USERPROFILE -Leaf) 'tab at the edge of the screen'
Point 700 18
foreach ($i in 1..2) { Button 2; Button 4 }
Start-Sleep 1
Check (-not [Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'a double click makes it smaller again'
Point 700 18
Button 8
Button 0x10
Start-Sleep 1
Shot 'window-menu'
Send '{ESC}'
$right = Width
Click ($right - 115) 18
Start-Sleep 1
Check ([Native.Mouse]::IsIconic($app.MainWindowHandle)) 'the button minimises'
[Native.Mouse]::ShowWindow($app.MainWindowHandle, 9) | Out-Null
[Native.Mouse]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
Start-Sleep 1
$place = Place
$corner = $place.Split(' ')
Drag 500 1 @((500, 10), (500, 30), (500, 41))
Check ((Place).Split(' ')[3] -eq $corner[3] -and (Place).Split(' ')[1] -gt $corner[1]) 'the top edge changes the height'

Click ($right - 23) 18
if (-not $app.WaitForExit(5000)) { $app.Kill(); throw 'It did not close' }
if ($app.ExitCode -ne 0) { throw "It ended with code $($app.ExitCode)" }
if (Compare-Object $before (Snapshot)) { throw 'Something in the test folder was changed' }
'ok: nothing was changed'

function Bench($name, $folder, $options) {
    $p = Start-Process $exe "--bench `"$PWD/out/$name.txt`" $options `"$folder`"" -PassThru
    if (-not $p.WaitForExit(60000)) { $p.Kill(); throw "Measuring $name did not finish" }
    $report = Get-Content "out/$name.txt" -Raw
    $report
    "::notice title=Measured on a GitHub machine without a graphics card, $name::$($report.Trim() -replace "`r?`n", '%0A')"
}
Bench 'bench' "$root/big" '' | Tee-Object -Variable report
if ("$report" -notmatch 'items: 50000') { throw "Wrong number of items: $report" }
Bench 'bench-no-icons' "$root/big" '--no-icons'
# Hundreds of programs, each with an icon of its own.
Bench 'bench-programs' "$env:SystemRoot/System32" ''
Remove-Item $root -Recurse -Force
