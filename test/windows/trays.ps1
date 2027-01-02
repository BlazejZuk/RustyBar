# Icons beside the clock and Windows' own panels, on real Windows with two monitors.
#   trays.ps1 -Tools folder [-Bar path]: without a bar it only prints what Windows' own taskbar does and answers
param([string]$Bar = '', [string]$Tools = './lab/examples', [int]$W = 1920, [int]$H = 1080, [int[]]$Scales = @())
$ErrorActionPreference = 'Continue'
$p = (Resolve-Path "$Tools/probe.exe").Path; $y = (Resolve-Path "$Tools/trays.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path; $k = $W / 1920
$t = "$env:RUNNER_TEMP\trays"; $env:RUSTYBAR_HOME = "$t\settings"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null
$script:pass = 0; $script:fail = 0
function check($what, $got, $want) { if ("$got" -eq "$want") { "ok    $what"; $script:pass++ } else { "FAIL  ${what}: got '$got', expected '$want'"; $script:fail++ } }
# GitHub's Windows 11 is not set up yet, and what does that comes to the front now and then
function alone { foreach ($x in 'WWAHost', 'OneDrive*', 'wsl', 'copilotapp', 'UserOOBEBroker', 'CloudExperienceHost*') { Get-Process $x -ErrorAction SilentlyContinue | Stop-Process -Force }; & $p hide CASCADIA_HOSTING_WINDOW_CLASS ConsoleWindowClass '#32770' Shell_OOBEProxy UserOOBEWindowClass }
function keys { & $p play @args | Out-Null }
function click($at, $b = 'l', $wait = 900) { if ($b -eq 'l') { & $p click ([int]$at.x) ([int]$at.y) } else { & $p click ([int]$at.x) ([int]$at.y) $b }; Start-Sleep -Milliseconds $wait }
function front { ((& $y front) -split '\|')[0..1] -join ' ' }
function one { alone; click @{ x = 300 * $k; y = 250 * $k } l 300; if ((front) -ne $app) { Start-Sleep 1; alone; click @{ x = 300 * $k; y = 250 * $k } l 500; if ((front) -ne $app) { "      in front is $(front)" } } } # the window in use
function icon($title, $version, $more = @()) { Start-Process $y (@('icon', $title, $version, "$t\$title.txt") + $more) -WindowStyle Hidden }
function told($title, $what) { $l = Get-Content "$t\$title.txt" | Where-Object { $_ -match $what } | Select-Object -Last 1; if ($l -match 'icon (-?\d+,-?\d+,-?\d+,-?\d+)') { $Matches[1] } else { $l } }
function part($class, $nth, $like, $skip = 0) { # a button there, of the left bar (0), the right one (1) or another window, as left,top,right,bottom and its middle
    if ($class -eq 'RustyBar.Bar' -and (& $p access $class 0)[0] -like '*right*') { $nth = 1 - $nth } # their order changes when one comes to the front
    foreach ($l in (& $p access $class $nth)) { $f = $l -split '\|'; if ($f.Count -ge 7 -and $f[3] -like $like -and $skip-- -le 0) { $r = [int[]]($f[6].Trim() -split ','); return [pscustomobject]@{ x = $r[0] + [int]($r[2] / 2); y = $r[1] + [int]($r[3] / 2); rect = "$($r[0]),$($r[1]),$($r[0] + $r[2]),$($r[1] + $r[3])" } } }
}
function keep($on) { Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' | ForEach-Object { if ((Get-ItemProperty $_.PSPath).ExecutablePath -like '*trays.exe') { Set-ItemProperty $_.PSPath IsPromoted $on -Type DWord } } }
$noti = 'Windows.UI.Core.CoreWindow ShellExperienceHost.exe'; $ctl = 'ControlCenterWindow ShellHost.exe'; $app = 'TestApp testapp.exe'
$panels = @(@('notifications', 78), @('quick settings', 65), @('search', 83), @('widgets', 87), @('Start', 0))
function open($x) { if ($x[1]) { keys '+w' $x[1] '-w' .1500 } else { keys '+w' '-w' .1500 }; front }
Start-Process $own @('One', "$(100 * $k)", "$(100 * $k)", "w=$(500 * $k)", "h=$(300 * $k)", 'aware'); Start-Sleep 1; one
if (!$Bar) {
    & $y bar; icon Four 4; icon Zero 0; Start-Sleep 2; Get-Content "$t\Four.txt", "$t\Zero.txt"
    '--- what programs ask the taskbar, and what Explorer answers'
    Start-Process $y @('spy', "$t\spy.txt", '5000') -WindowStyle Hidden; Start-Sleep 1; icon Seen 4; Start-Sleep 5; Get-Content "$t\spy.txt"
    '--- a click on the empty taskbar'
    foreach ($x in $panels) { one; "$($x[0]): $(open $x)"; click @{ x = 60 * $k; y = $H - 15 * $k }; "  then $(front)" }
    '--- a window of a program there, which a click may bring to the front or not'
    foreach ($m in 0..4) { Start-Process $y @('pad', $m, "$(500 * $k + 105 * $m)", "$t\pad$m.txt") -WindowStyle Hidden }; Start-Sleep 2
    foreach ($m in 0..4) { "mode $m"; foreach ($x in $panels) { one; "$($x[0]): $(open $x)" | Add-Content "$t\pad$m.txt"; click @{ x = 450; y = 500 * $k + 105 * $m + 50 }; "  then $(front)" | Add-Content "$t\pad$m.txt" }; Get-Content "$t\pad$m.txt" }
    Get-Process testapp, trays | Stop-Process -Force; exit 0
}
$name = [IO.Path]::GetFileNameWithoutExtension($Bar)
'seen=1' | Set-Content "$env:RUSTYBAR_HOME\settings.txt"; 'rustybar design 1', 'labels=0' | Set-Content "$env:RUSTYBAR_HOME\design.txt"
Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 5; & $y bar
$left, $right = 0, 1
$arrow = @{}; foreach ($b in $left, $right) { $arrow[$b] = part RustyBar.Bar $b 'Show hidden*' }
function side($b) { if ($b -eq $left) { 'the left bar' } else { 'the right bar' } }
# ---- where is my icon?
icon Four 4 menu; icon Zero 0 menu; Start-Sleep 2; keep 0; Start-Sleep 4; one
click $arrow[$left] l 400; click $arrow[$left]; icon Late 4; Start-Sleep 2
check 'an icon that nobody has seen yet is at the arrow of the main bar' (told Late 'added') (part RustyBar.Bar $left 'Show hidden*').rect
Get-CimInstance Win32_Process -Filter "Name='trays.exe'" | Where-Object CommandLine -like '*Late*' | ForEach-Object { Stop-Process $_.ProcessId -Force }; Start-Sleep 2
foreach ($b in $left, $right) {
    $edge = if ($b -eq $left) { 0 } else { $W }; one; $arrow[$b] = part RustyBar.Bar $b 'Show hidden*'
    foreach ($n in 0, 1) {
        $who = ('Four', 'Zero')[$n]; one; click $arrow[$b]; $i = part RustyBar.Tray 0 "Icon of $who"; click $i r
        check "${who}: its program hears where the icon is, on $(side $b)" (told $who 'right up') $i.rect
        $m = (& $p list | Where-Object { $_ -like "TrayMenu|$who*" }) -split '\|'; $want = "$([Math]::Min($i.x, $edge + $W) - 200),$([Math]::Min($i.y, $H) - 200),$([Math]::Min($i.x, $edge + $W)),$([Math]::Min($i.y, $H))"
        check '  and its menu opens there' $m[2] $want
        check '  and has the front' (front) 'TrayMenu trays.exe'
        click $arrow[$b]; check '  the arrow closes both' "$(front)$(part RustyBar.Tray 0 '*')" 'TestApp testapp.exe'
    }
}
# ---- Windows' own panels
foreach ($b in $left, $right) {
    foreach ($x in $panels) {
        one; $was = open $x; if ($was -eq 'TestApp testapp.exe') { "      $($x[0]) did not open"; continue }
        click $arrow[$b]; check "$($x[0]) ($was) goes when the tray opens on $(side $b)" "$(front) $([bool](part RustyBar.Tray 0 '*'))" 'TestApp testapp.exe True'
        Start-Sleep 1; check '  and stays away' (front) 'TestApp testapp.exe'; click $arrow[$b]
    }
}
$clock = @{}; $quick = @{}; foreach ($b in $left, $right) { $clock[$b] = part RustyBar.Bar $b '*, 1/*'; if (!$clock[$b]) { $clock[$b] = part RustyBar.Bar $b '*:* ?M, *' }; $quick[$b] = part RustyBar.Bar $b 'Network*' }
one; click $clock[$left] l 1500; check 'the clock opens Windows'' calendar' (front) $noti; click $clock[$left] l 1200; check 'and closes it' (front) $app
one; click $quick[$left] l 1500; check 'the sound icon opens the quick settings' (front) $ctl; click $quick[$left] l 1200; check 'and closes them' (front) $app
click $clock[$left] l 1500; click $quick[$left] l 1500; check 'from the calendar to the quick settings' (front) $ctl; click $clock[$left] l 1500; check 'and back' (front) $noti
click $clock[$right]; check 'our calendar on the other bar sends Windows'' away' "$(front) $(& $p list | Where-Object { $_ -like 'RustyBar.Panel*' } | Measure-Object | ForEach-Object Count)" "$app 1"
click $clock[$right]; click $clock[$left] l 1500; click @{ x = $W * 1.5; y = $H - 15 * $k }; check 'a click on an empty bar sends it away' (front) $app
click $clock[$left] l 1500; click @{ x = $W * 1.5; y = $H - 15 * $k } r; $m = front; keys 27 .500; check "our menu as well ($m), and then the window from before is back" "$($m -ne $noti) $(front)" "True $app"
one; keys '+w' '-w' .1500; click @{ x = $W * 1.5; y = $H - 15 * $k } l 250; click @{ x = $W * 1.5; y = $H - 15 * $k } l 1500; check 'two quick clicks do not open Start again' (front) $app
$mine = @{ x = (part RustyBar.Bar $left 'One').x; y = (part RustyBar.Bar $left 'One').y }
one; open $panels[0] | Out-Null; click $mine; check 'the button of the window in use brings it to the front' "$(front) $((& $p list | Where-Object { $_ -like 'TestApp|One|*' }) -split '\|' | Select-Object -Index 3)" "$app normal fg"
Start-Process $own @('Two', "$(900 * $k)", "$(100 * $k)", "w=$(500 * $k)", "h=$(300 * $k)", 'aware'); Start-Sleep 2; one; open $panels[1] | Out-Null; click (part RustyBar.Bar $left 'Two'); check 'and that of another one as well' ((& $p list | Where-Object { $_ -like '*fg*' }) -split '\|' | Select-Object -Index 1) 'Two'
one; click $arrow[$left]; keys '+w' 78 '-w' .1500; check 'opened with its keys, it sends the tray away' "$(front) $([bool](part RustyBar.Tray 0 '*'))" "$noti False"; keys '+w' 78 '-w' .700
# ---- an icon that stays on the bars is on both
keep 1; Start-Sleep 6; one
foreach ($b in $left, $right, $left) { $i = part RustyBar.Bar $b 'Icon of Four'; if (!$i) { & $p access RustyBar.Bar $b; "FAIL  no icon on $(side $b)"; $script:fail++; continue }; click $i r; check "an icon on the bar itself, on $(side $b)" (told Four 'right up') $i.rect; one; Start-Sleep 2 }
Stop-Process -Name $name -Force; Get-Process testapp, trays | Stop-Process -Force
"$script:pass passed, $script:fail failed"; Get-Content "$env:RUSTYBAR_HOME\log.txt" | Where-Object { $_ -notlike '*slow: *' }
exit [int]($script:fail -gt 0)
