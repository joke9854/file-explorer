# "Show in folder" as browsers do it, with the real folders of a person and the browsers themselves. Only on the machines of GitHub, because it
# puts entries into the real places. Runs only when a commit message contains [look shown]. With [look explorer] it ends Windows Explorer
# instead, as people do in the Task Manager, and looks what still works when it is back.
param([switch]$Explorer)
$ErrorActionPreference = 'Stop'
if ($env:GITHUB_ACTIONS -ne 'true') { throw 'Only for the machines of GitHub' }
cargo build --release --locked
if ($LASTEXITCODE) { exit 1 }
$exe = (Resolve-Path target/release/comet.exe).Path
$built = $exe
$root = Join-Path ([IO.Path]::GetTempPath()) "shown-$([Guid]::NewGuid().ToString('N').Substring(0, 6))"
New-Item -ItemType Directory "$root/settings", "$root/plain", out -Force | Out-Null
. "$PSScriptRoot/window.ps1"
$wrong = [Collections.Generic.List[string]]::new()
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.Threading;
public static class Shows {
    [DllImport("shell32.dll", CharSet = CharSet.Unicode)] static extern int SHParseDisplayName(string n, IntPtr c, out IntPtr idl, uint i, out uint o);
    [DllImport("shell32.dll")] static extern int SHOpenFolderAndSelectItems(IntPtr idl, uint n, IntPtr all, uint flags);
    [DllImport("shell32.dll")] static extern uint ILGetSize(IntPtr idl);
    [DllImport("shell32.dll")] static extern int SHGetKnownFolderIDList(ref Guid id, uint flags, IntPtr token, out IntPtr idl);
    public static string Size(string path, string known) {
        IntPtr a, b; uint o; SHParseDisplayName(path, IntPtr.Zero, out a, 0, out o); var id = new Guid(known); SHGetKnownFolderIDList(ref id, 0, IntPtr.Zero, out b);
        return "by its path the folder has " + ILGetSize(a) + " bytes, by its number " + ILGetSize(b);
    }
    // As Chromium does it: the folder with a backslash at its end, and the whole path of the file.
    public static string Browser(string folder, string file) {
        string said = "no answer";
        var t = new Thread(() => {
            IntPtr f, one; uint o; if (SHParseDisplayName(folder + "\\", IntPtr.Zero, out f, 0, out o) != 0 || SHParseDisplayName(file, IntPtr.Zero, out one, 0, out o) != 0) { said = "not found"; return; }
            var all = GCHandle.Alloc(new IntPtr[] { one }, GCHandleType.Pinned);
            var w = System.Diagnostics.Stopwatch.StartNew();
            int r = SHOpenFolderAndSelectItems(f, 1, all.AddrOfPinnedObject(), 0);
            said = "0x" + r.ToString("x8") + " after " + w.ElapsedMilliseconds + " ms"; all.Free();
        });
        t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(40000); return said;
    }
}
'@
function Settings { [Native.Mouse]::FindWindowW('FileExplorerSettings', [NullString]::Value) }
function Waiting { [Native.Mouse]::FindWindowW('CometWaiting', [NullString]::Value) }
function Windows-Now { @(Get-Process comet -ErrorAction Ignore | Where-Object { $_.MainWindowHandle -ne 0 }) }
function Front($to) { $script:app = $to; $null = $to.Handle; $windows[$to.Id] = $to.MainWindowHandle }
function Selected { Start-Sleep -Milliseconds 900; Set-Clipboard 'nothing'; [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null; Send '^c'; Start-Sleep -Milliseconds 700; @([Windows.Forms.Clipboard]::GetFileDropList()) -join ', ' }
function Close-All { foreach ($p in Windows-Now) { Front $p; Stop-App 'between two tries' } }
# Shows a file and says what came of it.
function Try-It($name, $file, [scriptblock]$do) {
    $pulse.at = [DateTime]::UtcNow.AddSeconds(90); $pulse.step = $name
    $there = @(Windows-Now | ForEach-Object Id)
    $said = & $do
    $clock = [Diagnostics.Stopwatch]::StartNew()
    do { Start-Sleep -Milliseconds 100; $new = Windows-Now | Where-Object { $_.Id -notin $there } | Select-Object -First 1 } until ($new -or $clock.Elapsed.TotalSeconds -gt $(if ($there.Count) { 3 } else { 25 }))
    if ($new) { Front $new }
    $pulse.at = [DateTime]::UtcNow
    if (-not (Windows-Now)) { Shot "shown-$name"; Check $false "$name`: no window of ours; the call said $said"; return }
    $is = Selected
    if (-not $is) { Start-Sleep 5; $is = "later: $(Selected)" }
    Shot "shown-$name"
    Check ($is -eq $file) "$name`: the call said $said, $(if ($new) { 'a new window' } else { 'the open window' }) shows '$(Title)' with '$is' selected"
}

# The browsers themselves. They are told what to do in the way that tools for tests do it, but press their own button.
function Ask-Page($target, $script) {
    $socket = [Net.WebSockets.ClientWebSocket]::new()
    $none = [Threading.CancellationToken]::None
    $socket.ConnectAsync([Uri]$target.webSocketDebuggerUrl, $none).Wait()
    $ask = @{ id = 1; method = 'Runtime.evaluate'; params = @{ expression = $script; userGesture = $true; awaitPromise = $true; returnByValue = $true } } | ConvertTo-Json -Depth 5 -Compress
    $socket.SendAsync([ArraySegment[byte]][Text.Encoding]::UTF8.GetBytes($ask), 'Text', $true, $none).Wait()
    $text = ''
    $buffer = [byte[]]::new(65536)
    do { $got = $socket.ReceiveAsync([ArraySegment[byte]]$buffer, $none).Result; $text += [Text.Encoding]::UTF8.GetString($buffer, 0, $got.Count) } until ($got.EndOfMessage)
    $socket.Dispose()
    $answer = $text | ConvertFrom-Json
    if ($answer.result.exceptionDetails) { return "failed: $($answer.result.exceptionDetails | ConvertTo-Json -Depth 4 -Compress)" }
    $answer.result.result.value
}
$press = @'
(() => { const all = []; const walk = n => { for (const e of n.querySelectorAll('*')) { all.push(e); if (e.shadowRoot) walk(e.shadowRoot); } }; walk(document);
const of = e => [e.id, e.getAttribute('aria-label'), e.title, e.tagName == 'BUTTON' || /BUTTON/.test(e.tagName) ? e.textContent.trim() : ''].filter(x => x).join(' | ');
const buttons = all.filter(e => /BUTTON/.test(e.tagName) || e.getAttribute('role') == 'button');
const hit = buttons.find(e => /show in folder/i.test(of(e))) || buttons.find(e => /^show\b/.test(e.id)) || buttons.find(e => /folder/i.test(of(e)) && !/downloads folder/i.test(of(e)));
if (hit) { setTimeout(() => hit.click(), 100); return 'pressed ' + of(hit); } return 'only has: ' + buttons.map(of).join(' ; ').slice(0, 1500); })()
'@
# Starts a browser and lets it download a file. Returns the page with the downloads.
function Begin-Browser($program, $page, $port, $file, $own) {
    $script:browser = Start-Process $program "--remote-debugging-port=$port --remote-allow-origins=* --user-data-dir=`"$own`" --enable-logging --log-level=0 --log-file=`"$own.log`" --no-first-run --no-default-browser-check about:blank" -PassThru
    foreach ($i in 1..40) { Start-Sleep -Milliseconds 500; try { $targets = Invoke-RestMethod "http://127.0.0.1:$port/json/list" -TimeoutSec 5; if ($targets | Where-Object type -EQ 'page') { break } } catch { } }
    $first = $targets | Where-Object type -EQ 'page' | Select-Object -First 1
    $null = Ask-Page $first "(() => { const a = document.createElement('a'); a.href = 'data:application/octet-stream,hello'; a.download = '$(Split-Path $file -Leaf)'; document.body.append(a); a.click(); return 1; })()"
    foreach ($i in 1..40) { if (Test-Path $file) { break }; Start-Sleep -Milliseconds 250 }
    Invoke-RestMethod "http://127.0.0.1:$port/json/new?$page" -Method Put -TimeoutSec 10
    Start-Sleep 3
}
function End-Browser($own) {
    if ($browser -and -not $browser.HasExited) { Stop-Process -Id $browser.Id -Force -ErrorAction Ignore }
    Get-Content "$own.log" -ErrorAction Ignore | Where-Object { $_ -match 'platform_util|ShowItem|open full_path' } | ForEach-Object { "LOG $_" }
}
$browsers = [ordered]@{
    edge = @("${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", 'edge://downloads/all', 9411)
    chrome = @("$env:ProgramFiles\Google\Chrome\Application\chrome.exe", 'chrome://downloads/', 9412)
}

if (-not $Explorer) {
# First with Windows Explorer itself, to know that a browser can do it here at all.
$shell = New-Object -ComObject Shell.Application
foreach ($name in $browsers.Keys) {
    $program, $page, $port = $browsers[$name]
    $pulse.at = [DateTime]::UtcNow.AddSeconds(90); $pulse.step = "$name with Windows Explorer"
    try {
        $file = "$env:USERPROFILE\Downloads\explorer $name.txt"
        $list = @(Begin-Browser $program $page ($port + 10) $file "$root\$name-explorer")[-1]
        $null = Ask-Page $list $press
        Start-Sleep 6
        "EXPLORER $name`: $(@($shell.Windows() | ForEach-Object { "'$($_.LocationName)' with '$(@($_.Document.SelectedItems() | ForEach-Object Path) -join ', ')'" }) -join '; ')"
        @($shell.Windows() | ForEach-Object { $_ }) | ForEach-Object { try { $_.Quit() } catch { } }
    } catch { "EXPLORER $name could not be tried: $_" }
    End-Browser "$root\$name-explorer"
}
}

function Switch-On {
    "file-explorer settings 1`nlanguage en`n" | Set-Content $settings -NoNewline
    Start-App "`"$root\plain`""
    Send '^,'
    Start-Sleep 1
    Send '{HOME}'
    foreach ($i in 1..4) { Send '{DOWN}' }
    Send '{TAB}'
    Send ' '
    Send '{LEFT}'
    Send '{ENTER}'
    Start-Sleep 3
    Shot 'shown-settings'
    Send '{ESC}'
    Check ((Waiting) -ne 0) 'Comet is used in place of Windows Explorer'
    Stop-App 'after switching it on'
}

if ($Explorer) {
    # The version before knew nothing of a new Windows Explorer. It is tried first, at the same place, to see what that meant.
    $pulse.at = [DateTime]::UtcNow.AddMinutes(12); $pulse.step = 'building the version before'
    git fetch --depth 1 origin 4de768778add0dd8a0a934e136646f6af961e8f5
    git worktree add "$root/old" 4de768778add0dd8a0a934e136646f6af961e8f5
    Push-Location "$root/old"
    try { cargo build --release --locked --target-dir "$root/target"; if ($LASTEXITCODE) { throw 'The version before could not be built' } } finally { Pop-Location }
    New-Item -ItemType Directory "$root/program" | Out-Null
    $exe = "$root\program\comet.exe"
    Add-Type -Namespace Native -Name Tray -MemberDefinition '
[StructLayout(LayoutKind.Sequential)] public struct Which { public int size; public IntPtr window; public uint number; public Guid id; }
[DllImport("shell32.dll")] static extern int Shell_NotifyIconGetRect(ref Which which, out long2 place);
[StructLayout(LayoutKind.Sequential)] public struct long2 { public int left, top, right, bottom; }
public static string Place(IntPtr window) { var w = new Which(); w.size = Marshal.SizeOf(w); w.window = window; w.number = 1; long2 p; int r = Shell_NotifyIconGetRect(ref w, out p);
    return r == 0 && p.right > p.left ? "there" : "not there (0x" + r.ToString("x8") + ")"; }'
    $folder = "$root\plain"
    foreach ($n in 'one', 'two', 'three') { [IO.File]::WriteAllText("$folder\shown $n.txt", $n) }
    Add-Type -AssemblyName System.Drawing
    function Photo($name) {
        $picture = [Drawing.Bitmap]::new(800, 600)
        $g = [Drawing.Graphics]::FromImage($picture)
        $g.Clear([Drawing.Color]::FromArgb(230, 20, 200))
        $picture.Save("$folder\$name.jpg", [Drawing.Imaging.ImageFormat]::Jpeg)
        $g.Dispose(); $picture.Dispose()
    }
    $pulse.at = [DateTime]::UtcNow
    foreach ($which in 'before', 'now') {
        "== $which"
        # What is wrong with the version before is only told.
        $kept = @($wrong)
        Copy-Item $(if ($which -eq 'before') { "$root/target/release/comet.exe" } else { $built }) $exe -Force
        if ($which -eq 'before') { Switch-On } else { Start-Process $exe "--wait --settings `"$settings`""; Start-Sleep 3 }
        Check ((Waiting) -ne 0) "$which`: it waits"
        "$which`: icon beside the clock: $([Native.Tray]::Place((Waiting)))"
        Try-It "$which-new" "$folder\shown two.txt" { [Shows]::Browser($folder, "$folder\shown two.txt") }
        Try-It "$which-open" "$folder\shown one.txt" { [Shows]::Browser($folder, "$folder\shown one.txt") }

        $old = @(Get-Process explorer).Id
        Stop-Process -Name explorer -Force
        Start-Sleep -Milliseconds 700
        # The folder changes while there is none.
        [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
        GoTo $env:SystemRoot 'Windows'
        GoTo $folder 'plain'
        $clock = [Diagnostics.Stopwatch]::StartNew()
        while (-not (Get-Process explorer -ErrorAction Ignore | Where-Object { $_.Id -notin $old }) -and $clock.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 100 }
        if (-not (Get-Process explorer -ErrorAction Ignore)) { 'Windows does not start it again by itself here'; Start-Process explorer.exe }
        while ([Native.Mouse]::FindWindowW('Shell_TrayWnd', [NullString]::Value) -eq 0 -and $clock.Elapsed.TotalSeconds -lt 40) { Start-Sleep -Milliseconds 100 }
        "$which`: the taskbar is back after $([int]$clock.Elapsed.TotalSeconds) s; windows of ours: $((Windows-Now).Count)"
        $pulse.at = [DateTime]::UtcNow
        Start-Sleep 6

        [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
        GoTo $env:SystemRoot 'Windows'
        GoTo $folder 'plain'
        "$which`: the window goes to other folders"
        $icon = [Native.Tray]::Place((Waiting))
        Check ($icon -eq 'there') "$which`: the icon beside the clock is back: $icon"
        Try-It "$which-again-open" "$folder\shown three.txt" { [Shows]::Browser($folder, "$folder\shown three.txt") }
        GoTo $env:SystemRoot 'Windows'
        Try-It "$which-again-elsewhere" "$folder\shown two.txt" { [Shows]::Browser($folder, "$folder\shown two.txt") }
        # Icons, a thumbnail that nobody has made yet, and the menu with the entries of other programs.
        GoTo $folder 'plain'
        Photo "photo $which"
        Start-Sleep 4
        Send '{HOME}'
        Send '+{F10}'
        Start-Sleep 3
        Shot "explorer-$which-menu"
        Send '{ESC}'
        Close-All
        Try-It "$which-again-new" "$folder\shown one.txt" { [Shows]::Browser($folder, "$folder\shown one.txt") }
        Close-All
        # A click on the icon, as Windows tells of it.
        [Native.Mouse]::PostMessageW((Waiting), 0x8001, 0, 0x400) | Out-Null
        $clock.Restart()
        while (-not (Windows-Now) -and $clock.Elapsed.TotalSeconds -lt 10) { Start-Sleep -Milliseconds 100 }
        Check ([bool](Windows-Now)) "$which`: the icon opens a window"
        Close-All
        Get-Process comet -ErrorAction Ignore | Stop-Process -Force
        Start-Sleep 1
        if ($which -eq 'before') { "The version before: $(if ($wrong.Count -gt $kept.Count) { @($wrong)[$kept.Count..($wrong.Count - 1)] -join '; ' } else { 'nothing was wrong' })"; $wrong.Clear(); $kept | ForEach-Object { $wrong.Add($_) } }
    }
    if ($wrong) { throw "Wrong: $($wrong -join '; ')" }
    return
}
Switch-On

$known = @{ Downloads = '374DE290-123F-4565-9164-39C4925E467B'; Desktop = 'B4BFCC3A-DB2C-424C-B029-7FE99A87C641'; Documents = 'FDD39AD0-238F-46AF-ADB4-6C85480369C7' }
$places = [ordered]@{ plain = "$root\plain"; Downloads = "$env:USERPROFILE\Downloads"; Desktop = [Environment]::GetFolderPath('Desktop'); Documents = [Environment]::GetFolderPath('MyDocuments') }
foreach ($place in $places.Keys) {
    $folder = $places[$place]
    New-Item -ItemType Directory $folder -Force | Out-Null
    foreach ($n in 'one', 'two') { [IO.File]::WriteAllText("$folder\shown $n.txt", $n) }
    if ($known[$place]) { "$place`: $([Shows]::Size($folder, $known[$place]))" }
    Try-It "$place-new" "$folder\shown two.txt" { [Shows]::Browser($folder, "$folder\shown two.txt") }
    Try-It "$place-open" "$folder\shown one.txt" { [Shows]::Browser($folder, "$folder\shown one.txt") }
    Close-All
}

# The same call from a small program of its own.
& "$env:SystemRoot\Microsoft.NET\Framework64\v4.0.30319\csc.exe" /nologo "/out:$root\shown-asks.exe" "$PSScriptRoot\shown-asks.cs"
foreach ($how in 'usual -1 0', 'desktop -1 0') {
    $names, $level, $use = $how.Split(' ')
    Try-It "asks $how" "$($places.Downloads)\shown two.txt" { (& "$root\shown-asks.exe" $places.Downloads "$($places.Downloads)\shown two.txt" $names $level $use) -join ', ' }
    Close-All
}
foreach ($name in $browsers.Keys) {
    $program, $page, $port = $browsers[$name]
    $pulse.at = [DateTime]::UtcNow.AddSeconds(90); $pulse.step = $name
    try {
        $file = "$($places.Downloads)\from $name.txt"
        $list = @(Begin-Browser $program $page $port $file "$root\$name")[-1]
        Try-It "$name-new" $file { Ask-Page $list $press }
        # Something else is selected in between, so that nothing is right by itself.
        [Native.Mouse]::SetForegroundWindow((Window)) | Out-Null
        Send '{HOME}'
        Send '{END}'
        Try-It "$name-open" $file { Ask-Page $list $press }
        GoTo $env:SystemRoot 'Windows'
        Try-It "$name-elsewhere" $file { Ask-Page $list $press }
    } catch { "$name could not be tried: $_ $($_.ScriptStackTrace)" }
    Close-All
    End-Browser "$root\$name"
}
Get-CimInstance Win32_Process -Filter "Name='comet.exe'" | ForEach-Object { "$($_.ProcessId) $($_.CommandLine)"; Stop-Process -Id $_.ProcessId -Force }
if ($wrong) { throw "Wrong: $($wrong -join '; ')" }
