# Compresses and extracts in the real window, with 7-Zip and without it, and looks at the disk after each step. Loaded by
# files.ps1, which makes and removes the folder and the small drive. What is inside of archives is looked at by .NET.
. "$PSScriptRoot/files-shared.ps1"
. "$PSScriptRoot/files-look.ps1"
Add-Type -AssemblyName System.IO.Compression.FileSystem
$seven = "$env:ProgramFiles\7-Zip\7z.exe"
if (-not (Test-Path $seven)) { throw 'These tests need 7-Zip' }
$play = "$root\play"
$odd = "perch$([char]0xE9) e$([char]0x300) $([char]0x65E5)$([char]0x672C) $([char]::ConvertFromUtf32(0x1F600)).txt"
New-Item -ItemType Directory "$play\folder\inside", "$play\folder\empty" | Out-Null
foreach ($n in 'apple', 'banana') { "text of $n" | Set-Content "$play\$n.txt" }
'odd' | Set-Content -LiteralPath "$play\folder\$odd"
'deep' | Set-Content "$play\folder\inside\deep.txt"
[IO.Compression.ZipFile]::CreateFromDirectory("$play\folder", "$play\parcel.zip")
& $seven a -psesame "$play\secret.7z" "$play\apple.txt" | Out-Null
[IO.File]::WriteAllBytes("$play\torn.zip", [IO.File]::ReadAllBytes("$play\parcel.zip")[0..200])
$settings = "$root\settings\settings.txt"
$at = @{}
$all = Look $play

