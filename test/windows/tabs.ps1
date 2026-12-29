# Alt + Tab on real Windows with two monitors: Windows' own window for it, and that of RustyBar.
#   tabs.ps1 -Tools folder [-Bar path]: without a bar it only prints what Windows does
param([string]$Bar = '', [string]$Tools = './lab/examples')
$ErrorActionPreference = 'Continue'
$p = (Resolve-Path "$Tools/probe.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path
Add-Type -AssemblyName System.Windows.Forms; $w = [System.Windows.Forms.Screen]::PrimaryScreen.Bounds.Width
Get-Process | Where-Object { $_.MainWindowTitle } | ForEach-Object { "open: $($_.ProcessName)" }
function app($name, $x, $y, $rest) { Start-Process $own (@($name, $x, $y, 'w=500', 'h=300') + $rest); Start-Sleep 1 }
app One 50 100; app Two 700 100; app Three ($w + 50) 100; app Four ($w + 700) 100
foreach ($at in @(200, 300), @(850, 300), @(($w + 200), 300), @(($w + 850), 300)) { & $p click $at[0] $at[1] }
& $p list
'--- held on the left monitor'; & $p play '@300,600' '+a' 9 .900 '?' '-a' .500 '?'
'--- held on the right monitor'; & $p play "@$($w + 300),600" '+a' 9 .900 '?' 9 .200 '?' '-a' .500 '?'
'--- a quick tap'; & $p play '+a' 9 '-a' .500 '?'
'--- one minimized'; & $p min One; Start-Sleep 1; & $p play '+a' 9 .900 '?' 27 .300 '?' '-a' .300 '?'
'--- the one in use minimized'; & $p click 850 300; & $p min Two; Start-Sleep 1; & $p play '?' '+a' 9 .900 '?' '-a' .500 '?'
'--- one always in front'; app Top 50 500 'front'; & $p click ($w + 200) 300; & $p play '+a' 9 .900 '?' 27 '-a' .300 '?'
'--- it stays'; & $p play '+c' '+a' 9 '-a' '-c' .900 '?' 27 .300 '?'
exit 0
