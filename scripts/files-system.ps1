# What touches Windows itself: installing and removing the program, and things that belong to an administrator. It uses the real places
# of the person, so it runs only on the machines of GitHub, which are thrown away afterwards. Loaded by files.ps1.
. "$PSScriptRoot/files-shared.ps1"
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub' }
Add-Type -Namespace Native -Name Box -MemberDefinition '
[DllImport("user32.dll")] public static extern IntPtr SendMessageW(IntPtr window, uint message, IntPtr a, IntPtr b);
[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
[DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
[DllImport("user32.dll")] static extern void keybd_event(byte key, byte code, uint what, UIntPtr extra);
public static void WinR() { keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(0x52, 0, 0, UIntPtr.Zero); keybd_event(0x52, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }
public static void WinE() { keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 0, UIntPtr.Zero); keybd_event(0x45, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }'
$local = $env:LOCALAPPDATA
$home1 = "$local\Programs\Comet"
$installed = "$home1\comet.exe"
$menu = [Environment]::GetFolderPath('Programs')
$entry = 'HKCU:\Software\Microsoft\Windows\CurrentVersion\Uninstall\Comet'
$places = 'Software\Classes\Directory', 'Software\Classes\Drive', 'Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}', 'Software\Microsoft\Windows\CurrentVersion\Run', 'Software\Microsoft\Windows\CurrentVersion\Uninstall', 'Software\Comet'
function Registry { @($places | ForEach-Object { reg query "HKCU\$_" /s 2>$null } | Where-Object { $_ }) -join "`n" }
function Command { (Get-ItemProperty -LiteralPath 'HKCU:\Software\Classes\Directory\shell\comet\command' -ErrorAction Ignore).'(default)' }
function Waits { (Get-CimInstance Win32_Process -Filter "Name='comet.exe'" | Where-Object CommandLine -Match '--wait').ExecutablePath }
# Folders and files with what is in them, without the folder `Programs` itself, which stays.
function Files { @(foreach ($at in "$local\Programs", $menu) { if (Test-Path $at) { Look $at } }) | Where-Object { $_ } | Join-String -Separator "`n" }
function Differs($was, $now) { @(Compare-Object @($was -split "`n") @($now -split "`n")) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" } }
function Hash($path) { (Get-FileHash $path -ErrorAction Ignore).Hash }
function Box { [Native.Mouse]::FindWindowW('#32770', 'Comet') }
# Everything that the box says.
function Said {
    $A = [Windows.Automation.AutomationElement]
    try { @($A::FromHandle((Box)).FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ' } catch { "$_" }
}
$shown = 0
function Box-Says($text, $what) {
    Until { (Box) -ne 0 -and (Said) -like "*$text*" } $what 25
    Start-Sleep -Milliseconds 300
    "    $(Said)"
    Shot "install-$(($script:shown++).ToString('00'))"
}
# Presses a button of the box by its number: 100 does it, 2 is Cancel or Close.
function Press($number) {
    $box = Box
    [Native.Mouse]::PostMessageW($box, 0x466, $number, 0) | Out-Null
    Until { (Box) -ne $box } "the box closes after $number" 40
}
function Installed-Window($what, $count = 1) {
    Until { @(Get-Process comet -ErrorAction Ignore | Where-Object { $_.Path -eq $installed -and $_.MainWindowTitle -like '* - Comet' }).Count -eq $count } $what
}
function Remove-It {
    # What Windows does for "Uninstall".
    $how = (Get-ItemProperty $entry).UninstallString
    Check ($how -eq "`"$installed`" --remove") "Windows knows how to remove it: $how"
    Start-Process cmd "/c `"$how`"" -WindowStyle Hidden
}
# What Windows itself does with folders and Win+E. Comparing the registry does not show whether anything opens.
$explorer = New-Object -ComObject Shell.Application
function Explorer-Opens($what, [scriptblock]$do) {
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    Start-Sleep 1
    & $do
    Until { @($explorer.Windows()).Count -gt 0 } "$what opens Windows Explorer" 15
    Check (@(Get-Process comet -ErrorAction Ignore | Where-Object MainWindowHandle -ne 0).Count -eq 0) 'and nothing of ours'
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
}
function Explorer-Is-Back {
    Explorer-Opens 'Win+E' { [Native.Box]::WinE() }
    Explorer-Opens 'a folder' { Start-Process "$root\play" }
    Explorer-Opens 'a drive' { Start-Process 'C:\' }
}
# Switches everything on the page "Windows" on, from one copy of the program.
function Switch-On($copy) {
    $usualExe = $exe
    $script:exe = $copy
    Start-App "`"$root\play`""
    Send '^,'
    Until { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) -ne 0 } 'the settings open'
    Start-Sleep 1
    Send '{HOME}'
    foreach ($i in 1..4) { Send '{DOWN}' }
    Send '{TAB}'
    Send ' '
    Send '{ENTER}'
    Until { (Command) -like "*$copy*" -and (Waits) -eq $copy } "$copy is named, and waits"
    Send '{ESC}'
    Stop-App 'the one that was switched on'
    $script:exe = $usualExe
}
# A process for the right-click menu with an entry in it that goes on. It ends by itself only after a minute.
function Start-Menu {
    $how = [Diagnostics.ProcessStartInfo]::new($installed, '--menu-helper')
    $how.RedirectStandardInput = $how.RedirectStandardOutput = $true
    $p = [Diagnostics.Process]::Start($how)
    Start-Sleep 1
    Check (-not $p.HasExited) 'a process for the menu runs'
    $p
}

$setup = "$root\comet-setup.exe"
Copy-Item $exe $setup
$old = "$root\from a zip\comet.exe"
New-Item -ItemType Directory (Split-Path $old), "$root\play" | Out-Null
Copy-Item $exe $old
$settings = "$root\settings.txt"
# As if another program had been there before.
New-Item 'HKCU:\Software\Classes\Drive\shell\other\command' -Force | Out-Null
Set-Item -LiteralPath 'HKCU:\Software\Classes\Drive\shell' 'none'
$registryBefore = Registry
$filesBefore = Files

'--- a copy from a zip is used in place of Windows Explorer'
Switch-On $old
$registryOld = Registry

'--- installing'
Start-Process $setup
Box-Says $home1 'it asks and names the folder'
Press 2
Start-Sleep 1
Check ((Registry) -eq $registryOld -and (Files) -eq $filesBefore) 'Cancel changes nothing'
Check ((Waits) -eq $old) 'and the old copy still waits'
Start-Process $setup
Box-Says $home1 'it asks again'
$clock = [Diagnostics.Stopwatch]::StartNew()
Press 100
Box-Says $old 'it is installed and says that the old copy can go'
"installing took $($clock.ElapsedMilliseconds) ms"
Check ((Hash $installed) -eq (Hash $setup)) 'what is installed is the same program'
Check (((Get-ChildItem $home1 -Name) -join ', ') -eq 'comet.exe, licences.txt') "nothing else is there: $((Get-ChildItem $home1 -Name) -join ', ')"
Check (Test-Path $old) 'the old copy is still there'
Check ((Command) -eq "`"$installed`" --folder `"%1`"") "Windows now names the installed one: $(Command)"
Check ((Registry) -notlike "*$old*") 'and the old one nowhere'
Until { (Waits) -eq $installed } 'the installed one waits beside the clock'
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$menu\Comet.lnk")
Check ($link.TargetPath -eq $installed) "the Start menu leads to it: $($link.TargetPath)"
$is = Get-ItemProperty $entry
Check ($is.DisplayName -eq 'Comet' -and $is.DisplayVersion -and $is.EstimatedSize -gt 1000) "Installed apps: $($is.DisplayName) $($is.DisplayVersion), $($is.EstimatedSize) KB"
$version = $is.DisplayVersion
Press 2
Start-Process "$menu\Comet.lnk"
Installed-Window 'the Start menu opens it'

'--- a failure halfway'
# Now as if an older one were installed, which is not the same file.
Set-ItemProperty $entry DisplayVersion '0.8.1'
$registryNow = Registry
$held = [IO.File]::Open($installed, 'Open', 'Read', 'Read')
$before = Files
Start-Process $setup
Box-Says '0.8.1' 'it says which version it replaces'
Press 100
Box-Says 'not installed' 'it says that it did not work'
Check ((Files) -eq $before) 'every file is as it was'
Check ((Registry) -eq $registryNow) 'and the registry too'
Until { (Waits) -eq $installed } 'the one that was there waits again'
Press 2
$held.Dispose()
Start-Process $installed
Installed-Window 'and it still works'

'--- a newer one over it, while two windows are open'
Start-Process $installed
Installed-Window 'a second window opens' 2
Get-CimInstance Win32_Process -Filter "Name='comet.exe'" | Where-Object ExecutablePath -eq $installed | ForEach-Object { "    $($_.ProcessId) $($_.CommandLine)" }
Start-Process $setup
Box-Says 'will be closed' 'it says that open windows close'
Press 100
Box-Says "Comet $version is installed" 'it is installed'
Check ((Get-ItemProperty $entry).DisplayVersion -eq $version) 'with the new number'
Check ((Hash $installed) -eq (Hash $setup) -and -not (Test-Path "$home1\comet-new.exe")) 'and nothing is left of installing'
Until { (Waits) -eq $installed } 'the new one waits'
Press 100
Installed-Window 'and opens from the box'
Set-ItemProperty $entry DisplayVersion '99.0.0'
Start-Process $setup
Box-Says '99.0.0' 'going back to an older one is asked in other words'
Press 2
Set-ItemProperty $entry DisplayVersion $version

'--- removing'
$before = Files
$registryNow = Registry
Remove-It
Box-Says 'Remove Comet' 'it asks first'
Press 2
Start-Sleep 1
Check ((Files) -eq $before -and (Registry) -eq $registryNow) 'Cancel changes nothing'
Installed-Window 'and the window is still open'
[Native.Box]::WinE()
Installed-Window 'Win+E opens the installed one' 2
# It is noted that Win+E works.
Until { (Registry) -like '*WinE*' } 'and that is noted'
$registryNow = Registry
$notes = "$local\Comet\crashes.txt"

'--- something in the right-click menu goes on'
$held = Start-Menu
Remove-It
Box-Says 'Remove Comet' 'it asks'
Press 100
Box-Says 'right-click menu is still running' 'it does not end that without asking'
Check (-not $held.HasExited) 'and it still runs'
Press 2
Box-Says 'was not removed' 'with a no, Comet stays'
[Native.Box]::WinE()
Installed-Window 'Win+E opens it while the message is there'
Get-Process comet | Where-Object { $_.Path -eq $installed -and $_.MainWindowTitle -like '* - Comet' } | ForEach-Object { $_.CloseMainWindow() | Out-Null }
Installed-Window 'its window closes' 0
$text = Get-Content $notes -Raw
$text
Check ($text -match 'installer \| removing \| after \d+ s; runs: \[Menu for \d+ s\]; win\+e: the installed one, seen to work;' -and $text -notmatch '[A-Z]:\\') 'it is noted, without paths'
Check (-not $held.HasExited) 'and what runs is left alone'
Check ((Files) -eq $before) 'every file is as it was'
Check ((Registry) -eq $registryNow) "and the registry too: $(Differs $registryNow (Registry))"
Until { (Waits) -eq $installed } 'it waits beside the clock again'
Press 2
[Native.Box]::WinE()
Installed-Window 'Win+E still opens it'
$held.StandardInput.Close()

'--- a window that does not close'
# Held still, it does not answer, like one that is busy.
$window = Get-Process comet | Where-Object { $_.Path -eq $installed -and $_.MainWindowTitle -like '* - Comet' }
[Native.Box]::NtSuspendProcess($window.Handle) | Out-Null
Remove-It
Box-Says 'Remove Comet' 'it asks'
Press 100
Box-Says 'window of Comet is still open' 'it says what still runs'
Check ((Files) -eq $before -and (Registry) -eq $registryNow) "nothing has changed: $(Differs $before (Files)) $(Differs $registryNow (Registry))"
Until { (Waits) -eq $installed } 'it waits beside the clock again'
# Everything of ours that begins or ends within some seconds after the keys, however short it is there.
function Press-WinE($seconds) {
    $known = @{}
    Get-Process comet -ErrorAction Ignore | ForEach-Object { $known[$_.Id] = $_.MainWindowTitle }
    $front = [Native.Mouse]::GetForegroundWindow()
    $said = @("in front: $(if ($front -eq $window.MainWindowHandle) { 'the one held still' } else { (Get-Process | Where-Object MainWindowHandle -EQ $front | ForEach-Object { "$($_.Name) '$($_.MainWindowTitle)'" }) -join ' ' })")
    $clock = [Diagnostics.Stopwatch]::StartNew()
    [Native.Box]::WinE()
    while ($clock.Elapsed.TotalSeconds -lt $seconds) {
        $now = @{}
        Get-Process comet -ErrorAction Ignore | ForEach-Object { $now[$_.Id] = $_.MainWindowTitle }
        foreach ($id in $now.Keys) { if ($known[$id] -ne $now[$id]) { $said += "$($clock.ElapsedMilliseconds) ms: $id is '$($now[$id])'" } }
        foreach ($id in $known.Keys) { if (-not $now.ContainsKey($id)) { $said += "$($clock.ElapsedMilliseconds) ms: $id has ended" } }
        $known = $now
        $pulse.at = [DateTime]::UtcNow
        Start-Sleep -Milliseconds 10
    }
    $said | ForEach-Object { "    $_" }
    "    folders of Windows Explorer: $(@($explorer.Windows()).Count); the entry: $((Get-ItemProperty 'HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command' -ErrorAction Ignore).'(default)')"
}
foreach ($round in 1..3) {
    if ($round -gt 1) {
        Remove-It
        Box-Says 'Remove Comet' 'it asks'
        Press 100
        Box-Says 'window of Comet is still open' 'it says what still runs'
    }
    Get-CimInstance Win32_Process -Filter "Name='comet.exe'" | ForEach-Object { "    $($_.ProcessId) $($_.CommandLine)" }
    $others = @(Get-Process comet | ForEach-Object Id)
    Press-WinE 3
    Until { @(Get-Process comet | Where-Object { $_.Id -notin $others -and $_.MainWindowTitle -like '* - Comet' }).Count -eq 1 } 'Win+E opens another one while the message is there'
    Get-Process comet | Where-Object { $_.Id -notin $others } | ForEach-Object { $_.CloseMainWindow() | Out-Null }
    Press 2
    Until { @(Get-Process comet | Where-Object { $_.Id -notin $others }).Count -eq 0 } 'that one closes'
    Press-WinE 3
    Until { @(Get-Process comet | Where-Object { $_.Id -notin $others -and $_.MainWindowTitle -like '* - Comet' }).Count -eq 1 } 'and after the message is closed'
    if ($round -lt 3) {
        Press-WinE 3
        Get-Process comet | Where-Object { $_.Id -notin $others } | ForEach-Object { $_.CloseMainWindow() | Out-Null }
        Until { @(Get-Process comet | Where-Object { $_.Id -notin $others }).Count -eq 0 } 'all of these close'
    }
}
[Native.Box]::NtResumeProcess($window.Handle) | Out-Null
Check ((Get-Content $notes -Raw) -match 'removing \| after \d+ s; runs: \[[^\]]*Window for \d+ s[^\]]*\]; win\+e: the installed one, seen to work;') 'it is noted too'
$held = Start-Menu
# Also while Win+E is caught nothing may be left. A window that is opened tells the program that waits.
Set-ItemProperty HKCU:\Software\Comet Catch 1 -Type DWord
Start-Process $installed
Start-Sleep 3
Remove-It
Box-Says 'Remove Comet' 'it asks again'
Press 100
Box-Says 'right-click menu is still running' 'and once more about the menu'
Press 100
Box-Says "$local\Comet" 'it is removed and says where the settings are'
Check ((Registry) -eq $registryBefore) "the registry is as it was before: $(@(Compare-Object ($registryBefore -split "`n") ((Registry) -split "`n")) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject)" })"
Check ((Files) -eq $filesBefore) "and so are all files: $(Differs $filesBefore (Files))"
Check (Test-Path "$local\Comet\settings.txt") 'the settings are still there'
Check (-not (Waits)) 'nothing waits any more'
Check (Test-Path $old) 'the copy from the zip was never touched'
Check $held.HasExited 'the process for the menu has ended'
Press 2
Explorer-Is-Back

'--- removing with the settings'
Start-Process $setup
Box-Says $home1 'installing once more'
Press 100
Box-Says "Comet $version is installed" 'it is installed'
Press 2
'mine' | Set-Content "$local\Comet\mine.txt"
Remove-It
Box-Says 'Remove Comet' 'it asks'
[Native.Mouse]::PostMessageW((Box), 0x471, 1, 0) | Out-Null
Start-Sleep -Milliseconds 500
Shot 'install-ticked'
Press 100
Box-Says 'Comet is removed' 'it is removed'
Press 2
Check (((Get-ChildItem "$local\Comet" -Name) -join ', ') -eq 'mine.txt') "only what is not ours is left: $((Get-ChildItem "$local\Comet" -Name) -join ', ')"
Check ((Registry) -eq $registryBefore -and (Files) -eq $filesBefore) "everything else is as it was before: $(Differs $filesBefore (Files)) $(Differs $registryBefore (Registry))"
Remove-Item "$local\Comet" -Recurse
Remove-Item 'HKCU:\Software\Classes\Drive\shell' -Recurse

'--- another program stood in for Windows Explorer before, and is gone when Comet is removed'
$other = "$root\other.exe"
Copy-Item "$env:SystemRoot\System32\where.exe" $other
$winE = 'HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow\command'
New-Item $winE -Force | Out-Null
Set-Item -LiteralPath $winE "`"$other`""
New-ItemProperty -LiteralPath $winE DelegateExecute -Value '' | Out-Null
foreach ($kind in 'Directory', 'Drive') {
    New-Item "HKCU:\Software\Classes\$kind\shell\other\command" -Force | Out-Null
    Set-Item -LiteralPath "HKCU:\Software\Classes\$kind\shell\other\command" "`"$other`" `"%1`""
    Set-Item -LiteralPath "HKCU:\Software\Classes\$kind\shell" 'other'
}
# A shortcut that Windows made for an old copy.
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$menu\Comet.lnk")
$link.TargetPath = $old
$link.Save()
Start-Process $setup
Box-Says $home1 'installing'
Press 100
Box-Says "Comet $version is installed" 'it is installed'
Check ((Said) -notlike '*not in the Start menu*') "and in the Start menu: $(Said)"
$link = (New-Object -ComObject WScript.Shell).CreateShortcut("$menu\Comet.lnk")
Check ($link.TargetPath -eq $installed) "the old shortcut leads to it now: $($link.TargetPath)"
Press 2
Switch-On $installed
[Native.Box]::WinE()
Installed-Window 'Win+E opens the installed one'
Remove-Item $other
Remove-It
Box-Says 'Remove Comet' 'it asks'
Press 100
Box-Says 'Comet is removed' 'it is removed'
Press 2
$is = Get-ItemProperty $winE -ErrorAction Ignore
Check ($null -eq $is.'(default)' -and $null -eq $is.DelegateExecute) "nothing of the other one is put back for Win+E: $is"
Check (-not (Test-Path "$menu\Comet.lnk")) 'the shortcut is gone'
Explorer-Is-Back
foreach ($key in 'Directory\shell', 'Drive\shell', 'CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}') { Remove-Item -LiteralPath "HKCU:\Software\Classes\$key" -Recurse -ErrorAction Ignore }
Remove-Item "$local\Comet" -Recurse -ErrorAction Ignore

. "$PSScriptRoot/files-plain.ps1"
