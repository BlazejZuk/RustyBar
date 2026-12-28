# How many presses of a mouse button a program notices that only asks now and then, and what the other ways cost. 60 presses each.
$p = (Resolve-Path (Join-Path $PSScriptRoot '..\..\target\release\examples\press.exe')).Path
function Try-It($what, $others) {
  $o = @($others | ForEach-Object { Start-Process $p $_ -NoNewWindow -PassThru }); $j = Start-Process $p $what -NoNewWindow -PassThru
  Start-Sleep 1; & $p send 60; $j.WaitForExit(); $o | ForEach-Object { $_.WaitForExit() }
}
Write-Host '--- in batches: 8 ms and 15 ms apart, both at once'; Try-It 'batch 28 8' @('batch 28 15')
foreach ($us in 900, 60) {
  Write-Host "--- what it costs while the mouse moves, $us microseconds apart"
  foreach ($w in 'raw 10', 'batch 10 8', 'batch 10 15', 'hook 10') { $j = Start-Process $p $w -NoNewWindow -PassThru; & $p move 8 $us; $j.WaitForExit() }
}
