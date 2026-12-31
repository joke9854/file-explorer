# Which windows of Windows come dark when they open from Comet: the questions and the progress while files are changed, Properties, the menu
# of Windows, our own questions and the box of the installer. Each is opened with Windows light and dark, before and after Comet asks for its
# own colours, and a picture is taken and its brightness told. Runs only when a commit message contains [look dark].
. "$PSScriptRoot/files-shared.ps1"
. "$PSScriptRoot/files-look.ps1"
$at = @{ apple = 377, 190 }
$settings = "$root\settings\settings.txt"
New-Item -ItemType Directory (Split-Path $settings) -Force | Out-Null
$many = "$root\many"
New-Item -ItemType Directory $many | Out-Null
foreach ($n in 1..15000) { [IO.File]::WriteAllText("$many\file $n.txt", "number $n") }
$windows10 = Get-ItemProperty 'HKLM:\SOFTWARE\Microsoft\Windows NT\CurrentVersion'
"Windows: $($windows10.ProductName) $($windows10.DisplayVersion), build $($windows10.CurrentBuild).$($windows10.UBR)"
Add-Type -Namespace Native -Name Tell -MemberDefinition '
[DllImport("user32.dll", CharSet = CharSet.Unicode)] public static extern IntPtr SendMessageTimeoutW(IntPtr window, uint message, IntPtr a, string b, uint how, uint wait, out IntPtr answer);'
$personal = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize'
function Choose-Look($light) {
    if (-not (Test-Path $personal)) { New-Item $personal -Force | Out-Null }
    Set-ItemProperty $personal AppsUseLightTheme $light -Type DWord
    Set-ItemProperty $personal SystemUsesLightTheme $light -Type DWord
    $answer = [IntPtr]::Zero
    [Native.Tell]::SendMessageTimeoutW([IntPtr]0xFFFF, 0x1A, 0, 'ImmersiveColorSet', 2, 2000, [ref]$answer) | Out-Null
    Start-Sleep 2
}
$tones = [Collections.Generic.List[string]]::new()
# The middle one of the brightnesses in the window, from 0 to 100, so that a few letters or pictures do not count.
function Tone($window, $what) {
    if ($window -eq 0) { $tones.Add("$case | $what | was not there"); Shot "$case-$what-missing"; return }
    Start-Sleep -Milliseconds 700
    $r = [Drawing.Rectangle]::Empty
    [Native.Mouse]::GetWindowRect($window, [ref]$r) | Out-Null
    # The third and fourth number are the right and lower edge.
    $w, $h = ($r.Width - $r.X), ($r.Height - $r.Y)
    if ($w -lt 20 -or $h -lt 20) { $tones.Add("$case | $what | $w by $h"); return }
    $picture = [Drawing.Bitmap]::new($w, $h)
    [Drawing.Graphics]::FromImage($picture).CopyFromScreen($r.X, $r.Y, 0, 0, $picture.Size)
    $picture.Save("$PWD/out/$what-$case.png")
    $all = foreach ($x in 1..24) { foreach ($y in 1..16) { $picture.GetPixel([int]($w * $x / 25), [int]($h * $y / 17)).GetBrightness() } }
    $tones.Add("$case | $what | $([int](100 * ($all | Sort-Object)[$all.Count / 2]))")
}
function Operation { $w = [Native.Mouse]::FindWindowW('OperationStatusWindow', [NullString]::Value); if ($w -ne 0 -and [Native.Mouse]::IsWindowVisible($w)) { $w } else { 0 } }
function Wait-For($find, $seconds = 12) {
    $pulse.at = [DateTime]::UtcNow
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) { $w = & $find; if ($w -ne 0) { return $w }; Start-Sleep -Milliseconds 50 }
    0
}
function Gone($find) { $end = (Get-Date).AddSeconds(60); while ((& $find) -ne 0 -and (Get-Date) -lt $end) { $pulse.at = [DateTime]::UtcNow; Start-Sleep -Milliseconds 200 } }

$before = Get-ItemProperty $personal -ErrorAction Ignore
$cases = @(
    @{ name = 'windows-light-comet-dark-before'; light = 1; look = 'dark'; how = 'off' }
    @{ name = 'windows-light-comet-dark-after'; light = 1; look = 'dark' }
    @{ name = 'windows-dark-comet-dark-before'; light = 0; look = 'dark'; how = 'off' }
    @{ name = 'windows-dark-comet-dark-allowed'; light = 0; look = 'dark'; how = 'allow' }
    @{ name = 'windows-dark-comet-dark-after'; light = 0; look = 'dark' }
    @{ name = 'windows-dark-comet-light-after'; light = 0; look = 'light' })
