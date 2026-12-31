# What the scripts share that change files in the real window.
. "$PSScriptRoot/window.ps1"
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes

# Every file with its contents, so that a lost, changed or moved one is noticed.
function Look($folder) {
    $options = [IO.EnumerationOptions]@{ RecurseSubdirectories = $true; AttributesToSkip = 'ReparsePoint' }
    @([IO.Directory]::GetFileSystemEntries($folder, '*', $options) | Sort-Object | ForEach-Object {
        $text = if ([IO.File]::Exists($_)) { (Get-FileHash $_).Hash }
        "$($_.Substring($folder.Length)) $text"
    }) -join "`n"
}
Add-Type -Namespace Native -Name Under -MemberDefinition '
[DllImport("user32.dll")] public static extern bool GetCursorPos(out long place);
[DllImport("user32.dll")] public static extern IntPtr WindowFromPoint(long place);
[DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr window, out uint process);'
# Beside the window lies the console in which GitHub runs this job, and a click there stops all of it.
function Button($flag) {
    if ($flag -in 2, 8, 0x20) {
        # Both halves of the place in one number, as Windows hands it over.
        [long] $p = 0
        [uint32] $under = 0
        [Native.Under]::GetCursorPos([ref]$p) | Out-Null
        [Native.Under]::GetWindowThreadProcessId([Native.Under]::WindowFromPoint($p), [ref]$under) | Out-Null
        $name = (Get-Process -Id $under -ErrorAction Ignore).ProcessName
        if ($name -ne 'comet' -and $under -ne $pulse.partner) { Shot 'beside'; throw "A click at $($p -band 0xFFFFFFFFL), $($p -shr 32) would be on '$name'" }
    }
    [Native.Mouse]::mouse_event($flag, 0, 0, 0, [UIntPtr]::Zero)
}
# The places in the tests of dragging and of the menu are for a window of this size.
function Start-Sized($more) {
    Start-App $more
    [Native.Mouse]::MoveWindow((Window), 4, 4, 1000, 700, $true) | Out-Null
    Start-Sleep -Milliseconds 500
}
# Only ever acts in a folder of this test: the title says where the window is.
function In($folder) {
    $app.Refresh()
    foreach ($i in 1..50) { if (@(Dialogs).Count -eq 0) { break }; Start-Sleep -Milliseconds 100 }
    if ((Title) -ne (Split-Path $folder -Leaf) -or -not $folder.StartsWith($root) -and $folder -ne 'V:\') {
        throw "The window is in '$(Title)' and not in $folder"
    }
}
function Until($condition, $what, $seconds = 10) {
    $pulse.at = [DateTime]::UtcNow; $pulse.step = $what
    $end = (Get-Date).AddSeconds($seconds)
    while ((Get-Date) -lt $end) {
        if (& $condition) { "ok: $what"; return }
        Start-Sleep -Milliseconds 100
    }
    Check $false $what
}
function Same($folder, $was, $what) { Until { (Look $folder) -eq $was } $what }
# What asks something: the windows of Windows itself, which belong to the program or are its own, and our own question.
function Dialogs {
    $A = [Windows.Automation.AutomationElement]
    $mine = [Windows.Automation.PropertyCondition]::new($A::ProcessIdProperty, $app.Id)
    $kind = [Windows.Automation.PropertyCondition]::new($A::ControlTypeProperty, [Windows.Automation.ControlType]::Window)
    $ours = [Native.Mouse]::FindWindowW('FileExplorerQuestion', [NullString]::Value)
    # They may close while they are looked at.
    if ($ours -ne 0) { try { $q = $A::FromHandle($ours); if ($q.Current.ProcessId -eq $app.Id) { $q } } catch { } }
    try { $all = @($A::RootElement.FindAll('Children', $mine)) } catch { return }
    foreach ($w in $all) {
        try {
            if ($w.Current.ClassName -in '#32770', 'OperationStatusWindow') { $w } elseif ($w.Current.ClassName -ne 'FileExplorerQuestion') { @($w.FindAll('Children', $kind) | Where-Object { $_.Current.ClassName -ne 'FileExplorerQuestion' }) }
        } catch { }
    }
}
function Asked($what) {
    Until { @(Dialogs).Count -gt 0 } $what
    Start-Sleep -Milliseconds 500
}
# Presses a button whose text starts like this.
function Answer($text, $what) {
    $end = (Get-Date).AddSeconds(8)
    $any = [Windows.Automation.Condition]::TrueCondition
    while ((Get-Date) -lt $end) {
        $seen = [Collections.Generic.List[string]]::new()
        try {
            foreach ($d in Dialogs) {
                foreach ($e in $d.FindAll('Descendants', $any)) {
                    $pattern = $null
                    if ($e.Current.Name -like "$text*" -and $e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) {
                        $pattern.Invoke()
                        Start-Sleep -Milliseconds 500
                        "ok: $what"
                        return
                    }
                    $seen.Add("$($e.Current.ControlType.ProgrammaticName) '$($e.Current.Name)'")
                }
            }
        } catch { $seen.Add("$_") }
        Start-Sleep -Milliseconds 200
    }
    Check $false "$what, among: $($seen -join ', ')"
}
# Going somewhere without using the clipboard.
function GoToKeeping($folder) {
    Send '^l'
    Send ($folder -replace '[+^%~(){}\[\]]', '{$0}')
    Send '{ENTER}'
    Expect (Split-Path $folder -Leaf) 'go on'
}
