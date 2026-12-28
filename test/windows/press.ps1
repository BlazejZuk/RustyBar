# How many presses of a mouse button a program notices that only asks now and then, and what the other ways cost. 60 presses each.
$p = (Resolve-Path (Join-Path $PSScriptRoot '..\..\target\release\examples\press.exe')).Path
function Try-It($what, $others) {
  $o = @($others | ForEach-Object { Start-Process $p $_ -NoNewWindow -PassThru }); $j = Start-Process $p $what -NoNewWindow -PassThru
  Start-Sleep 1; & $p send 60; $j.WaitForExit(); $o | ForEach-Object { $_.WaitForExit() }
}
Write-Host '--- nobody else asks'; Try-It 'look 28 150' @(); Try-It 'look 28 500' @()
Write-Host '--- another part of the same program asks too'; Try-It 'two 28 150' @()
Write-Host '--- another program asks too (the second line is that one)'; Try-It 'look 28 150' @('look 28 40')
Write-Host '--- Windows tells (raw), or asks (hook)'; Try-It 'raw 28' @('hook 28')
Write-Host '--- what those cost while the mouse moves a thousand times a second'
foreach ($w in 'raw 10', 'hook 10') { $j = Start-Process $p $w -NoNewWindow -PassThru; & $p move 8; $j.WaitForExit() }
