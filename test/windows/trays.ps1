param([string]$Bar = '', [string]$Tools = './lab/examples', [int]$W = 1920, [int]$H = 1080, [int[]]$Scales = @())
$ErrorActionPreference = 'Continue'
$p = (Resolve-Path "$Tools/probe.exe").Path; $y = (Resolve-Path "$Tools/trays.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path; $k = $W / 1920
$t = "$env:RUNNER_TEMP\trays"; $env:RUSTYBAR_HOME = "$t\settings"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null
$name = [IO.Path]::GetFileNameWithoutExtension($Bar)
foreach ($x in 'WWAHost', 'wsl', 'copilotapp', 'UserOOBEBroker', 'CloudExperienceHost*') { Get-Process $x -ErrorAction SilentlyContinue | Stop-Process -Force }
& $p hide CASCADIA_HOSTING_WINDOW_CLASS ConsoleWindowClass '#32770' Shell_OOBEProxy UserOOBEWindowClass
function play { (& $p play @args) -join ' | ' }
function panels($what) { "  ${what}: $((& $y panels | Where-Object { $_ -match 'seen' }) -join ' ; ') || front $(& $y front)" }
function click($x, $yy, $b = 'l') { if ($b -eq 'l') { & $p click ([int]$x) ([int]$yy) } else { & $p click ([int]$x) ([int]$yy) $b }; Start-Sleep -Milliseconds 900 }
function part($class, $nth, $like) { foreach ($l in (& $p access $class $nth)) { $f = $l -split '\|'; if ($f.Count -ge 7 -and $f[3] -like $like) { $r = $f[6].Trim() -split ','; return [pscustomobject]@{ x = [int]$r[0] + [int]$r[2] / 2; y = [int]$r[1] + [int]$r[3] / 2; rect = "$($f[6].Trim())" } } } }
Start-Process $own @('One', "$(100 * $k)", "$(100 * $k)", 'aware'); Start-Sleep 1
Start-Process $y @('icon', 'Four', '4', "$t\four.txt"); Start-Process $y @('icon', 'Zero', '0', "$t\zero.txt"); Start-Process $y @('icon', 'Three', '3', "$t\three.txt"); Start-Sleep 2
'=== without RustyBar'; Get-Content "$t\four.txt", "$t\zero.txt", "$t\three.txt"
'--- what programs ask the taskbar'
Start-Process $y @('spy', "$t\spy.txt", '6000'); Start-Sleep 1; Start-Process $y @('icon', 'Seen', '4', "$t\seen.txt"); Start-Sleep 6; Get-Content "$t\spy.txt"; '-'; Get-Content "$t\seen.txt"
'--- Windows'' own panels with Windows'' own taskbar; a click on its empty space'
foreach ($x in @(@('n', 78), @('a', 65), @('w', 87), @('s', 83), @('tab', 9), @('start', 0))) {
    if ($x[1]) { play '+w' $x[1] '-w' .2000 | Out-Null } else { play '+w' '-w' .2000 | Out-Null }
    panels "$($x[0]) open"; click (60 * $k) ($H - 15 * $k); panels 'then a click on the taskbar'; play 27 .700 | Out-Null; click (300 * $k) (250 * $k)
}
'--- icons on the taskbar itself'
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' | ForEach-Object { if ((Get-ItemProperty $_.PSPath).ExecutablePath -like '*trays.exe') { "promoted $($_.PSChildName)"; Set-ItemProperty $_.PSPath IsPromoted 1 -Type DWord } }
Start-Sleep 2
Start-Process $y @('icon', 'Big', '4', "$t\big.txt"); Start-Sleep 2; Get-Content "$t\big.txt"
$at = (Get-Content "$t\big.txt" | Where-Object { $_ -match 'icon (\d+),(\d+),(\d+),(\d+)' } | Select-Object -Last 1); if ($at -match 'icon (\d+),(\d+),(\d+),(\d+)') { $mx = ([int]$Matches[1] + [int]$Matches[3]) / 2; $my = ([int]$Matches[2] + [int]$Matches[4]) / 2; "clicking $mx,$my"; click $mx $my r; click $mx $my; '-'; Get-Content "$t\big.txt" }
Get-Process trays | Stop-Process -Force; Remove-Item "$t\*.txt"; Start-Sleep 1
if (!$Bar) { exit 0 }
'=== with RustyBar'
'seen=1' | Set-Content "$env:RUSTYBAR_HOME\settings.txt"; 'rustybar design 1', 'labels=0' | Set-Content "$env:RUSTYBAR_HOME\design.txt"
Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 5
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' | ForEach-Object { if ((Get-ItemProperty $_.PSPath).ExecutablePath -like '*trays.exe') { Set-ItemProperty $_.PSPath IsPromoted 0 -Type DWord } }
Start-Process $y @('icon', 'Four', '4', "$t\four.txt", 'menu'); Start-Process $y @('icon', 'Zero', '0', "$t\zero.txt", 'menu'); Start-Sleep 5
& $p access RustyBar.Bar 0; & $p access RustyBar.Bar 1
foreach ($b in 0, 1) {
    $c = part RustyBar.Bar $b 'Show hidden*'; "--- bar $b, arrow at $($c.rect)"
    click $c.x $c.y; $all = & $p access RustyBar.Tray; $all
    foreach ($l in $all) { if ($l -match 'Test icon\|.*\|(-?\d+),(-?\d+),(\d+),(\d+)\s*$') { click ([int]$Matches[1] + [int]$Matches[3] / 2) ([int]$Matches[2] + [int]$Matches[4] / 2) r; (& $p list | Where-Object { $_ -like 'TrayMenu*' }); click $c.x $c.y; click $c.x $c.y } }
    if (& $p access RustyBar.Tray) { click $c.x $c.y }
    Get-Content "$t\four.txt", "$t\zero.txt"
}
'--- Windows'' own panels; a click on the arrow of each bar'
foreach ($b in 0, 1) {
    $c = part RustyBar.Bar $b 'Show hidden*'
    foreach ($x in @(@('n', 78), @('a', 65), @('w', 87), @('s', 83), @('tab', 9), @('start', 0))) {
        if ($x[1]) { play '+w' $x[1] '-w' .2000 | Out-Null } else { play '+w' '-w' .2000 | Out-Null }
        panels "$($x[0]) open"; click $c.x $c.y; panels 'then a click on the arrow'; if (& $p access RustyBar.Tray) { click $c.x $c.y }; play 27 .700 | Out-Null; click (300 * $k) (250 * $k); panels 'after'
    }
}
Stop-Process -Name $name -Force; Get-Process testapp, trays | Stop-Process -Force
Get-Content "$env:RUSTYBAR_HOME\log.txt"
