# Whether RustyBar keeps something for every window that comes and goes. For machines that are thrown away afterwards.
param([string]$Bar, [string]$Name)
$trial = (Resolve-Path (Join-Path $PSScriptRoot '..\..\bin\trial.exe')).Path; $Bar = (Resolve-Path $Bar).Path
$env:RUSTYBAR_HOME = "$env:RUNNER_TEMP\home-leaks"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null
[IO.File]::WriteAllText("$env:RUSTYBAR_HOME\settings.txt", "seen=1`r`n")
Start-Process $Bar '--quiet'; Start-Sleep 8; Write-Host "--- $Name"; & $trial counts 'at the start'
foreach ($i in 1..5) { & $trial churn 45; Start-Sleep 3; & $trial counts "after $($i * 45) s" }
Start-Sleep 25; & $trial counts 'after a rest'
Get-Content "$env:RUSTYBAR_HOME\log.txt" | Select-String 'shared data|error|stood still|crash' | Select-Object -First 20 | ForEach-Object { "    $_" }
& $trial close; Get-Process RustyBar*, trial -ErrorAction SilentlyContinue | Stop-Process -Force