function Left { @([IO.Directory]::GetFileSystemEntries($play, '.comet-*')) + @([IO.Directory]::GetFiles((Split-Path $settings), 'unfinished-*')) }
function Clean($what) { Until { @(Left).Count -eq 0 } "${what}: nothing is left behind" 15 }
function Helpers { @(Get-CimInstance Win32_Process -Filter "Name = 'comet.exe'" | Where-Object { $_.CommandLine -like '*--archiver*' }) }
# Selects by typing the beginning of the name, and opens the menu with the keys.
function Menu-Of($name) {
    In $play
    Start-Sleep 1
    Send $name
    Start-Sleep -Milliseconds 700
    Send '+{F10}'
    Opens "the menu of $name"
}
function Undone($what) { Start-Sleep -Milliseconds 800; Send '^z'; Same $play $all $what; Start-Sleep -Milliseconds 800 }
function Inside($zip) {
    $z = [IO.Compression.ZipFile]::OpenRead($zip)
    try { @($z.Entries | ForEach-Object { $_.FullName.Replace('\', '/') } | Sort-Object) -join '|' } finally { $z.Dispose() }
}

foreach ($way in 'with', 'without') {
    if ($way -eq 'without') { $env:FILE_EXPLORER_TEST_NO_7ZIP = '1' }
    Start-Sized "`"$play`""
    Expect 'play' "start $way 7-Zip"
    Start-Sleep 3
    Menu-Of 'folder'
    Choose 'Compress to'
    Shot "archives-$way-menu"
    Check ((Names) -contains '7z file' -eq ($way -eq 'with')) "$way 7-Zip, 7z is offered as it should be"
    Choose 'ZIP file'
    Until { Test-Path "$play\folder.zip" } "$way, a ZIP file"
    $expected = @("folder/$odd", 'folder/empty/', 'folder/inside/deep.txt') | Sort-Object
    Check ((Inside "$play\folder.zip") -eq ($expected -join '|')) "$way, everything is in it: $(Inside "$play\folder.zip")"
    Clean $way
    Start-Sleep 1
    Shot "archives-$way-done"
    Undone "$way, undone"

    Menu-Of 'folder'
    Choose 'Compress to'
    Choose 'TAR file'
    Until { Test-Path "$play\folder.tar" } "$way, a TAR file"
    Undone "$way, that is undone as well"
    if ($way -eq 'with') {
        Menu-Of 'folder'
        Choose 'Compress to'
        Choose '7z file'
        Until { Test-Path "$play\folder.7z" } 'a 7z file'
        $list = & $seven l -ba "$play\folder.7z"
        Check ($LASTEXITCODE -eq 0 -and @($list).Count -eq 3) "it has everything: $($list -join ' | ')"
        Undone '7z undone'
    }

    # Into a folder of its own, and again when that name is taken.
    foreach ($to in 'parcel', 'parcel (2)') {
        Menu-Of 'parcel.zip'
        Choose 'Extract'
        if ($to -eq 'parcel') { Shot "archives-$way-extract" }
        Choose "Extract to $([char]0x201C)parcel$([char]0x201D)"
        Until { Test-Path "$play\$to\inside\deep.txt" } "$way, extracted to '$to'"
        Clean "$way, $to"
        Check ((Look "$play\$to") -eq (Look "$play\folder")) "$way, all is as it was"
        Check (((Get-Item "$play\$to").Attributes -band 2) -eq 0) 'and not hidden'
    }
    Start-Sleep -Milliseconds 800; Send '^z'
    Until { -not (Test-Path "$play\parcel (2)") } 'the second one is undone'
    Undone "$way, and the first one"
    Menu-Of 'parcel.zip'
    Choose 'Extract'
    Choose 'Extract here'
    Until { (Test-Path "$play\inside\deep.txt") -and (Test-Path "$play\empty") -and (Test-Path -LiteralPath "$play\$odd") } "$way, extracted here"
    Undone "$way, undone in one step"

    # With options.
    Menu-Of 'folder'
    Choose 'Compress to'
    Choose "More options$([char]0x2026)"
    Send 'my own name'
    Shot "archives-$way-form"
    Send '{ENTER}'
    Until { Test-Path "$play\my own name.zip" } "$way, with a name of its own"
    Undone "$way, the options undone"
    Menu-Of 'folder'
    Choose 'Compress to'
    Choose "More options$([char]0x2026)"
    Send 'a:b{ENTER}'
    Start-Sleep -Milliseconds 500
    Send '{ESC}'
    Start-Sleep 1
    Check ((Look $play) -eq $all) 'a name that is not possible does nothing'
    Menu-Of 'parcel.zip'
    Choose 'Extract'
    Choose "More options$([char]0x2026)"
    Shot "archives-$way-extract-form"
    Send '{ENTER}'
    Expect 'parcel' "$way, it is shown when it is finished"
    Send '%{LEFT}'
    Expect 'play' 'back'
    Undone "$way, that undone"

    # What cannot be extracted changes nothing.
    foreach ($bad in 'torn.zip', 'secret.7z') {
        Menu-Of $bad
        Choose 'Extract'
        Choose 'Extract here'
        Start-Sleep 3
        Shot "archives-$way-$bad"
        Clean "$way, $bad"
        Check ((Look $play) -eq $all) "$way, $bad changed nothing"
        Check ((Helpers).Count -eq 0) "$way, no process waits for anything"
    }
    Stop-App "after the archives $way 7-Zip"
}
Remove-Item Env:FILE_EXPLORER_TEST_NO_7ZIP

# Something that takes a while. Each way of stopping it leaves nothing behind.
$bytes = [byte[]]::new(16MB)
$file = [IO.File]::Create("$play\large.bin")
$chance = [Random]::new(1)
foreach ($i in 1..30) { $chance.NextBytes($bytes); $file.Write($bytes) }
$file.Dispose()
$all = Look $play
function Begin($what) {
    Menu-Of 'large'
    Choose 'Compress to'
    Choose "More options$([char]0x2026)"
    # 7z, and the strongest.
    Send '{TAB}{DOWN}{TAB}{DOWN}{DOWN}{ENTER}'
    Until { @(Left).Count -ge 2 } "$what has begun"
    Start-Sleep 2
}
Start-Sized "`"$play`""
Expect 'play' 'start for stopping'
Start-Sleep 3
Begin 'the first one'
Shot 'archives-going'
$hidden = Get-Item -Force ([IO.Directory]::GetDirectories($play, '.comet-*')[0])
Check (($hidden.Attributes -band 2) -ne 0) 'its folder is hidden'
"The process takes $([int]((Get-Process -Id (Helpers)[0].ProcessId).PrivateMemorySize64 / 1MB)) MB, 7-Zip $([int]((Get-Process 7z).PrivateMemorySize64 / 1MB)) MB"
Send '{ESC}'
Clean 'Esc'
Until { (Helpers).Count -eq 0 -and -not (Get-Process 7z -ErrorAction Ignore) } 'and nothing is running any more'
Shot 'archives-stopped'
Check ((Look $play) -eq $all) 'nothing was changed'

Begin 'the second one'
Get-Process -Id (Helpers)[0].ProcessId | Stop-Process -Force
Clean 'its process ended'
Until { -not (Get-Process 7z -ErrorAction Ignore) } '7-Zip ended with it'
Start-Sleep 1
Shot 'archives-ended'
Check ((Look $play) -eq $all) 'that changed nothing either'

Begin 'the third one'
Close
Start-Sleep 1
Check (-not $app.HasExited) 'the window waits for it'
Shot 'archives-closing'
Send '{ESC}'
Until { $app.HasExited } 'and closes when it is cancelled'
# The note about it stays until the next start, since the window was gone before the folder was.
Until { @([IO.Directory]::GetFileSystemEntries($play, '.comet-*')).Count -eq 0 } 'closing: nothing is left in the folder' 15

# As after a power cut: nobody is left to tidy up, until the next start.
Start-Sized "`"$play`""
Expect 'play' 'start for a power cut'
Clean 'the next start'
Begin 'the fourth one'
$other = "$play\.comet-0123456789abcdef0123456789abcdef"
New-Item -ItemType Directory $other | Out-Null
'mine' | Set-Content "$other\precious.txt"
"{0}" -f $other | Set-Content (Join-Path (Split-Path $settings) 'unfinished-comet-0123456789abcdef0123456789abcdef.txt') -NoNewline
# Neither may see the other end, or it tidies up. So the window is stopped in its tracks first.
Add-Type -Namespace Native -Name Halt -MemberDefinition '[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);'
Check ([Native.Halt]::NtSuspendProcess($app.Handle) -eq 0) 'the window stands still'
Stop-Process -Id (Helpers)[0].ProcessId -Force
Stop-Process -Id $app.Id -Force
Start-Sleep 2
"Left behind: $(@(Left) -join ', ')"
$work = [IO.Directory]::GetDirectories($play, '.comet-*') | Where-Object { $_ -ne $other }
Check (@($work).Count -eq 1) 'its folder is still there'
if (-not $work) { throw 'Nothing is left to be tidied up' }
Start-Sized "`"$play`""
Until { -not (Test-Path -LiteralPath @($work)[0]) } 'the next start removes it' 20
Start-Sleep 2
Check ((Get-Content "$other\precious.txt") -eq 'mine') 'and not one that only has such a name'
Remove-Item -Recurse -LiteralPath $other
Check ((Look $play) -eq $all) 'all else is as it was'

# At 125%. From here on places are counted in real dots of the screen.
[Native.Screen]::SetThreadDpiAwarenessContext(-4) | Out-Null
[Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null
try {
    Start-Sleep 3
    [Native.Mouse]::MoveWindow((Window), 4, 4, 1000, 700, $true) | Out-Null
    Menu-Of 'folder'
    Choose 'Compress to'
    Shot 'archives-125-menu'
    Choose "More options$([char]0x2026)"
    Shot 'archives-125-form'
    Send '{ESC}'
    Stop-App 'after the archives at 125%'
} finally {
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
}
