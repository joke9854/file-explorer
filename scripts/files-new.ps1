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

# Two files in a new folder, which is named after both and keeps the name that is typed. One Ctrl+Z undoes all of it.
'one' | Set-Content "$play\zz trip 1.txt"
'two' | Set-Content "$play\zz trip 2.txt"
$with = Look $play
foreach ($way in 'F7', 'the menu') {
    Start-Sleep 2
    Send 'zz trip 1'
    Start-Sleep 2
    Send '+{RIGHT}'
    if ($way -eq 'F7') { Send '{F7}' } else {
        Press 0x5D
        Start-Sleep 1
        Shot 'menu-enclose'
        Choose 'Put in a new folder'
    }
    Until { (Test-Path "$play\zz trip\zz trip 1.txt") -and (Test-Path "$play\zz trip\zz trip 2.txt") } "$way puts both in a new folder"
    Start-Sleep 1
    Shot 'enclosed'
    Send 'zz June{ENTER}'
    Until { Test-Path "$play\zz June\zz trip 2.txt" } "$way, and typing gives it another name"
    Check (-not (Test-Path "$play\zz trip")) "$way, the folder is there once"
    Start-Sleep 1
    Send '^z'
    Until { (Look $play) -eq $with } "$way, one Ctrl+Z undoes all of it"
}
Start-Sleep 1
Send '^y'
Until { Test-Path "$play\zz June\zz trip 1.txt" } 'and Ctrl+Y does it again'
Start-Sleep 1
Send '^z'
Same $play $with 'undone once more'
Remove-Item "$play\zz trip ?.txt"
Same $play $all 'all is as it was after that'
Start-Sleep 1

# Files from the internet. The menu offers to take their mark off, and says how many of the selected ones have it.
$mark = "[ZoneTransfer]`r`nZoneId=3`r`nHostUrl=https://example.com/a.zip`r`n"
foreach ($n in 1..3) { "zone $n" | Set-Content "$play\zz zone $n.txt" }
foreach ($n in 1, 2) { [IO.File]::WriteAllText("$play\zz zone ${n}.txt:Zone.Identifier", $mark) }
function Marks { ((1..3 | ForEach-Object { try { [IO.File]::ReadAllText("$play\zz zone ${_}.txt:Zone.Identifier") -eq $mark } catch { 'none' } }) -join ' ') }
function Zones { Get-ChildItem "$play\zz zone ?.txt" | ForEach-Object { "$($_.Name) $($_.Length) $($_.LastWriteTimeUtc.Ticks) $($_.Attributes)" } }
$with = (Zones) -join "`n"
Check ((Marks) -eq 'True True none') "two of three files have the mark: $(Marks)"
Start-Sleep 2
foreach ($case in @(2, 'none True none', 'Unblock'), @(3, 'none none none', 'Unblock 2 files')) {
    Send 'zz zone 1'
    Start-Sleep 2
    # The second time all three.
    if ($case[0] -eq 3) { Send '+{RIGHT}'; Send '+{RIGHT}' }
    Press 0x5D
    Start-Sleep 1
    Shot "menu-unblock-$($case[0])"
    Choose $case[2]
    Until { (Marks) -eq $case[1] } "'$($case[2])' takes the mark off: $(Marks)"
    Shot "unblocked-$($case[0])"
    Check (((Zones) -join "`n") -eq $with) 'and changes nothing else, not even the date'
    Start-Sleep 1
    Send '^z'
    Until { (Marks) -eq 'True True none' } "Ctrl+Z puts it back: $(Marks)"
    Check (((Zones) -join "`n") -eq $with) 'and changes nothing else either'
    Start-Sleep 1
}
Send 'zz zone 3'
Start-Sleep 2
Press 0x5D
Start-Sleep 2
Check (-not (Names | Where-Object { $_ -like 'Unblock*' })) 'nothing to unblock is offered for a file without the mark'
Press 0x1B
Remove-Item "$play\zz zone ?.txt"
Same $play $all 'all is as it was after unblocking'
Start-Sleep 1

# What is on the clipboard and is no file becomes one. The name is open, and nothing is replaced.
Add-Type -AssemblyName System.Drawing
$words = "Grüße, 漢字 🙂`r`nsecond line"
$picture = [Drawing.Bitmap]::new(300, 200)
for ($x = 0; $x -lt 300; $x++) { $picture.SetPixel($x, 100, [Drawing.Color]::FromArgb(255, 200, 30)) }
Click 700 640
foreach ($what in 'text', 'picture') {
    Start-Sleep 1
    if ($what -eq 'text') { [Windows.Forms.Clipboard]::SetText($words) } else { [Windows.Forms.Clipboard]::SetImage($picture) }
    Start-Sleep 1
    Send '^v'
    $kind = @{ text = '*.txt'; picture = '*.png' }[$what]
    $start = @{ text = 'Text 20'; picture = 'Picture 20' }[$what]
    Until { @(Get-ChildItem $play -Filter "$start$kind").Count -eq 1 } "a $what is pasted as a file"
    Start-Sleep 1
    Shot "pasted-$what"
    Send "pasted $what{ENTER}"
    $new = "$play\pasted $what$($kind.Substring(1))"
    Until { Test-Path $new } "and gets its name"
    if ($what -eq 'text') {
        $bytes = [IO.File]::ReadAllBytes($new)
        Check ([Text.Encoding]::UTF8.GetString($bytes) -ceq $words -and $bytes[0] -ne 0xEF) 'with all of the text in UTF-8'
    } else {
        $is = [Drawing.Bitmap]::new($new)
        Check ($is.Width -eq 300 -and $is.Height -eq 200 -and $is.GetPixel(7, 100).ToArgb() -eq $picture.GetPixel(7, 100).ToArgb()) 'with the same picture'
        $is.Dispose()
    }
    Start-Sleep 1
    Send '^z'
    Send '^z'
    Same $play $all "the $what is undone"
}
# In a name that is being typed a text stays a text.
[Windows.Forms.Clipboard]::SetText('typed')
Send 'apple'
Start-Sleep 2
Send '{F2}'
Send '^v'
Start-Sleep 1
Send '{ESC}'
Same $play $all 'a text pasted into a name makes no file'
[Windows.Forms.Clipboard]::Clear()
$picture.Dispose()
Start-Sleep 1
