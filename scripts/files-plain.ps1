# Things that belong to an administrator, tried by somebody who is none. Loaded by files-system.ps1 at its end, and only on GitHub's
# machines: it makes an account for this and takes it away again. Here nobody can answer the question of Windows for a password, because
# it lies on a screen of its own. So Windows is told to answer it with no, as if somebody had pressed "No" there.
if (-not $env:GITHUB_ACTIONS) { return }
$plain = "comet-plain"
$place = "$env:SystemDrive\file-explorer-plain-$PID"
$policy = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System'
$asksUser = (Get-ItemProperty $policy -ErrorAction Ignore).ConsentPromptBehaviorUser
"UAC: on $((Get-ItemProperty $policy).EnableLUA), for people $asksUser"
function Say-Dialogs {
    foreach ($d in Dialogs) {
        $any = [Windows.Automation.Condition]::TrueCondition
        "a window: $($d.Current.ClassName) '$($d.Current.Name)': " + ((@($d.FindAll('Descendants', $any)) | ForEach-Object { $_.Current.Name } | Where-Object { $_ }) -join ' | ')
    }
}
# Presses the button with exactly this name, if there is one, in whatever way it can be pressed.
function Press-Named($name) {
    $is = [Windows.Automation.PropertyCondition]::new([Windows.Automation.AutomationElement]::NameProperty, $name)
    foreach ($d in Dialogs) {
        foreach ($e in @($d.FindAll('Descendants', $is))) {
            try {
                $pattern = $null
                if ($e.TryGetCurrentPattern([Windows.Automation.InvokePattern]::Pattern, [ref]$pattern)) { $pattern.Invoke(); "    pressed $name"; return }
                $r = $e.Current.BoundingRectangle
                if ($r.IsEmpty) { continue }
                [Native.Mouse]::SetCursorPos([int]($r.X + $r.Width / 2), [int]($r.Y + $r.Height / 2)) | Out-Null
                Start-Sleep -Milliseconds 100
                Button 2; Button 4
                "    clicked $name"
                return
            } catch { "    $name`: $_" }
        }
    }
}
$plainSettings = $settings
try {
    $word = "Aa1!$([Guid]::NewGuid())"
    $secret = ConvertTo-SecureString $word -AsPlainText -Force
    New-LocalUser $plain -Password $secret -AccountNeverExpires | Out-Null
    Add-LocalGroupMember -SID S-1-5-32-545 -Member $plain
    Set-ItemProperty $policy ConsentPromptBehaviorUser 0 -Type DWord
    New-Item -ItemType Directory $place, "$place\closed\folder", "$place\settings" | Out-Null
    'held' | Set-Content "$place\closed\held.txt"
    'inside' | Set-Content "$place\closed\folder\inside.txt"
    Copy-Item $exe "$place\comet.exe"
    icacls $place /inheritance:r /grant:r '*S-1-5-32-544:(OI)(CI)F' '*S-1-5-32-545:(OI)(CI)RX' | Out-Null
    icacls "$place\settings" /grant '*S-1-5-32-545:(OI)(CI)M' | Out-Null
    $settings = "$place\settings\settings.txt"
    "file-explorer settings 1`nlook grid name up first`nspace wide`n" | Set-Content $settings -NoNewline
    $closed = Look "$place\closed"
    $who = [PSCredential]::new("$env:COMPUTERNAME\$plain", $secret)
    $app = Start-Process "$place\comet.exe" "--settings `"$settings`" `"$place\closed`"" -Credential $who -LoadUserProfile -WorkingDirectory $place -PassThru
    foreach ($i in 1..100) { Start-Sleep -Milliseconds 100; $app.Refresh(); if ($app.MainWindowHandle -ne 0) { break } }
    $windows[$app.Id] = $app.MainWindowHandle
    [Native.Mouse]::MoveWindow((Window), 4, 4, 1000, 700, $true) | Out-Null
    Start-Sleep 2
    Expect 'closed' 'somebody without rights starts it'
    foreach ($what in 'deleting', 'renaming', 'a new folder') {
        foreach ($answer in 'Cancel', 'Continue') {
            Expect 'closed' "$what, before $answer"
            Send 'held'
            switch ($what) {
                'deleting' { Send '{DEL}' }
                'renaming' { Send '{F2}'; Send 'other'; Send '{ENTER}' }
                'a new folder' { Send '^+n' }
            }
            Asked "$what asks for an administrator"
            Say-Dialogs
            Shot "plain-$($what -replace ' ', '-')-$answer"
            Answer $answer "$what`: $answer"
            Start-Sleep 3
            Say-Dialogs
            Shot "plain-$($what -replace ' ', '-')-$answer-after"
            # Because of the setting above, Windows then says in a box of its own that the program is blocked. Only "Close" there ends that,
            # and Windows may ask the first question once more.
            foreach ($i in 1..6) {
                if (-not @(Dialogs).Count) { break }
                foreach ($word in 'Close', 'Cancel') { Press-Named $word }
                Start-Sleep 1
            }
            Check (@(Dialogs).Count -eq 0) "$what`: no window stays after $answer"
            Check ((Look "$place\closed") -eq $closed) "$what`: nothing has changed after $answer"
            Send '{ESC}'
            Start-Sleep 1
        }
    }
    Stop-App 'without rights'
} finally {
    if ($app -and -not $app.HasExited) { $app.Kill(); $app.WaitForExit(3000) | Out-Null }
    $settings = $plainSettings
    if ($null -eq $asksUser) { Remove-ItemProperty $policy ConsentPromptBehaviorUser -ErrorAction Ignore }
    else { Set-ItemProperty $policy ConsentPromptBehaviorUser $asksUser -Type DWord }
    Get-Process -IncludeUserName -ErrorAction Ignore | Where-Object UserName -like "*\$plain" | Stop-Process -Force -ErrorAction Ignore
    Remove-LocalUser $plain -ErrorAction Ignore
    Remove-Item $place -Recurse -Force -ErrorAction Ignore
}
