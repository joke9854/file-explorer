# How the step into a folder, pictures that come during it, and new thumbnails while scrolling behave with other numbers.
# Runs only when a commit message contains [look pictures]. Everything is made in a new temporary folder.
$ErrorActionPreference = 'Stop'
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = (Resolve-Path target/release/comet.exe).Path
$root = Join-Path ([IO.Path]::GetTempPath()) "pictures-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/small", "$root/medium", "$root/moves/a folder", out -Force | Out-Null
. ./scripts/scenes.ps1
$jpeg = [Drawing.Imaging.ImageFormat]::Jpeg
foreach ($n in 0..9) {
    foreach ($size in @('small', 800, 600), @('medium', 2400, 1800)) {
        [Scenes]::Page("$root/$($size[0])/page$n.jpg", $jpeg, $size[1] + $n, $size[2])
        [Scenes]::Nature("$root/$($size[0])/nature$n.jpg", $jpeg, $size[1] + $n, $size[2])
    }
}
"processors: $([Environment]::ProcessorCount)"
$found = [ordered]@{}
function Bench($name, $more) {
    $p = Start-Process $exe "--bench `"$root/report.txt`" $more" -PassThru
    if (-not $p.WaitForExit(150000)) { $p.Kill(); throw "$name did not finish" }
    foreach ($line in Get-Content "$root/report.txt" | Where-Object { $_ -match '^(scroll|moves):' }) {
        "${name}: $line"
        # The same line of all turns together, number by number.
        $words = $line -replace '\d+(\.\d+)?', '#'
        $key = "$words|$name"
        if (-not $found.Contains($key)) { $found[$key] = [Collections.Generic.List[object]]::new() }
        $found[$key].Add([double[]]([regex]::Matches($line, '\d+(\.\d+)?').Value))
    }
}
foreach ($turn in 0..4) {
    foreach ($size in 'small', 'medium') {
        $base = @(Get-ChildItem "$root/$size" -File)
        $tries = '3 1', '3 2', '3 3', '4 2', '4 4'
        foreach ($place in 0..4) {
            $makers = $tries[($turn + $place) % 5]
            $own = "$root/new $turn $place $size"
            New-Item -ItemType Directory $own | Out-Null
            foreach ($n in 1..1200) { [IO.File]::Copy($base[$n % $base.Count].FullName, "$own/IMG_$($n.ToString('0000')).jpg") }
            "file-explorer settings 1`nwindow 4 4 1000 700 96 normal`nstart tabs`nshown 0`ntab 0.5 0`npane grid name up - - - - $((Get-Item $own).FullName)`nsize 60`n" | Set-Content "$root/scroll.txt"
            $env:FILE_EXPLORER_TEST_MAKERS = $makers
            Bench "$size, $makers" "--scroll --settings `"$root/scroll.txt`""
            Remove-Item env:FILE_EXPLORER_TEST_MAKERS
            Remove-Item $own -Recurse -Force
        }
    }
}
$base = @(Get-ChildItem "$root/small" -File)
foreach ($n in 1..300) { New-Item -ItemType Directory "$root/moves/folder $n" | Out-Null; [IO.File]::Copy($base[$n % $base.Count].FullName, "$root/moves/a folder/IMG_$n.jpg") }
"file-explorer settings 1`nwindow 4 4 1000 700 96 normal`n" | Set-Content "$root/moves.txt"
$ways = [ordered]@{ 'as in 0.8.6' = 'clock fades'; 'new clock' = 'fades'; 'new clock and fading' = '' }
foreach ($turn in 0..2) {
    foreach ($slow in 0, 60) {
        foreach ($way in $ways.Keys) {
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
