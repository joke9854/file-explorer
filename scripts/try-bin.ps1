# Part of `try.ps1`: how the page of the Recycle Bin looks, and how fast it opens. It only looks, and at one that is made up here, on a letter
# that stands for a folder. What changes files is tested by `files-bin.ps1`.
$wrongBefore = $wrong
$wrong = [Collections.Generic.List[string]]::new()
$settingsBefore = Get-Content $settings -Raw
$lookBefore = $env:FILE_EXPLORER_LOOK
$pulse.at = [DateTime]::UtcNow; $pulse.step = 'making a Recycle Bin'
$person = [Security.Principal.WindowsIdentity]::GetCurrent().User.Value
# The same files under other names lie in it as Windows puts them there: `$R` is the file and `$I` the note about it.
function New-Bin($name, $count, $photo) {
    $there = New-Item -ItemType Directory "$root/$name/`$Recycle.Bin/$person"
    $first = 'Colosseum at night with friends and family.jpg', 'Report final version 3.docx', 'Old drafts', 'notes.txt', 'Report final version 3.docx', 'Song.mp3', 'Prices.xlsx'
    foreach ($n in 0..($count - 1)) {
        $was = if ($n -lt $first.Count) { "B:\Work\$($first[$n])" } else { "B:\Folder $($n % 40)\File number $n.txt" }
        $rest = "$($n.ToString('000000'))$([IO.Path]::GetExtension($was))"
        $file = "$there\`$R$rest"
        if ($n -eq 2) { New-Item -ItemType Directory $file | Out-Null; 'x' | Set-Content "$file\a.txt" }
        elseif ($n -eq 0) { [IO.File]::Copy($photo, $file) }
        else { [IO.File]::WriteAllText($file, "This is what $was says.") }
        $out = [IO.BinaryWriter]::new([IO.File]::Create("$there\`$I$rest"))
        $out.Write([long]2); $out.Write([long](1000 * ($n + 1))); $out.Write([DateTimeOffset]::new(2026, 12, 24, 12, 0, 0, [TimeSpan]::Zero).AddHours(-$n).ToFileTime())
        $out.Write([int]($was.Length + 1)); $out.Write([Text.Encoding]::Unicode.GetBytes("$was`0"))
        $out.Dispose()
    }
}
[Scenes]::Nature("$root/colosseum.jpg", $jpeg, 1200, 900)
New-Bin 'bin-few' 60 "$root/colosseum.jpg"
New-Bin 'bin-many' 10000 "$root/colosseum.jpg"
function Seen-As($name) { subst B: /D 2>$null | Out-Null; subst B: (Get-Item "$root/$name").FullName }
$env:FILE_EXPLORER_TEST_BIN = 'B:\'
function Start-Bin {
    "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nstart tabs`nshown 0`ntab 0.5 0`npane list deleted down - - - - :bin`n" | Set-Content $settings -NoNewline
    Start-App ''
}
try {
    Seen-As 'bin-few'
    # Something that another program left there without a note, and a note whose file is gone.
    'x' | Set-Content "$root/bin-few/`$Recycle.Bin/$person/`$RABCDEF.txt"
    'bad' | Set-Content "$root/bin-few/`$Recycle.Bin/$person/`$IGONE12.txt"
    # Lists of folders tell the times of folders in them late, so each is asked for its own.
    $all = { @(Get-ChildItem "$root/bin-few" -Recurse -Force | ForEach-Object { $i = Get-Item -LiteralPath $_.FullName -Force; "$($i.FullName) $($i.Length) $($i.LastWriteTimeUtc.Ticks)" }) }
    $before = & $all
    foreach ($way in @('dark', 'en'), @('light', 'it')) {
        $env:FILE_EXPLORER_LOOK, $env:FILE_EXPLORER_TEST_LANGUAGE = $way
        Start-Bin
        Expect $(if ($way[1] -eq 'it') { 'Cestino' } else { 'Recycle Bin' }) 'the page of the Recycle Bin'
        Start-Sleep 1
        Shot "bin-$($way[0])"
        Send 'col'
        Send '%p'
        Start-Sleep 3
        Shot "bin-$($way[0])-preview"
        Send '%p'
        Click 789 677
        Start-Sleep 2
        Shot "bin-$($way[0])-grid"
        Stop-App "the page, $way"
    }
    # Tabs and panes in the usual folders have the icons of the sidebar, in each style. Only looked at: nothing is opened in them.
    Remove-Item env:FILE_EXPLORER_TEST_LANGUAGE
    $line = { param($folder) "pane list name up - - - - $env:USERPROFILE\$folder`n" }
    foreach ($scale in 100, 125) {
        if ($scale -eq 125) { [Native.Screen]::SystemParametersInfoW(0x9F, 1, 0, 1) | Out-Null; Start-Sleep 2 }
        foreach ($style in 'full', 'lines', 'one') {
            foreach ($look in 'dark', 'light') {
                $env:FILE_EXPLORER_LOOK = $look
                "file-explorer settings 1`nwindow 4 4 1000 700 $(96 * $scale / 100) normal`nstart tabs`nplaces $style`nshown 0`ntab 0.5 1`n$(& $line 'Downloads')$(& $line 'Pictures')tab 0.5 0`npane list deleted down - - - - :bin`ntab 0.5 0`n$(& $line 'Music')tab 0.5 0`n$(& $line '')" | Set-Content $settings -NoNewline
                Start-App ''
                # The second pane is the active one.
                Expect 'Pictures' 'two panes in usual folders'
                Start-Sleep 1
                Shot "places-$style-$look-$scale"
                Stop-App "the icons of places, $style $look $scale"
            }
        }
    }
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
    Start-Sleep 2
    $env:FILE_EXPLORER_LOOK = 'dark'
    $other = @(Compare-Object $before (& $all) | ForEach-Object { "$($_.SideIndicator) $($_.InputObject -replace '.*Recycle.Bin')" })
    Check ($other.Count -eq 0) "looking changes nothing in it $($other -join ', ')"
    # Opening 10,000.
    Seen-As 'bin-many'
    "file-explorer settings 1`nstart tabs`nshown 0`nwindow 4 4 1000 700 96 normal`ntab 0.5 0`npane list deleted down - - - - :bin`n" | Set-Content "$root/bin.txt"
    foreach ($turn in 1..2) { Bench "bench-bin-$turn" '' "--settings `"$root/bin.txt`"" | Tee-Object -Variable report }
    Check ("$report" -match 'items: 10000\s') 'all 10,000 are there'
} finally {
    [Native.Screen]::SystemParametersInfoW(0x9F, 0, 0, 1) | Out-Null
    subst B: /D
    Remove-Item env:FILE_EXPLORER_TEST_BIN, env:FILE_EXPLORER_TEST_LANGUAGE -ErrorAction Ignore
    $env:FILE_EXPLORER_LOOK = $lookBefore
    $settingsBefore | Set-Content $settings -NoNewline
}
$wrongBin = $wrong
$wrong = $wrongBefore
