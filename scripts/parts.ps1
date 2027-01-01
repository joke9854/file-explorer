# For [look photos]: how long thumbnails of large photos take, made by Windows and from a part of the file.
$folder = (New-Item -ItemType Directory "$env:RUNNER_TEMP/photos parts").FullName
python -m pip install --quiet pillow==12.0.0
if ($LASTEXITCODE) { exit 1 }
python scripts/parts.py $folder scripts/wallpaper.jpg
if ($LASTEXITCODE) { exit 1 }
$env:FILE_EXPLORER_TEST_PARTS = $folder
$said = cargo test --release --locked how_fast_parts_are -- --ignored --nocapture
$said
if ($LASTEXITCODE) { exit 1 }
"::notice title=Thumbnails of large photos::$(@($said | Select-String 'at a time') -join '%0A')"
