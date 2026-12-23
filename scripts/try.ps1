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
New-Item -ItemType Directory out, $names, "$root/big", "$root/target folder", "$root/second" -Force | Out-Null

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
[DllImport("user32.dll")] public static extern void keybd_event(byte key, byte scan, uint flags, UIntPtr extra);
[DllImport("user32.dll")] public static extern void mouse_event(uint flags, int x, int y, int data, UIntPtr extra);
[DllImport("user32.dll")] public static extern bool MoveWindow(IntPtr window, int x, int y, int w, int h, bool draw);
[DllImport("user32.dll")] public static extern bool IsZoomed(IntPtr window);
[DllImport("user32.dll")] public static extern bool IsIconic(IntPtr window);
[DllImport("user32.dll")] public static extern bool ShowWindow(IntPtr window, int how);
[DllImport("user32.dll")] public static extern bool SetForegroundWindow(IntPtr window);
[DllImport("user32.dll")] public static extern bool GetWindowRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr window, out System.Drawing.Rectangle edges);
[DllImport("user32.dll")] public static extern bool ClientToScreen(IntPtr window, ref System.Drawing.Point point);' -ReferencedAssemblies System.Drawing.Primitives, System.Drawing

# PROBE
Add-Type -ReferencedAssemblies System.Drawing.Common, System.Drawing.Primitives, System.Private.Windows.Core, System.Private.Windows.GdiPlus -IgnoreWarnings -WarningAction Ignore -TypeDefinition '
using System; using System.Drawing; using System.Drawing.Imaging;
public static class Scenes {
  public static void Page(string file, ImageFormat f, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format24bppRgb); var g = Graphics.FromImage(b);
    g.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAlias;
    g.Clear(Color.White); g.FillRectangle(Brushes.MidnightBlue, 0, 0, w, h / 14); g.FillRectangle(Brushes.WhiteSmoke, 0, h / 14, w / 5, h);
    float u = h / 1080f;
    using (var big = new Font("Segoe UI", 44 * u, GraphicsUnit.Pixel)) using (var mid = new Font("Segoe UI", 28 * u, GraphicsUnit.Pixel)) using (var small = new Font("Segoe UI", 16 * u, GraphicsUnit.Pixel)) {
      g.DrawString("Quarterly report 2026", big, Brushes.White, 30 * u, 10 * u);
      for (int i = 0; i < 14; i++) g.DrawString("Menu item " + i, mid, Brushes.Black, 30 * u, (110 + i * 64) * u);
      g.DrawString("The kitchen renovation", big, Brushes.Black, w / 5f + 40 * u, 100 * u);
      for (int i = 0; i < 24; i++) g.DrawString("Line " + i + " of the story about the sea and the wind, with small words", i < 10 ? mid : small, i % 5 == 4 ? Brushes.Firebrick : Brushes.Black, w / 5f + 40 * u, (170 + (i < 10 ? i * 40 : 400 + (i - 10) * 26)) * u);
    }
    for (int i = 0; i < 40; i++) g.DrawLine(new Pen(Color.Black, 1 + 2 * u), w * 0.7f + i * w * 0.007f, h * 0.15f, w * 0.7f + i * w * 0.007f, h * 0.35f);
    for (int i = 0; i < 16; i++) g.DrawLine(new Pen(Color.Teal, 3 * u), w * 0.7f, h * 0.9f, w * 0.7f + i * w * 0.018f, h * 0.45f);
    g.DrawEllipse(new Pen(Color.OrangeRed, 5 * u), w * 0.75f, h * 0.55f, h * 0.3f, h * 0.3f);
    b.Save(file, f); b.Dispose();
  }
  // Something like a landscape: sky, hills with rough edges, and grass.
  public static void Nature(string file, ImageFormat f, int w, int h) {
    var b = new Bitmap(w, h, PixelFormat.Format24bppRgb); var d = b.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.WriteOnly, b.PixelFormat);
    var row = new byte[d.Stride]; var hill = new double[4, w]; var r = new Random(5);
    for (int k = 0; k < 4; k++) for (int o = 1; o < 400; o = o * 3 / 2 + 1) { double p = r.NextDouble() * 6, a = 0.12 / o; for (int x = 0; x < w; x++) hill[k, x] += a * Math.Sin(p + x * 6.283 * o / w); }
    var n = new double[256, 256]; for (int i = 0; i < 65536; i++) n[i / 256, i % 256] = r.NextDouble();
    for (int y = 0; y < h; y++) { for (int x = 0; x < w; x++) {
      double t = (double)y / h, R = 110 + 110 * t, G = 160 + 60 * t, B = 230;
      for (int k = 0; k < 4; k++) if (t > 0.35 + 0.15 * k + hill[k, x]) { double v = 0; for (int s = 1; s < 200; s *= 3) v += n[(y / s) & 255, (x * 3 / (s * 2)) & 255]; v = 0.5 + v / 5; R = (90 - 12 * k) * v * 1.2; G = (120 + 8 * k) * v; B = (110 - 26 * k) * v; }
      row[x * 3] = (byte)Math.Min(255, B); row[x * 3 + 1] = (byte)Math.Min(255, G); row[x * 3 + 2] = (byte)Math.Min(255, R); }
      System.Runtime.InteropServices.Marshal.Copy(row, 0, d.Scan0 + y * d.Stride, d.Stride); }
    b.UnlockBits(d); b.Save(file, f); b.Dispose();
  }
}'
New-Item -ItemType Directory "$root/probe" | Out-Null
$jpg = [Drawing.Imaging.ImageFormat]::Jpeg
[Scenes]::Page("$root/page.png", [Drawing.Imaging.ImageFormat]::Png, 1920, 1080)
[Scenes]::Page("$root/page.jpg", $jpg, 4000, 3000)
[Scenes]::Nature("$root/nature.jpg", $jpg, 4000, 3000)
[Scenes]::Page("$root/little.png", [Drawing.Imaging.ImageFormat]::Png, 200, 150)
foreach ($n in 48, 60, 72, 90, 96, 120, 160, 180, 192, 256, 320, 512, 768, 1024) {
    foreach ($f in 'page.png', 'page.jpg', 'nature.jpg', 'little.png') { Copy-Item "$root/$f" "$root/probe/$n $f" }
}
Copy-Item "$root/page.png", "$root/page.jpg", "$root/nature.jpg" out
$p = Start-Process $exe "--probe `"$root/probe`" `"$PWD/out`"" -PassThru
if (-not $p.WaitForExit(300000)) { $p.Kill(); throw 'hangs' }
Get-Content out/probe.txt
throw 'probe done'
# Should a step hang, this tells whether the program or this script is to blame, and ends it.
$pulse = [hashtable]::Synchronized(@{ at = [DateTime]::UtcNow; step = 'start'; out = "$PWD/out" })
Start-ThreadJob -StreamingHost $Host -ArgumentList $pulse {
    param($pulse)
    while (([DateTime]::UtcNow - $pulse.at).TotalSeconds -lt 90) { Start-Sleep 1 }
    Write-Host "Wrong: hung after '$($pulse.step)'"
    foreach ($p in Get-Process file-explorer -ErrorAction Ignore) {
        $threads = $p.Threads | ForEach-Object { "$($_.Id):$($_.ThreadState)/$(if ($_.ThreadState -eq 'Wait') { $_.WaitReason })/$([int]$_.TotalProcessorTime.TotalMilliseconds)ms" }
        Write-Host "Wrong: program answers: $($p.Responding), used $([int]$p.TotalProcessorTime.TotalMilliseconds) ms, threads $($threads -join ' ')"
    }
    $screen = [Windows.Forms.Screen]::PrimaryScreen.Bounds
    $picture = [Drawing.Bitmap]::new($screen.Width, $screen.Height)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(0, 0, 0, 0, $picture.Size)
    $picture.Save("$($pulse.out)/hung.png")
    [Environment]::Exit(1)
} | Out-Null
function Send($keys) { $pulse.at = [DateTime]::UtcNow; $pulse.step = $keys; [Windows.Forms.SendKeys]::SendWait($keys); Start-Sleep -Milliseconds 400 }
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
function Height { $r = [Drawing.Rectangle]::Empty; [Native.Mouse]::GetClientRect($app.MainWindowHandle, [ref]$r) | Out-Null; $r.Height }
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
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    foreach ($i in 1..30) {
        $app.Refresh()
        if ($app.HasExited) { throw "It closed by itself during: $what" }
        if ($app.MainWindowTitle -eq $title) { "ok: $what"; return }
        Start-Sleep -Milliseconds 100
    }
    Shot 'failed'
    throw "$what`: expected to be in '$title' but it is in '$($app.MainWindowTitle)'"
}

