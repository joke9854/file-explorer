# How the step into a folder and pictures that come during it behave when the files are drawn again more or less often.
# Runs only when a commit message contains [look pictures]. Everything is made in a new temporary folder.
$ErrorActionPreference = 'Stop'
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = (Resolve-Path target/release/comet.exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "pictures-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/small", "$root/moves/a folder", out -Force | Out-Null
. ./scripts/scenes.ps1
# Some of these machines have the animations of Windows turned off, and then nothing moves in Comet either.
Add-Type -Namespace Native -Name Screen -MemberDefinition '[DllImport("user32.dll")] public static extern bool SystemParametersInfoW(uint what, int number, IntPtr nothing, uint how);'
[Native.Screen]::SystemParametersInfoW(0x1043, 0, [IntPtr]1, 3) | Out-Null
$jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
foreach ($n in 0..9) {
    [Scenes]::Page("$root/small/page$n.jpg", $jpeg, 800 + $n, 600)
    [Scenes]::Nature("$root/small/nature$n.jpg", $jpeg, 800 + $n, 600)
}
"processors: $([Environment]::ProcessorCount)"
$found = [ordered]@{}
function Bench($name, $more) {
    $p = Start-Process $exe "--bench `"$root/report.txt`" $more" -PassThru
    if (-not $p.WaitForExit(150000)) { $p.Kill(); throw "$name did not finish" }
    if (-not (Select-String -Path "$root/report.txt" -Pattern 'a folder: \d+ of [1-9]\d* refreshes')) { throw "${name}: nothing moved, so this measures nothing" }
    foreach ($line in Get-Content "$root/report.txt" | Where-Object { $_ -match '^(scroll|moves):' }) {
        "${name}: $line"
        # The same line of all turns together, number by number.
        $words = $line -replace '\d+(\.\d+)?', '#'
        $key = "$words|$name"
        if (-not $found.Contains($key)) { $found[$key] = [Collections.Generic.List[object]]::new() }
        $found[$key].Add([double[]]([regex]::Matches($line, '\d+(\.\d+)?').Value))
    }
}
$base = @(Get-ChildItem "$root/small" -File)
foreach ($n in 1..300) { New-Item -ItemType Directory "$root/moves/folder $n" | Out-Null; [IO.File]::Copy($base[$n % $base.Count].FullName, "$root/moves/a folder/IMG_$n.jpg") }
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`n" | Set-Content "$root/moves.txt"
$ways = [ordered]@{ 'without fading' = 'fades each'; 'fading at each refresh' = 'each'; 'fading at every third' = '' }
foreach ($turn in 0..5) {
    foreach ($slow in 0, 60) {
        # Nobody is always the first.
        foreach ($place in 0..2) {
            $way = @($ways.Keys)[($turn + $place) % 3]
            Remove-Item env:FILE_EXPLORER_TEST_OLD -ErrorAction Ignore
            if ($ways[$way]) { $env:FILE_EXPLORER_TEST_OLD = $ways[$way] }
            $env:FILE_EXPLORER_TEST_SLOW_FIRST = $slow
            Bench "first picture $slow ms later, $way" "`"$root/moves`" --moves --settings `"$root/moves.txt`""
        }
    }
}
''
'Middle of all turns:'
foreach ($key in $found.Keys | Sort-Object) {
    $words, $name = $key -split '\|', 2
    $all = $found[$key]
    $n = 0
    $text = [regex]::Replace($words, '#', { $i = $script:n++; $values = @($all | ForEach-Object { $_[$i] } | Sort-Object); "$($values[[int][Math]::Floor($values.Count / 2)])" })
    "result: ${name}: $text"
}
Remove-Item $root -Recurse -Force
