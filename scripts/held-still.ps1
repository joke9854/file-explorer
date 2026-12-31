# What Win+E does while a window that does not answer is in front: one of ours or of another program, with our entry, with that of another
# program and with none. Only on the machines of GitHub, because it writes the entry into the real place. Runs only when a commit message
# contains [look held].
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub' }
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = (Resolve-Path target/release/comet.exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "held-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/settings", "$root/play", out -Force | Out-Null
. "$PSScriptRoot/window.ps1"
Add-Type -Namespace Native -Name Held -MemberDefinition @'
[DllImport("ntdll.dll")] public static extern int NtSuspendProcess(IntPtr process);
[DllImport("ntdll.dll")] public static extern int NtResumeProcess(IntPtr process);
[DllImport("user32.dll")] static extern void keybd_event(byte key, byte code, uint what, UIntPtr extra);
public static void Win(byte with) { keybd_event(0x5B, 0, 0, UIntPtr.Zero); keybd_event(with, 0, 0, UIntPtr.Zero); keybd_event(with, 0, 2, UIntPtr.Zero); keybd_event(0x5B, 0, 2, UIntPtr.Zero); }
'@
$class = 'HKCU:\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}'
$explorer = New-Object -ComObject Shell.Application
function Folders { @($explorer.Windows()).Count }
function Others { @(Get-CimInstance Win32_Process -Filter "Name='comet.exe' OR Name='charmap.exe'" | Where-Object { $_.ProcessId -ne $held.Id }) }
# What comes within some seconds.
function Watch($what, $seconds) {
    $clock = [Diagnostics.Stopwatch]::StartNew()
    $folders = Folders
    do {
        $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
        $all = Others
        $new = (Folders) - $folders
        if ($all -or $new -gt 0) { break }
        Start-Sleep -Milliseconds 100
    } while ($clock.Elapsed.TotalSeconds -lt $seconds)
    $took = $clock.ElapsedMilliseconds
    if ($all) { Start-Sleep 1 }
    $titles = @($all | ForEach-Object { "$($_.Name) '$((Get-Process -Id $_.ProcessId -ErrorAction Ignore).MainWindowTitle)'" }) -join ', '
    "    $what`: $(if ($all) { $titles } elseif ($new -gt 0) { 'Windows Explorer' } else { 'NOTHING' }) after $took ms"
}
function Clear-Up {
    Others | ForEach-Object { Stop-Process -Id $_.ProcessId -Force -ErrorAction Ignore }
    @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    Start-Sleep 1
}
function Entry($entry) {
    Remove-Item $class -Recurse -ErrorAction Ignore
    if ($entry -eq 'none') { return }
    New-Item "$class\shell\opennewwindow\command" -Force | Out-Null
    $command = if ($entry -eq 'ours') { "`"$exe`" --win-e" } else { "`"$env:SystemRoot\System32\charmap.exe`"" }
    New-ItemProperty "$class\shell\opennewwindow\command" '(default)' -Value $command -Force | Out-Null
    New-ItemProperty "$class\shell\opennewwindow\command" DelegateExecute -Value '' -Force | Out-Null
}
# Held still for a second it made no difference (run of b05973b): Win+E opened ours, another program and Windows Explorer.
# Here it is held until Windows says that it does not answer, and Win+E comes a second time soon after the first.
foreach ($entry in 'ours', 'another program', 'none') {
    Entry $entry
    foreach ($front in 'answers', 'does not answer') {
        $pulse.at = [DateTime]::UtcNow
        $held = Start-Process $exe "--settings `"$settings`" `"$root/play`"" -PassThru
        Start-Sleep 3
        $held.Refresh()
        $window = $held.MainWindowHandle
        [Native.Mouse]::SetForegroundWindow($window) | Out-Null
        Start-Sleep 1
        if ($front -ne 'answers') {
            [Native.Held]::NtSuspendProcess($held.Handle) | Out-Null
            # As removing does it.
            [Native.Mouse]::PostMessageW($window, 0x10, 0, 0) | Out-Null
            foreach ($i in 1..16) { $pulse.at = [DateTime]::UtcNow; Start-Sleep 1 }
        }
        "--- entry: $entry; the window in front $front; in front: $([Native.Mouse]::GetForegroundWindow() -eq $window)"
        [Native.Held]::Win(0x45)
        Watch 'Win+E for the first time' 8
        Clear-Up
        foreach ($wait in 100, 1000, 1000, 3000, 6000) {
            [Native.Held]::Win(0x45)
            Watch 'Win+E' 8
            Shot "held-$entry-$front-$wait"
            Others | ForEach-Object { (Get-Process -Id $_.ProcessId).CloseMainWindow() | Out-Null }
            @($explorer.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
            $clock = [Diagnostics.Stopwatch]::StartNew()
            while ((@(Others).Count -or (Folders)) -and $clock.Elapsed.TotalSeconds -lt 5) { Start-Sleep -Milliseconds 20 }
            Start-Sleep -Milliseconds $wait
            "    all closed, and $wait ms later the window in front is $(if ([Native.Mouse]::GetForegroundWindow() -eq $window) { 'the first one' } else { 'another one' })"
            [Native.Held]::Win(0x45)
            Watch "Win+E $wait ms after the one before was closed" 8
            [Native.Held]::Win(0x45)
            Watch 'and once more' 3
            Clear-Up
        }
        [Native.Held]::NtResumeProcess($held.Handle) | Out-Null
        Stop-Process -Id $held.Id -Force -ErrorAction Ignore
        Start-Sleep 1
    }
}
Remove-Item $class -Recurse -ErrorAction Ignore