$settings = "$root/settings/settings.txt"
$usual = Test-Path "$env:LOCALAPPDATA/file-explorer"
function Start-App($more) {
    $script:app = Start-Process $exe "--settings `"$settings`" $more" -PassThru
    foreach ($i in 1..50) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    Start-Sleep 1
}
function Stop-App($what) {
    $app.CloseMainWindow() | Out-Null
    if (-not $app.WaitForExit(5000)) { $app.Kill(); throw "It did not close: $what" }
    if ($app.ExitCode -ne 0) { throw "It ended with code $($app.ExitCode): $what" }
}
function GoTo($path, $title) {
    Set-Clipboard $path
    Send '^l'
    Send '^v'
    Send '{ENTER}'
    Expect $title "go to $title"
}
Start-App "`"$names`""
Start-Sleep 3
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
Click 60 165
Expect 'Desktop' 'click in the sidebar'
Send '%{LEFT}'
Expect 'This PC' 'back'

# The Home page.
Click 60 105
Expect 'Home' 'Home in the sidebar'
Start-Sleep 1
Shot 'home'
Send '^g'
Start-Sleep 1
Shot 'home-list'
Send '^g'
Send 'docu'
Send '{ENTER}'
Expect 'Documents' 'a folder on the Home page, by typing its name'
Send '%{LEFT}'
Expect 'Home' 'back to Home'
Send '{END}'
Send '{ENTER}'
Expect 'Videos' 'Home ends with the usual folders'
Send '%{HOME}'
Expect 'Home' 'to a narrow Home page'
$wide = $(Place) -split ' '
[Native.Mouse]::MoveWindow($app.MainWindowHandle, $wide[0], $wide[1], 520, 560, $true) | Out-Null
Start-Sleep 1
Shot 'home-narrow'
Send '{END}'
Send '{ENTER}'
Expect 'This PC' 'without the sidebar Home leads to This PC'
$right, $bottom = ([int]$wide[2] - [int]$wide[0]), ([int]$wide[3] - [int]$wide[1])
[Native.Mouse]::MoveWindow($app.MainWindowHandle, $wide[0], $wide[1], $right, $bottom, $true) | Out-Null
Send '%{HOME}'
Expect 'Home' 'the key for Home'
Send '^l'
Send 'this pc'
Send '{ENTER}'
Expect 'This PC' 'a typed name'
Send '^l'
Send 'home'
Send '{ENTER}'
Expect 'Home' 'and that of Home'
Send '%{LEFT}'
Expect 'This PC' 'back again'
Send '^l'
Send '{%}SystemRoot{%}/System32/drivers/etc'
Send '{ENTER}'
Expect 'etc' 'on to a folder'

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
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
GoTo "$root\names" 'names'
Send 'projects'
Send '^t'
Expect 'Home' 'new tab'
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
Expect 'Home' 'the button for a new tab'
Send '^w'
foreach ($i in 1..18) { Send '^t' }
Shot 'many-tabs'
foreach ($i in 1..18) { Send '^w' }
Send '^1'
Expect 'names' 'back at the first tab'

# Two panes. At this size the line between them is near 592.
Send '^p'
GoTo "$root\second" 'second'
Send '{F6}'
Expect 'names' 'F6 goes to the other pane'
Click 800 500
Expect 'second' 'a click goes to the other pane'
Send '^g'
New-Item -ItemType Directory "$names/zz left", "$root/second/zz right" | Out-Null
Start-Sleep -Milliseconds 900
Send 'zz r'
Send '{ENTER}'
Expect 'zz right' 'live update in the right pane'
Send '{BACKSPACE}'
Send '{TAB}'
Expect 'names' 'Tab goes to the other pane'
Send 'zz l'
Send '{ENTER}'
Expect 'zz left' 'live update in the left pane'
Send '{BACKSPACE}'
Expect 'names' 'up in the left pane'
Remove-Item "$names/zz left", "$root/second/zz right"
Send 'quart'
Start-Sleep 1
Shot 'two-panes'
Drag 592 400 @((560, 400), (500, 400), (450, 400))
Shot 'two-panes-dragged'
Click 520 400
Expect 'second' 'the line between the panes has moved'
Send '^p'
Expect 'second' 'the active pane stays'
Send '^p'
Expect 'names' 'the other pane comes back where it was'

# A drive that is taken away while both panes and a tab in the background are on it.
subst X: (Get-Item "$root/target folder").FullName
Send '^t'
GoTo 'X:\inside' 'inside'
Send '^1'
Expect 'names' 'the first tab'
GoTo 'X:\inside' 'inside'
Send '{F6}'
GoTo 'X:\' 'X:'
subst X: /D
Expect 'This PC' 'the drive is gone in one pane'
Send '{F6}'
Expect 'This PC' 'and in the other'
Start-Sleep 1
Shot 'drive-gone-twice'
Send '^9'
Expect 'This PC' 'a tab from the background whose drive is gone'
Send '^w'
Send '^1'
GoTo "$root\names" 'names'
Send '{F6}'
GoTo "$root\second" 'second'

# The title bar is ours, but it must behave like that of other windows.
$place = Place
Drag 700 20 @((710, 30), (730, 50), (740, 60))
Check ($place -ne (Place)) 'the window can be moved by its title bar'
$right = Width
Point ($right - 69) 18
Start-Sleep 1
# These machines show no menu of layouts, not even for Notepad, so that is only seen on a real PC.
Shot 'maximise-button'
Click ($right - 69) 18
Start-Sleep 1
Check ([Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'the button maximises'
Shot 'maximised'
$right = Width
# The very top of the screen belongs to the tabs.
Click 300 0
Expect 'Home' 'tab at the edge of the screen'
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

Send '^1'
Expect 'second' 'the tab with two panes'
$place = Place
Click ($right - 23) 18
if (-not $app.WaitForExit(5000)) { $app.Kill(); throw 'It did not close' }
if ($app.ExitCode -ne 0) { throw "It ended with code $($app.ExitCode)" }

# Normally it starts with the Home page, but with the window and the view of the last time.
# Resting on a button would bring up Windows' own little text, which counts as a window.
[Native.Mouse]::SetCursorPos(500, 500) | Out-Null
$tabs = Get-Content $settings -Raw
$tabs
Check ($tabs -match '(?m)^start home$' -and $tabs -match '(?m)^place Documents\t') 'the usual start and the usual folders are written down'
Start-App ''
Expect 'Home' 'a normal start'
Check ((Place) -eq $place) "the window of the last time at $place"
Shot 'normal-start'
Stop-App 'after a normal start'
$now = Get-Content $settings
Check (@($now -match '^tab ').Count -eq 1 -and @($now -match '^pane list .*<home>$').Count -eq 1) 'one tab, with the view of the last pane'

# A file of version 0.3.0 says nothing about how to start. Then the choice is made on the page.
$tabs -replace '(?m)^(start|place) .*\n', '' | Set-Content $settings -NoNewline
Check (-not (Select-String -Path $settings -Pattern '^(start|place) ')) 'a file as version 0.3.0 wrote it'
Start-App ''
Expect 'Home' 'the old file means a normal start'
Check ((Place) -eq $place) 'but it still tells where the window was'
Point 260 ((Height) - 21)
Start-Sleep -Milliseconds 300
Button 2
Button 4
Start-Sleep -Milliseconds 300
Shot 'start-with-tabs'
GoTo "$root\names" 'names'
Stop-App 'after choosing the tabs'
Check (Select-String -Path $settings -Pattern '^start tabs$') 'the choice is remembered'
Start-App ''
Expect 'names' 'started with the tab of the last time'
Send '^t'
Click 260 ((Height) - 47)
Stop-App 'after choosing Home again'
Check (Select-String -Path $settings -Pattern '^start home$') 'and the other choice too'
Start-App "`"$root\second`""
Expect 'second' 'a folder on the command line'
Stop-App 'after a folder on the command line'
Check (@((Get-Content $settings) -match '^tab ').Count -eq 1) 'opens without Home beside it'

# With that choice everything comes back.
$tabs -replace '(?m)^start home$', 'start tabs' | Set-Content $settings -NoNewline
Start-App ''
Expect 'second' 'started where it ended'
Check ((Place) -eq $place) "the window is back at $place"
Send '{F6}'
Expect 'names' 'both panes are back'
Shot 'restored'
Send '^2'
Expect 'Home' 'the other tab too'
Stop-App 'after a restart'
$good = Get-Content $settings -Raw
Check ((Get-ChildItem (Split-Path $settings)).Count -eq 1) 'nothing but the settings file is left'

$good -replace 'normal', 'maximized' | Set-Content $settings -NoNewline
Start-App ''
Check ([Native.Mouse]::IsZoomed($app.MainWindowHandle)) 'maximised again'
Send '{F6}'
Shot 'restored-maximised'
Stop-App 'maximised'

# A screen, a server and a folder that are no longer there.
@"
file-explorer settings 1
window 9000 -4000 1000 700 96 normal
hidden no
start tabs
shown 0
tab 0.5 0
pane grid name up - - - - \\10.255.255.1\share\folder
pane list name up - - - - C:\this\is\gone
"@ | Set-Content $settings
$clock = [Diagnostics.Stopwatch]::StartNew()
$app = Start-Process $exe "--settings `"$settings`"" -PassThru
while ($app.MainWindowHandle -eq 0 -and $clock.ElapsedMilliseconds -lt 10000) { Start-Sleep -Milliseconds 20; $app.Refresh() }
Check ($clock.ElapsedMilliseconds -lt 2000) "a server that is gone does not delay the start ($($clock.ElapsedMilliseconds) ms)"
Start-Sleep 1
Expect 'folder' 'the tab is still about the server'
$corner = (Place).Split(' ') | ForEach-Object { [int]$_ }
Check ($corner[0] -ge 0 -and $corner[1] -ge 0 -and $corner[0] -lt 1000) 'the window is on a screen that exists'
Shot 'odd-start'
Send '{F6}'
Expect 'gone' 'the window is usable meanwhile'
Stop-App 'while waiting for a server'

[IO.File]::WriteAllBytes($settings, [byte[]](1..200))
Start-App ''
Expect 'Home' 'a damaged file means the usual start'
Stop-App 'after a damaged file'

# Favourites, pinned with the key and with the star, and shown on the Home page.
function Favourites { @((Get-Content $settings) -match '^favourite ') }
Remove-Item $settings
Start-App "`"$names`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Send 'quart'
Send '^d'
Send 'projects'
Send '^d'
Point 270 200
Start-Sleep -Milliseconds 300
Shot 'star'
Click 320 134
Send '{ESC}'
Send '%{HOME}'
Expect 'Home' 'to the favourites'
[Native.Mouse]::SetCursorPos(900, 600) | Out-Null
Start-Sleep 1
Shot 'favourites'
Send 'proj'
Send '{ENTER}'
Expect 'Projects 2026' 'a favourite folder opens'
Send '%{LEFT}'
Send 'quart'
Send '^d'
Send '^g'
Start-Sleep 1
Shot 'favourites-list'
Send '^g'
# One on a drive that is taken away, and one that is deleted.
subst X: (Get-Item "$root/target folder").FullName
GoTo 'X:\' 'X:'
Send 'inside'
Send '^d'
subst X: /D
Expect 'This PC' 'the drive of a favourite is gone'
[IO.File]::WriteAllText("$root/second/soon gone.txt", 'x')
GoTo "$root\second" 'second'
Send 'soon'
Send '^d'
Remove-Item "$root/second/soon gone.txt"
Send '%{HOME}'
Send 'inside'
Send '{ENTER}'
Expect 'Home' 'a favourite on a missing drive says so and stays here'
Shot 'favourite-not-connected'
Send 'soon'
Send '^d'
Stop-App 'after favourites'
$pinned = Favourites
$pinned
Check ($pinned.Count -eq 3 -and $pinned[0] -match '^favourite folder .*Projects 2026$' -and $pinned[1] -match 'own icon$' -and $pinned[2] -match 'X:.inside$') 'the right favourites are written down'

# Two windows that both change them.
Start-App "`"$names`""
$other = $app
Start-App "`"$names`""
Send 'short'
Send '^d'
Stop-App 'the second window'
$app = $other
[Native.Mouse]::SetForegroundWindow($app.MainWindowHandle) | Out-Null
Start-Sleep 1
Send 'invoice'
Send '^d'
Stop-App 'the first window'
Check ((Favourites).Count -eq 5) 'neither window loses what the other pinned'
if (Compare-Object $before (Snapshot)) { throw 'Something in the test folder was changed' }
'ok: nothing was changed'

# Searching. What is found is opened, because the title of the window tells where that leads.
$tree = "$root/search"
$a, $e = [char]0xE0, [char]0xE9
$long = "\\?\$((Get-Item $root).FullName)\search\long"
foreach ($i in 1..6) { $long += "\a folder with a rather long name, number $i of six" }
foreach ($folder in "$tree/Perch$e no", "$tree/Relazione 2025", "$tree/Relazione 2026", "$tree/a/b/c/Citt$a nascosta",
    "$tree/a/b/c/Citt$a vecchia", "$tree/locked/secret place", "$tree/online/only elsewhere", "$long\deep target",
    "$tree/a/bad$([char]0xD800)name") {
    [IO.Directory]::CreateDirectory($folder) | Out-Null
}
foreach ($i in 1..30) { [IO.File]::WriteAllText("$tree/a/b/page $i of a long story about the sea and the wind.txt", 'x') }
[IO.File]::WriteAllText("$tree/perche si.txt", 'x')
New-Item -ItemType Junction "$tree/a/loop" -Target (Get-Item $tree).FullName | Out-Null
[IO.File]::SetAttributes("$tree/online", 'Directory, Offline')
icacls "$tree/locked" /deny "$($env:USERNAME):(RD)" | Out-Null
if ($LASTEXITCODE) { throw 'The locked folder could not be made' }
# Lists of folders tell the times of folders in them late, so each is asked for its own.
function TreeNow { Get-ChildItem $tree -Recurse -Force -ErrorAction Ignore | ForEach-Object { $_.Refresh(); "$($_.FullName) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } }
$treeBefore = TreeNow
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making many folders'
0..199 | ForEach-Object -ThrottleLimit 8 -Parallel {
    foreach ($year in 0..9) {
        $folder = "$using:root/deep/area $($_ % 10)/client $_/year $year"
        [IO.Directory]::CreateDirectory($folder) | Out-Null
        foreach ($n in 0..49) {
            $kind = if ($n -eq 7) { 'report' } else { 'document' }
            [IO.File]::Create("$folder/$kind $n of client $_ in year $year.txt").Dispose()
        }
    }
}
$pulse.at = [DateTime]::UtcNow
function Find($words) { Send '^f'; Send $words }
function FindBelow($words) { Find $words; Send '{ENTER}'; Expect "Results in $($script:in)" "search for $words"; Start-Sleep -Milliseconds 600 }
$in = 'search'
Remove-Item $settings
Start-App "`"$tree`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Find 'perche'
Shot 'filter'
Send '{DOWN}'
Send '{ENTER}'
Expect "Perch$e no" 'the filter finds letters with accents'
Send '%{LEFT}'
Expect 'search' 'back from there'
foreach ($words in 'rel*26', '2026 RELA', 'relazione?202?') {
    Find $words
    Send '{DOWN}'
    if ($words -match '\?') { Send '{RIGHT}' }
    Send '{ENTER}'
    Expect 'Relazione 2026' "the filter finds $words"
    Send '%{LEFT}'
    Expect 'search' 'back again'
}
Send '{ESC}'
Send 'relazione 2025'
Find 'nascosta'
Shot 'filter-nothing'
Send '{ESC}'
Send '{ENTER}'
Expect 'Relazione 2025' 'Esc brings back the folder with its selection'
Send '%{LEFT}'
Expect 'search' 'and back'
Find 'nuovo'
[IO.Directory]::CreateDirectory("$tree/nuovo arrivo") | Out-Null
Start-Sleep -Milliseconds 900
Send '{DOWN}'
Send '{ENTER}'
Expect 'nuovo arrivo' 'live updates while the folder is filtered'
Send '%{LEFT}'
Expect 'search' 'back from the new folder'
[IO.Directory]::Delete("$tree/nuovo arrivo")
Start-Sleep -Milliseconds 600

FindBelow 'citta'
Shot 'results'
Send '{DOWN}'
Send '{ENTER}'
Expect "Citt$a nascosta" 'a result opens'
Send '%{LEFT}'
Expect 'Results in search' 'back to the results'
Send '^{ENTER}'
Expect 'c' 'the folder a result is in'
Send '{ENTER}'
Expect "Citt$a nascosta" 'with the result selected'
Send '%{LEFT}'
Send '%{LEFT}'
Expect 'Results in search' 'to the results once more'
# Changing the words in the results searches again, and more words only pick from them.
Send '^f'
Send '{END}'
Send ' vecchia'
Start-Sleep -Milliseconds 700
Send '{DOWN}'
Send '{ENTER}'
Expect "Citt$a vecchia" 'more words pick from the results'
Send '%{LEFT}'
Expect 'Results in search' 'and back to those'
Send '^f'
Send 'relazione'
Start-Sleep 1
Send '{DOWN}'
Send '{ENTER}'
Expect 'Relazione 2025' 'other words search again'
Send '%{LEFT}'
Send '{ESC}'
Expect 'search' 'Esc leaves the results'
Send '%{RIGHT}'
Expect 'Results in search' 'and forward leads to them again'
Send '{ESC}'

# Names and places that are difficult. Those that must not be opened stay unfound.
FindBelow 'deep target'
Shot 'results-long-path'
Send '{DOWN}'
Send '{ENTER}'
Expect 'deep target' 'a path of more than 260 characters'
Send '%{LEFT}'
Send '{ESC}'
FindBelow 'bad?name'
Send '{DOWN}'
Send '{ENTER}'
Start-Sleep -Milliseconds 500
$app.Refresh()
Check ($app.MainWindowTitle -like 'bad*name') 'a name that is not valid text'
Send '%{LEFT}'
Send '{ESC}'
foreach ($words in 'secret', 'elsewhere') {
    FindBelow $words
    Send '{DOWN}'
    Send '{ENTER}'
    Start-Sleep -Milliseconds 300
    Expect 'Results in search' "nothing is found for $words"
    if ($words -eq 'secret') { Shot 'results-nothing' }
    Send '{ESC}'
}
FindBelow 'story'
Start-Sleep 1
Shot 'results-many'
Send '^g'
Send '{ESC}'

# With the mouse: the lens, the button beside the box, the folder of a result, and the cross.
Click ((Width) - 96) 60
Send 'citta'
Click 535 101
Expect 'Results in search' 'the button for the subfolders'
Start-Sleep -Milliseconds 600
Point 570 165
Start-Sleep -Milliseconds 700
Shot 'results-list'
Click 570 165
Expect 'c' 'a click on the folder of a result'
Send '%{LEFT}'
Click 474 101
Expect 'search' 'the cross ends the search'
Send '^g'

# Two panes, a tab left during a search, Home, and a drive that is taken away.
Send '^p'
FindBelow 'relazione'
Send '{F6}'
Expect 'search' 'the other pane is not searched'
Find 'perche'
Shot 'search-two-panes'
Send '{ESC}'
Send '^p'
GoTo "$root\deep" 'deep'
$in = 'deep'
Find '*'
Send '{ENTER}'
Send '^t'
Expect 'Home' 'a tab opened during a search'
Send '^1'
Expect 'Results in deep' 'and back'
Start-Sleep 2
Shot 'results-100000'
Send '{ESC}'
Expect 'deep' 'left the results'
Send '%{HOME}'
Expect 'Home' 'to the Home page'
Find 'docu'
Shot 'filter-home'
Send '{DOWN}'
Send '{ENTER}'
Expect 'Documents' 'the filter on the Home page'
subst X: (Get-Item "$root/deep").FullName
GoTo 'X:\' 'X:'
Find 'report'
Send '{ENTER}'
subst X: /D
Expect 'This PC' 'a drive that is taken away during a search'
Stop-App 'after searching'
Get-Content $settings
Check (-not (Select-String -Path $settings -Pattern 'citta|relazione|report|results')) 'the settings do not tell what was searched for'
$changes = Compare-Object $treeBefore (TreeNow)
$changes | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" }
if ($changes) { throw 'Searching changed something' }
'ok: searching changed nothing'
icacls "$tree/locked" /remove:d $env:USERNAME | Out-Null

# Thumbnails. Every picture has a colour of its own, which is looked for on the screen.
$photos = "$root/photos"
New-Item -ItemType Directory $photos, "$root/many" -Force | Out-Null
$jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
$png = [Drawing.Imaging.ImageFormat]::Png
function Paint($file, $w, $h, $colour, $format, $alpha = 255, $text = '') {
    $depth = if ($alpha -lt 255) { [Drawing.Imaging.PixelFormat]::Format32bppArgb } else { [Drawing.Imaging.PixelFormat]::Format24bppRgb }
    $picture = [Drawing.Bitmap]::new($w, $h, $depth)
    $g = [Drawing.Graphics]::FromImage($picture)
    $g.Clear([Drawing.Color]::FromArgb($alpha, $colour[0], $colour[1], $colour[2]))
    if ($text) { $g.DrawString($text, [Drawing.Font]::new('Arial', $h / 4), [Drawing.Brushes]::White, 20, 20) }
    $g.Dispose()
    $picture.Save($file, $format)
    $picture.Dispose()
}
$colours = @{ landscape = 200, 30, 120; portrait = 30, 160, 60; panorama = 220, 150, 20; tiny = 40, 90, 230; online = 30, 200, 200; huge = 150, 60, 220 }
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making pictures'
Paint "$photos/landscape.jpg" 3000 2000 $colours.landscape $jpeg
Paint "$photos/portrait.jpg" 2000 3000 $colours.portrait $jpeg
Paint "$photos/panorama with a name that needs several lines.png" 4000 600 $colours.panorama $png
Paint "$photos/tiny.png" 32 24 $colours.tiny $png
Paint "$photos/half see-through.png" 400 400 (255, 0, 0) $png 128
Paint "$photos/huge.jpg" 12000 9000 $colours.huge $jpeg
Paint "$photos/online only.jpg" 800 600 $colours.online $jpeg
[IO.File]::SetAttributes("$photos/online only.jpg", 'Offline')
[IO.File]::WriteAllBytes("$photos/damaged.jpg", [byte[]](1..255))
[IO.File]::WriteAllBytes("$photos/cut off.jpg", [IO.File]::ReadAllBytes("$photos/portrait.jpg")[0..4000])
[IO.File]::WriteAllBytes("$photos/empty.png", @())
'text' | Set-Content "$photos/notes.txt"
foreach ($n in 'video.mp4', 'document.pdf', 'letter.docx') { [IO.File]::WriteAllBytes("$photos/$n", [byte[]](1..100)) }
foreach ($n in 0..39) { Paint "$root/base$n.jpg" 1600 1200 ((60 + 4 * $n), (200 - 4 * $n), (($n * 37) % 200)) $jpeg 255 "$n" }
foreach ($n in 1..4000) { [IO.File]::Copy("$root/base$($n % 40).jpg", "$root/many/IMG_20261222_$n.jpg") }
$pulse.at = [DateTime]::UtcNow

# Whether a colour is on the screen, waiting for it a while.
function Seen($colour, $seconds = 10) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = "colour $colour"
    $until = [DateTime]::UtcNow.AddSeconds($seconds)
    do {
        $picture = [Drawing.Bitmap]::new(1000, 700)
        [Drawing.Graphics]::FromImage($picture).CopyFromScreen(4, 4, 0, 0, $picture.Size)
        # Larger than the steps, so that nothing on screen is missed.
        for ($y = 130; $y -lt 690; $y += 6) {
            for ($x = 210; $x -lt 980; $x += 6) {
                $c = $picture.GetPixel($x, $y)
                if ([Math]::Abs($c.R - $colour[0]) -lt 9 -and [Math]::Abs($c.G - $colour[1]) -lt 9 -and [Math]::Abs($c.B - $colour[2]) -lt 9) { return $true }
            }
        }
        Start-Sleep -Milliseconds 100
    } while ([DateTime]::UtcNow -lt $until)
    $false
}
function Zoom($x, $y, $by) {
    Point $x $y
    [Native.Mouse]::keybd_event(0x11, 0, 0, [UIntPtr]::Zero)
    [Native.Mouse]::mouse_event(0x800, 0, 0, $by, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 100
    [Native.Mouse]::keybd_event(0x11, 0, 2, [UIntPtr]::Zero)
    Start-Sleep -Milliseconds 400
}
# Smooth scrolling: whatever moves the page, only the item under the mouse is highlighted.
function Highlight {
    $picture = [Drawing.Bitmap]::new(1000, 700)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen(4, 4, 0, 0, $picture.Size)
    $box = 9999, 9999, 0, 0
    for ($y = 130; $y -lt 690; $y += 3) {
        for ($x = 215; $x -lt 975; $x += 3) {
            $c = $picture.GetPixel($x, $y)
            if ($c.R -eq 0x2A -and $c.G -eq 0x2C -and $c.B -eq 0x32) {
                $box = [Math]::Min($box[0], $x), [Math]::Min($box[1], $y), [Math]::Max($box[2], $x), [Math]::Max($box[3], $y)
            }
        }
    }
    $box
}
function Follows($what) {
    Start-Sleep -Milliseconds 700
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    $m = [Drawing.Point]::Empty
    [Native.Mouse]::ClientToScreen($app.MainWindowHandle, [ref]$m) | Out-Null
    $x, $y = (500 + $m.X - 4), (400 + $m.Y - 4)
    $b = Highlight
    Check ($b[0] -le $x -and $b[2] -ge $x -and $b[1] -le $y -and $b[3] -ge $y -and $b[2] - $b[0] -lt 135 -and $b[3] - $b[1] -lt 135) "$what`: the highlight is at $b and the mouse at $x $y"
}
function Wheel($by) { [Native.Mouse]::mouse_event(0x800, 0, 0, $by, [UIntPtr]::Zero) }
Remove-Item $settings
Start-App "`"$root/big`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
Point 500 380
Point 500 400
Follows 'before scrolling'
Wheel -120
Follows 'after one click of the wheel'
foreach ($i in 1..6) { Wheel -120; Start-Sleep -Milliseconds 50 }
Follows 'after several clicks'
Wheel -120; Start-Sleep -Milliseconds 60; Wheel 120; Wheel 120
Follows 'after turning around'
foreach ($i in 1..9) { Wheel -30; Start-Sleep -Milliseconds 15 }
Follows 'after a touchpad'
Send '{PGDN}'
Send '{PGDN}'
Follows 'after a key'
Send '^i'
Shot 'gliding'
Send '^i'
Click 977 600
Start-Sleep -Milliseconds 700
Check ((Highlight)[2] -eq 0) 'no item is highlighted while the mouse is on the scrollbar'
Point 500 400
Follows 'after the scrollbar'
Stop-App 'after scrolling'

Remove-Item $settings
$photosBefore = Get-ChildItem $photos | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" }
Start-App "`"$photos`""
[Native.Mouse]::MoveWindow($app.MainWindowHandle, 4, 4, 1000, 700, $true) | Out-Null
[Native.Mouse]::SetCursorPos(900, 650) | Out-Null
Send '{ESC}'
foreach ($n in 'portrait', 'landscape', 'panorama', 'tiny') { Check (Seen $colours[$n]) "a thumbnail of $n" }
Check (Seen (141, 14, 16)) 'half see-through lets the background through'
Shot 'photos-small'
Check (Seen $colours.huge 60) 'a thumbnail of a huge picture'
Check (-not (Seen $colours.online 1)) 'a file that is only online is not opened for its thumbnail'
Send '^i'
Zoom 400 200 120
Zoom 400 200 120
Start-Sleep 2
Shot 'photos-medium'
Send '^{+}'
Send '^{+}'
Start-Sleep 2
Shot 'photos-large'
Zoom 400 200 -120
# Nothing holds on to the pictures.
foreach ($file in Get-ChildItem $photos -File) { [IO.File]::Open($file.FullName, 'Open', 'Read', 'None').Dispose() }
'ok: every picture could be opened by one program alone'
if (Compare-Object $photosBefore (Get-ChildItem $photos | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" })) { throw 'The pictures were changed' }
# The same picture with other contents.
Send '^i'
Paint "$photos/huge.jpg" 900 600 (250, 250, 90) $jpeg
Send 'huge'
Check (Seen (250, 250, 90)) 'a changed picture gets a new thumbnail'
Send '^d'
Send '%{HOME}'
Check (Seen (250, 250, 90)) 'a favourite has a thumbnail on the Home page'
Shot 'favourite-photo'
# Leaving while thumbnails are being made: another tab, another size, a second pane, and a drive
# that disappears.
GoTo "$root\many" 'many'
Send '^t'
Expect 'Home' 'a tab opened while thumbnails are being made'
Send '^1'
Expect 'many' 'and back'
Send '^{-}'
Send '^p'
Send '^{+}'
Send '{END}'
Start-Sleep 2
Shot 'photos-two-panes'
Send '^p'
subst X: (Get-Item "$root/many").FullName
GoTo 'X:\' 'X:'
Send '{PGDN}'
subst X: /D
Expect 'This PC' 'a drive that disappears while thumbnails are being made'
# The memory is given back within some seconds, and everything still draws, also when coming back.
Start-Sleep 5
Send '^i'
Shot 'after-photos'
Send '^i'
GoTo $photos 'photos'
Check (Seen $colours.landscape) 'thumbnails come back after their memory was given back'
Stop-App 'after thumbnails'
Get-Content $settings
Check (Select-String -Path $settings -Pattern '^size \d+$') 'the size of the tiles is remembered'

function Bench($name, $folder, $options) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $name
    $where = if ($folder) { "`"$folder`"" }
    $p = Start-Process $exe "--bench `"$PWD/out/$name.txt`" $options $where" -PassThru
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
$start = "file-explorer settings 1`nstart tabs`nshown 0`n"
$big = "pane grid name up - - - - $((Get-Item "$root/big").FullName)`n"
$start + ("tab 0.5 0`n$big" * 20) | Set-Content "$root/20.txt"
Bench 'bench-20-tabs' '' "--settings `"$root/20.txt`""
"${start}tab 0.5 0`n$big$big" | Set-Content "$root/two.txt"
Bench 'bench-two-panes' '' "--settings `"$root/two.txt`""
# Tiles of 128, with every thumbnail made for the first time, and then again from Windows' cache.
$many = "pane grid name up - - - - $((Get-Item "$root/many").FullName)`nsize 128`n"
"${start}tab 0.5 0`n$many" | Set-Content "$root/photos.txt"
Bench 'bench-photos' '' "--photos --settings `"$root/photos.txt`""
Bench 'bench-photos-again' '' "--photos --settings `"$root/photos.txt`""
"${start}tab 0.5 0`n$many$many" | Set-Content "$root/photos-two.txt"
Bench 'bench-photos-two-panes' '' "--photos --settings `"$root/photos-two.txt`""
foreach ($folder in 'big', 'many') {
    Bench "bench-glide-$folder" "$root/$folder" '--glide'
}
# Typing in the box with 50,000 files, and then a few or all of 100,000 files in 2,211 folders.
Bench 'bench-find-here' "$root/big" '--find "file 49"'
Bench 'bench-find-few' "$root/deep" '--find report'
Bench 'bench-find-all' "$root/deep" '--find *'
if ($usual -ne (Test-Path "$env:LOCALAPPDATA/file-explorer")) { throw 'The usual settings file was touched' }
# Deleting all those files can take minutes.
$pulse.at = [DateTime]::MaxValue
# First the junction alone, so that what it leads to is left as it is. Then the long paths, which
# need this way.
[IO.Directory]::Delete("$root/search/a/loop")
[IO.Directory]::Delete("$root/search", $true)
Remove-Item $root -Recurse -Force
