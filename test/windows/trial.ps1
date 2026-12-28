# What holds the bars up on real Windows, with examples/trial.rs. For machines that are thrown away afterwards.
param([string]$Bar, [string]$Name)
$ErrorActionPreference = 'Continue'
$trial = Join-Path $PSScriptRoot '..\..\bin\trial.exe'; $Bar = (Resolve-Path $Bar).Path
$home_ = Join-Path $env:RUNNER_TEMP "home-$Name"; $env:RUSTYBAR_HOME = $home_
function start-bar { Start-Process $Bar '--quiet'; Start-Sleep 6 }
function stop-bar { & $trial close; Get-Process RustyBar* -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1 }
$script:seen = 0 # lines of the log
function log-of([string]$what, [string]$which) {
  Write-Host "--- $Name, $what"
  $all = @(Get-Content "$home_\log.txt" -Encoding UTF8); $new = @($all | Select-Object -Skip $script:seen); $script:seen = $all.Count
  $new | Select-String $which | Select-Object -Last 40 | ForEach-Object { Write-Host "    $_" }
}
function pins([string[]]$targets) { # the same for every monitor that the file has
  $t = [IO.File]::ReadAllLines("$home_\settings.txt") | Where-Object { $_ -notmatch '^(pin|placed)=' }
  $out = foreach ($l in $t) { $l; if ($l -like 'monitor=*') { $i = 0; foreach ($p in $targets) { $i++; "pin=App $i`t$p`t`t`t" } } }
  [IO.File]::WriteAllLines("$home_\settings.txt", $out)
}
New-Item -ItemType Directory -Force $home_ | Out-Null; [IO.File]::WriteAllText("$home_\settings.txt", "seen=1`r`n")
Write-Host '--- a tray icon without RustyBar'; & $trial icon 300 3
start-bar; & $trial answers 2; stop-bar; log-of 'first start' 'bar on|slow|error'

$apps = 1..20 | ForEach-Object { $f = Join-Path $env:RUNNER_TEMP "p$_.exe"; Copy-Item $trial $f -Force; $f }
pins $apps[0..14]
for ($i = 0; $i -lt 20; $i++) { Start-Process $apps[$i] "window ""Window $i"" $(100 + $i * 150) $(50 + ($i % 5) * 120) 0" }
Start-Sleep 3
start-bar; Start-Sleep 20; stop-bar; log-of '20 windows, nothing changes, 20 s' 'time:|bar pictures|slow'
Start-Process $apps[6] 'window Changing 900 300 100'; Start-Sleep 1
start-bar; Start-Sleep 20; stop-bar; log-of '20 windows, one changes its title 10 times a second, 20 s' 'time:|bar pictures|slow'
Get-Process p7 -ErrorAction SilentlyContinue | Stop-Process -Force

start-bar
Start-Process $trial 'icon 300 25' -NoNewWindow; Start-Sleep 2
Start-Process $trial 'suspend explorer.exe 12' -NoNewWindow; & $trial answers 18; Start-Sleep 6
stop-bar; log-of 'Explorer stands still for 12 s while a program changes its tray icon' 'slow: message|tray|error'

pins (@('\\10.255.255.1\apps\one.exe') + $apps[0..3])
Start-Process $Bar '--quiet'; Start-Sleep 2; & $trial answers 75; & $trial settings $Bar; stop-bar; log-of 'a pin on a network drive that is not there' 'slow: message'
pins $apps[0..3]
$apps | ForEach-Object { Get-Process ([IO.Path]::GetFileNameWithoutExtension($_)) -ErrorAction SilentlyContinue | Stop-Process -Force }
