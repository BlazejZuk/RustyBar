# Two questions about tray icons that RustyBar comes too late for. For machines that are thrown away afterwards.
param([string]$Bar)
$ErrorActionPreference = 'Continue'
$trial = (Resolve-Path (Join-Path $PSScriptRoot '..\..\bin\trial.exe')).Path; $Bar = (Resolve-Path $Bar).Path
$tmp = $env:RUNNER_TEMP; $env:RUSTYBAR_HOME = "$tmp\home-ideas"

Write-Host '--- 1. may a program without administrator rights have itself started at sign-in by the Task Scheduler?'
@'
$who = [Security.Principal.WindowsPrincipal][Security.Principal.WindowsIdentity]::GetCurrent()
"administrator: " + $who.IsInRole([Security.Principal.WindowsBuiltInRole]::Administrator)
$me = [Security.Principal.WindowsIdentity]::GetCurrent().Name
foreach ($u in @($me, $null)) {
  try {
    $t = if ($u) { New-ScheduledTaskTrigger -AtLogOn -User $u } else { New-ScheduledTaskTrigger -AtLogOn }
    $s = New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit 0 -Priority 5
    Register-ScheduledTask -TaskName "Trial$([int][bool]$u)" -Trigger $t -Settings $s -Action (New-ScheduledTaskAction -Execute 'notepad.exe') -ErrorAction Stop | Out-Null
    "for " + $(if ($u) { 'this user' } else { 'everybody' }) + ": registered"
  } catch { "for " + $(if ($u) { 'this user' } else { 'everybody' }) + ": " + $_.Exception.Message }
}
'@ | Set-Content "$tmp\task.ps1"
cmd /c "runas /trustlevel:0x20000 ""cmd /c powershell -NoProfile -ExecutionPolicy Bypass -File $tmp\task.ps1 > $tmp\task.txt 2>&1""" | Out-Null
Start-Sleep 12; Get-Content "$tmp\task.txt"
Get-ScheduledTask -TaskName 'Trial*' -ErrorAction SilentlyContinue | ForEach-Object { "  $($_.TaskName): $($_.State), user $([bool]$_.Principal.UserId), $($_.Principal.RunLevel)" }

Write-Host '--- 2. an icon from before RustyBar, of a program that does not hand it in again'
Start-Process $trial 'icon 100000 70' -NoNewWindow; Start-Sleep 4
New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null; [IO.File]::WriteAllText("$env:RUSTYBAR_HOME\settings.txt", "seen=1`r`n")
Start-Process $Bar '--quiet'; Start-Sleep 6
Get-Content "$env:RUSTYBAR_HOME\log.txt" | Select-String 'tray icon' | ForEach-Object { "    $_" }
Add-Type -AssemblyName UIAutomationClient, UIAutomationTypes
Add-Type 'using System; using System.Runtime.InteropServices; public class W { [DllImport("user32.dll", CharSet=CharSet.Unicode)] public static extern IntPtr FindWindowExW(IntPtr p, IntPtr a, string c, string t); [DllImport("user32.dll")] public static extern int GetWindowThreadProcessId(IntPtr h, out int p); [DllImport("user32.dll")] public static extern bool IsWindowVisible(IntPtr h); }'
$h = [IntPtr]::Zero; $tray = $null
while (($h = [W]::FindWindowExW([IntPtr]::Zero, $h, 'Shell_TrayWnd', $null)) -ne [IntPtr]::Zero) { $p = 0; [void][W]::GetWindowThreadProcessId($h, [ref]$p); $n = (Get-Process -Id $p).ProcessName; "window of $n, visible: $([W]::IsWindowVisible($h))"; if ($n -eq 'explorer') { $tray = $h } }
$e = [Windows.Automation.AutomationElement]::FromHandle($tray)
$all = $e.FindAll('Descendants', [Windows.Automation.Condition]::TrueCondition)
"Explorer's taskbar tells of $($all.Count) things"
foreach ($i in $all) { $c = $i.Current; if ($c.ClassName -like 'SystemTray*' -or $c.AutomationId -like '*Tray*' -or $c.AutomationId -like '*Notify*') { "  $($c.ClassName) | $($c.AutomationId) | $(($c.Name -split "`n")[0]) | $(($i.GetSupportedPatterns() | ForEach-Object { $_.ProgrammaticName -replace 'PatternIdentifiers.Pattern' }) -join ' ')" } }
$one = $all | Where-Object { $_.Current.Name -like 'Text 1*' } | Select-Object -First 1
if ($one) { 'found the icon, pressing it'; try { $one.GetCurrentPattern([Windows.Automation.InvokePattern]::Pattern).Invoke() } catch { "$($_.Exception.Message)" }; Start-Sleep 2 } else { 'the icon is not in there (it may be in the hidden ones)' }
'what the registry keeps of it:'
Get-ChildItem 'HKCU:\Control Panel\NotifyIconSettings' -ErrorAction SilentlyContinue | ForEach-Object { $v = Get-ItemProperty $_.PSPath; if ($v.ExecutablePath -like '*trial.exe') { $v.PSObject.Properties | Where-Object { $_.Name -notlike 'PS*' } | ForEach-Object { "  $($_.Name) = $(if ($_.Value -is [byte[]]) { "$($_.Value.Length) bytes" } else { $_.Value })" } } }
& $trial close; Get-Process RustyBar*, trial -ErrorAction SilentlyContinue | Stop-Process -Force