foreach ($c in $cases) {
    $case = $c.name
    "--- $case"
    Choose-Look $c.light
    $env:FILE_EXPLORER_LOOK = $c.look
    if ($c.how) { $env:FILE_EXPLORER_TEST_DARK = $c.how } else { Remove-Item env:FILE_EXPLORER_TEST_DARK -ErrorAction Ignore }
    $play, $other = "$root\$case\play", "$root\$case\other"
    New-Item -ItemType Directory "$play\folder", $other | Out-Null
    foreach ($n in 'apple', 'banana') { "text of $n" | Set-Content "$play\$n.txt" }
    'other text' | Set-Content "$other\apple.txt"
    "file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
    try {
        Start-Sized "`"$play`""
        Expect 'play' "start: $case"
        # Our own question, which is a box of Windows still.
        Send 'banana'
        In $play
        Send '+{DEL}'
        $box = { [Native.Mouse]::FindWindowW('#32770', [NullString]::Value) }
        Tone (Wait-For $box) 'own-question'
        Send '{ESC}'
        Gone $box
        # A file that another program holds.
        $held = [IO.File]::Open("$play\banana.txt", 'Open', 'Read', 'None')
        Send '{DEL}'
        Tone (Wait-For { $w = Operation; if ($w -eq 0) { & $box } else { $w } }) 'in-use'
        Send '{ESC}'
        Start-Sleep 1
        $held.Dispose()
        Gone { Operation }
        # The right-click menu of Windows, and Properties from it.
        Right 'apple' 'the menu'
        Choose 'Menu of Windows'
        $menu = { [Native.Mouse]::FindWindowW('#32768', [NullString]::Value) }
        Tone (Wait-For $menu) 'menu'
        Press 0x1B
        Right 'apple' 'the menu again'
        Choose 'Properties'
        $sheet = { [Native.Mouse]::FindWindowW('#32770', 'apple Properties') }
        $w = Wait-For $sheet
        Tone $w 'properties'
        [Native.Mouse]::PostMessageW($w, 0x10, 0, 0) | Out-Null
        Gone $sheet
        [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
        # A name that is taken, and choosing for each file.
        GoToKeeping $other
        [Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@("$play\apple.txt"))
        Send '^v'
        Tone (Wait-For { Operation }) 'name-taken'
        Answer 'Compare' 'both are compared'
        Start-Sleep 1
        $front = [Native.Mouse]::GetForegroundWindow()
        if ($front -ne (Window)) { Tone $front 'compare' }
        Send '{ESC}'
        Start-Sleep 1
        if ((Operation) -ne 0) { Send '{ESC}' }
        Gone { Operation }
        # Copying that takes a while.
        [Windows.Forms.Clipboard]::SetFileDropList([Collections.Specialized.StringCollection]@($many))
        [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
        In $other
        Send '^v'
        Tone (Wait-For { Operation }) 'progress'
        Gone { Operation }
        Start-Sleep 2
        Shot "whole-$case"
        Stop-App "after $case"
    } catch {
        "::warning::$case`: $_"
        Shot "failed-$case"
        if (-not $app.HasExited) { $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    }
    # The box of the installer. Esc means no, so nothing is installed.
    Copy-Item $exe "$root\comet-setup.exe" -Force
    $setup = Start-Process "$root\comet-setup.exe" -PassThru
    $box = { [Native.Mouse]::FindWindowW('#32770', 'Comet') }
    $w = Wait-For $box
    Tone $w 'installer'
    [Native.Mouse]::PostMessageW($w, 0x10, 0, 0) | Out-Null
    if (-not $setup.WaitForExit(5000)) { $setup.Kill() }
}
Remove-Item env:FILE_EXPLORER_TEST_DARK -ErrorAction Ignore
foreach ($n in 'AppsUseLightTheme', 'SystemUsesLightTheme') { if ($null -ne $before.$n) { Set-ItemProperty $personal $n $before.$n -Type DWord } }
'--- how bright each window is, from 0 to 100'
$tones
$tones | Set-Content out/tones.txt
