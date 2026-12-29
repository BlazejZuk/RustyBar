# Alt + Tab on real Windows with two monitors: Windows' own window for it, and that of RustyBar.
#   tabs.ps1 -Tools folder [-Bar path]: without a bar it only prints what Windows does
param([string]$Bar = '', [string]$Tools = './lab/examples', [int]$W = 1920, [int]$H = 1080, [int[]]$Scales = @())
$ErrorActionPreference = 'Continue'
$p = (Resolve-Path "$Tools/probe.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path; $k = $W / 1920
function app($name, $x, $y, $rest = 'aware') { Start-Process $own @($name, "$($x * $k)", "$($y * $k)", "w=$(500 * $k)", "h=$(300 * $k)", 'aware', $rest); Start-Sleep 1 }
function at($x, $y) { "@$([int]($x * $k)),$([int]($y * $k))" }
function on($x, $y) { & $p click ([int]($x * $k)) ([int]($y * $k)); Start-Sleep -Milliseconds 300 }
& $p hide CASCADIA_HOSTING_WINDOW_CLASS ConsoleWindowClass '#32770' Shell_OOBEProxy UserOOBEWindowClass
app One 50 100; app Two 700 100; app Three 1970 100; app Four 2620 100
on 200 300; on 850 300; on 2120 300; on 2770 300
& $p list
'--- held on the left monitor'; & $p play (at 300 700) '+a' 9 .900 '?' '-a' .500 '?'
'--- held on the right monitor'; & $p play (at 2220 700) '+a' 9 .900 '?' 9 .200 '?' '-a' .500 '?'
'--- when it shows'; & $p play '+a' 9 '=XamlExplorerHostIslandWindow' .500 27 '-a' .500 '?'
'--- a quick tap'; & $p play '+a' 9 '-a' .500 '?'
'--- one minimized'; & $p min One; Start-Sleep 1; & $p play '+a' 9 .900 '?' 27 .300 '?' '-a' .300 '?'
'--- the one in use minimized'; on 850 300; & $p min Two; Start-Sleep 1; & $p play '?' '+a' 9 .900 '?' '-a' .500 '?'
'--- one always in front'; app Top 50 600 'front'; on 2120 300; & $p play '+a' 9 .900 '?' 27 '-a' .300 '?'
'--- it stays'; & $p play '+c' '+a' 9 '-a' '-c' .900 '?' 27 .300 '?'
'--- with Start open'; & $p play '+w' '-w' .1500 '?' '+a' 9 .900 '?' '-a' .500 '?'
exit 0
