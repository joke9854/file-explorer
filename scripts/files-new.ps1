# New files: a text, and what programs have registered for the menu "New". Loaded by files-menu.ps1. The three kinds of its own are written
# for this account and taken away again, and only on GitHub's machines.
Right 'empty' 'for a new text'
Choose 'New'
Start-Sleep 1
Shot 'menu-new-kinds'
Choose 'Text document'
Start-Sleep 1
Shot 'menu-new-text'
Check (Test-Path "$play\New text document.txt") 'a new text is there, and its name is open'
Send 'written{ENTER}'
Until { Test-Path "$play\written.txt" } 'typing gives it a name and leaves its extension'
Check ((Get-Item "$play\written.txt").Length -eq 0) 'it is empty'
Start-Sleep -Milliseconds 800
Send '^z'
Send '^z'
Same $play $all 'undone'
Start-Sleep 1
if ($env:GITHUB_ACTIONS) {
    $classes = 'HKCU:\Software\Classes'
    'like this one' | Set-Content "$root\template.cometb" -NoNewline
    foreach ($kind in @(
            @('cometa', 'Comet A', 'Data', 'fixed words'), @('cometb', 'Comet B', 'FileName', "$root\template.cometb"),
            @('cometc', 'Comet C', 'Command', 'notepad.exe "%1"'), @('cometd', 'Comet D', 'FileName', "$root\not there.cometd"))) {
        $key = "$classes\.$($kind[0])\ShellNew"
        New-Item $key -Force | Out-Null
        Set-ItemProperty $key MenuText $kind[1]
        Set-ItemProperty $key ItemName "New $($kind[1])"
        Set-ItemProperty $key $kind[2] $kind[3]
    }
    foreach ($one in @('Comet A', 'cometa', 'fixed words'), @('Comet B', 'cometb', 'like this one')) {
        Right 'empty' "for $($one[0])"
        Choose 'New'
        Start-Sleep 1
        Check (-not (Names | Where-Object { $_ -in 'Comet C', 'Comet D' })) 'what starts a program or has lost its template is not offered'
        Choose $one[0]
        Start-Sleep 1
        Send '{ENTER}'
        $new = "$play\New $($one[0]).$($one[1])"
        Until { Test-Path $new } "$($one[0]) is made"
        Check ((Get-Content $new -Raw) -eq $one[2]) "and has in it what was registered: $(Get-Content $new -Raw)"
        Start-Sleep -Milliseconds 500
        Undo 'and undone'
    }
    Remove-Item "$root\template.cometb"
    foreach ($end in 'cometa', 'cometb', 'cometc', 'cometd') { Remove-Item "$classes\.$end" -Recurse }
}
# The same with the button.
Click 52 97
Start-Sleep 1
Send '{DOWN}{DOWN}{ENTER}'
Start-Sleep 1
Send 'by button{ENTER}'
Until { Test-Path "$play\by button.txt" } 'a new text with the button'
Start-Sleep -Milliseconds 800
Send '^z'
Send '^z'
Same $play $all 'all is as it was'
Start-Sleep 1
