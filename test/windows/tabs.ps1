# Alt + Tab on real Windows with two monitors.
#   tabs.ps1 -Tools folder [-Bar path] [-Print]: without a bar it only prints what Windows does; Print puts pictures of our window into the log
param([string]$Bar = '', [string]$Tools = './lab/examples', [int]$W = 1920, [int]$H = 1080, [int[]]$Scales = @(), [switch]$Print)
$ErrorActionPreference = 'Continue'
$p = (Resolve-Path "$Tools/probe.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path; $k = $W / 1920
$script:pass = 0; $script:fail = 0
function check($what, $got, $want) { if ("$got" -eq "$want") { "ok    $what"; $script:pass++ } else { "FAIL  ${what}: got '$got', expected '$want'"; $script:fail++ } }
function app($name, $x, $y, $rest = 'aware') { Start-Process $own @($name, "$($x * $k)", "$($y * $k)", "w=$(500 * $k)", "h=$(300 * $k)", 'aware', $rest); Start-Sleep 1 }
function at($x, $y) { "@$([int]($x * $k)),$([int]($y * $k))" }
function on($x, $y) { & $p click ([int]($x * $k)) ([int]($y * $k)); Start-Sleep -Milliseconds 300 }
function play { (& $p play @args) -join ' | ' }
# GitHub's Windows 11 is not set up yet, and what does that comes to the front now and then
function alone { Get-Process WWAHost, wsl, copilotapp, UserOOBEBroker, CloudExperienceHost* -ErrorAction SilentlyContinue | ForEach-Object { Write-Host "ending $($_.Name)"; Stop-Process $_ -Force }; & $p hide CASCADIA_HOSTING_WINDOW_CLASS ConsoleWindowClass '#32770' Shell_OOBEProxy UserOOBEWindowClass }
function order { alone; on 200 300; on 850 300; on 2120 300; on 2770 300 } # Four was used last, then Three, Two, One
$left = at 300 700; $right = at 2220 700
if (!$Bar) {
    app One 50 100; app Two 700 100; app Three 1970 100; app Four 2620 100; order; & $p list
    '--- held on the left monitor'; & $p play $left '+a' 9 .900 '?' '-a' .500 '?'
    '--- held on the right monitor'; & $p play $right '+a' 9 .900 '?' 9 .200 '?' '-a' .500 '?'
    '--- when it shows'; & $p play '+a' 9 '=XamlExplorerHostIslandWindow' .500 27 '-a' .500 '?'
    '--- a quick tap'; & $p play '+a' 9 '-a' .500 '?'
    '--- the one in use minimized'; on 850 300; & $p min Two; Start-Sleep 1; & $p play '?' '+a' 9 .900 '?' '-a' .500 '?'
    '--- with Start open'; & $p play '+w' '-w' .1500 '?' '+a' 9 .900 '?' '-a' .500 '?'
    exit 0
}
$t = "$env:RUNNER_TEMP\tabs"; $env:RUSTYBAR_HOME = "$t\settings"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null
$name = [IO.Path]::GetFileNameWithoutExtension($Bar)
function bar($more = @()) { Stop-Process -Name $name -Force -ErrorAction SilentlyContinue; Start-Sleep 1; @('rustybar design 1', 'labels=0') + $more | Set-Content "$env:RUSTYBAR_HOME\design.txt"; Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 4 }
'seen=1' | Set-Content "$env:RUSTYBAR_HOME\settings.txt"; 'other=6' | Set-Content "$env:RUSTYBAR_HOME\rules.txt"
function picture($what, $x) { # held open meanwhile
    if (!$Print) { return }
    Add-Type -AssemblyName System.Drawing; $b = New-Object Drawing.Bitmap $W, $H; $g = [Drawing.Graphics]::FromImage($b); $g.CopyFromScreen([int]($x * $k), 0, 0, 0, $b.Size)
    $s = New-Object Drawing.Bitmap $b, 1280, 720; $s.Save("$t\$what.png"); "PIC $what $([Convert]::ToBase64String([IO.File]::ReadAllBytes("$t\$what.png")))"
}
bar; app One 50 100; app Two 700 100; app Three 1970 100; app Four 2620 100; order
check 'it opens where the mouse is, and goes to the chosen one' (play $left '+a' 9 .600 '%' '-a' .400 '%') 'left: Four *Three Two One | Three'
check 'on the other monitor it opens there; Tab goes on' (play $right '+a' 9 .600 '%' 9 9 .100 '%' '-a' .400 '%') 'right: Three *Four Two One | right: Three Four Two *One | One'
check 'Shift goes back' (play $right '+a' '+s' 9 .600 '%' '-s' '-a' .400 '%') 'right: One Three Four *Two | Two'
check 'a quick tap goes to the window from before' (play '+a' 9 '-a' .400 '%') 'One'
check 'and back again' (play '+a' 9 '-a' .400 '%') 'Two'
check 'ten quick ones as well' (play '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .150 '+a' 9 '-a' .400 '%') 'Two'
check 'Escape leaves everything as it was' (play '+a' 9 9 .400 27 .300 '%' '-a' .300 '%') 'Two | Two'
check 'the right Alt key does the same' (play $left '+g' 9 .600 '%' '-g' .400 '%') 'left: Two *One Three Four | One'
$wrong = 1..16 | ForEach-Object { $side = ('right', 'left')[$_ % 2]; $r = play (($right, $left)[$_ % 2]) '+a' 9 .250 '%' 27 '-a' .100; if ($r -notlike "${side}: *") { $r } }
check 'sixteen times where the mouse is, and in the middle' "$wrong" ''
"when it shows: $(1..5 | ForEach-Object { play '+a' 9 '=RustyBar.Switch' .200 27 '-a' .200 })"
# minimized and maximized
on 850 300; & $p min Two; Start-Sleep 1
check 'a minimized window stays in its place in the list and comes back' (play $left '+a' 9 .600 '%' 27 '-a' .300) 'left: One *Two Three Four'
check 'and comes back' (play $left '+a' 9 .600 '-a' .700 '%') 'Two'
app Big 1970 100 max; & $p min Big; Start-Sleep 1
check 'a minimized window that was maximized comes back maximized' (play $right '+a' 9 .600 '-a' .800 '%') 'Big max'
Get-Process testapp | Where-Object MainWindowTitle -eq Big | Stop-Process -Force; Start-Sleep 1
# the keys and the mouse, while it stays open
order; check 'with Ctrl it stays; the arrow keys and Enter choose' (play $right '+c' '+a' 9 '-a' '-c' .600 '%' 39 .100 '%' 13 .400 '%') 'right: Four *Three Two One | right: Four Three *Two One | Two'
order; $m = & $p play $right '+c' '+a' 9 '-a' '-c' .600 '%'; picture right 1920
$place = ((& $p access RustyBar.Switch) -match '\|One\|') -replace '.*\|(-?\d+),(\d+),(\d+),(\d+).*', '$1 $2 $3 $4' -split ' '
check 'a click takes the window that it hits' (play "@$([int]$place[0] + [int]$place[2] / 2),$([int]$place[1] + [int]$place[3] / 2)" .200 l .500 '%') 'One'
order; check 'a click elsewhere ends it' (play $right '+c' '+a' 9 '-a' '-c' .600 '%' (at 200 300) l .400 '%') 'right: Four *Three Two One | One'
app Five 900 500; order; on 1000 700; check 'Delete closes one' (play $left '+c' '+a' 9 '-a' '-c' .600 '%' 37 .100 46 .900 '%' 27 .300) 'left: Five *Four Three Two One | left: *Four Three Two One'
# Start has the keys then, and Windows does it
order; $m = play '+w' '-w' .1500 '%' '+a' 9 .900 '%' '-a' .600 '%'; "with Start open: $m"
& $p play 27 .300 | Out-Null
# where the window in use is, whatever the mouse does
bar 'tabOn=1'; order; check 'on the monitor of the window in use' (play $left .300 '+a' 9 .600 '%' '-a' .400 '%') 'right: Four *Three Two One | Three'
bar 'tabOn=2'; order; check "left to Windows" (play $right '+a' 9 .900 '%' '-a' .500 '%') 'Windows | Three'
# only the windows of that monitor
bar 'tabOne=1'; order; check 'only the windows of the right monitor' (play $right '+a' 9 .600 '%' '-a' .400 '%') 'right: Four *Three | Three'
check 'on the left one it begins with the one used last there' (play $left '+a' 9 .600 '%' 9 .100 '%' '-a' .400 '%') 'left: *Two One | left: Two *One | One'
check 'a quick tap there stays there' (play $left '+a' 9 '-a' .400 '%' '+a' 9 '-a' .400 '%') 'Two | One'
$m = & $p play $left '+c' '+a' 9 '-a' '-c' .600; picture left 0; & $p play 27 .300 | Out-Null
Get-Process testapp | Where-Object { $_.MainWindowTitle -in 'Three', 'Four' } | Stop-Process -Force; Start-Sleep 1
check 'a monitor without windows' (play $right '+a' 9 .600 '%' '-a' .400 '%') 'right:  | One'
Stop-Process -Name $name -Force; Get-Process testapp | Stop-Process -Force
"$script:pass passed, $script:fail failed"; Get-Content "$env:RUSTYBAR_HOME\log.txt"
exit [int]($script:fail -gt 0)
