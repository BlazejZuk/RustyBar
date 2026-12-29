# The button of an app keeps its picture, whatever its windows show. Only real Windows can tell: Wine gives nobody the icon of another program's window.
#   faces.ps1 -Bar path -Tools folder [-Print]: with this RustyBar, and with the pictures of the buttons in the log
param([string]$Bar = './lab/RustyBar.exe', [string]$Tools = './lab/examples', [switch]$Print)
$ErrorActionPreference = 'Continue'
$faces = (Resolve-Path "$Tools/faces.exe").Path; $t = "$env:RUNNER_TEMP\faces"; New-Item -ItemType Directory -Force $t, C:\lab | Out-Null
foreach ($n in 'loose', 'quiet', 'group') { Copy-Item "$Tools/testapp.exe" "C:\lab\$n.exe" } # programs that Start does not know
$script:pass = 0; $script:fail = 0; $script:n = 0
function check($what, $got, $want) { if ("$got" -eq "$want") { "ok    $what"; $script:pass++ } else { "FAIL  ${what}: got '$got', expected '$want'"; $script:fail++ } }
function look($name) { Start-Sleep -Milliseconds 300; $script:n++; (& $faces bar $name "$t\$('{0:d2}' -f $script:n)-$($name -replace '\W')-.png") -join ' | ' } # the left bar | the right one, each with its own scaling
function both($colour) { $one = (@($colour) * 9) -join ' '; "$one | $one" }
$shell = New-Object -ComObject Shell.Application
function folders { , @($shell.Windows() | Where-Object { $_.FullName -like '*explorer.exe' }) }
function close { (folders) | ForEach-Object { $_.Quit() }; Start-Sleep 2 }
$name = [IO.Path]::GetFileNameWithoutExtension($Bar); $env:RUSTYBAR_HOME = "$t\settings-$name"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null; $c = "$env:RUSTYBAR_HOME\settings.txt"
& $faces windows; "seen=1" | Set-Content $c; Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 5; Stop-Process -Name $name -Force; Start-Sleep 1 # the first start writes down which monitors there are
$text = (Get-Content $c) -notmatch '^pin='; 'rustybar design 1', 'labels=0', 'group=1', 'allMonitors=1' | Set-Content "$env:RUSTYBAR_HOME\design.txt"
$text | ForEach-Object { $_; if ($_ -like 'monitor=*') { "pin=File Explorer`tC:\Windows\explorer.exe`t`tMicrosoft.Windows.Explorer`tC:\Windows" } } | Set-Content $c
Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 5
$own = look 'File Explorer'; "File Explorer while it is closed: $own"; check 'File Explorer has a button on both bars' ($own -split ' \| ' -ne '').Count 2
$me = [Environment]::GetFolderPath('UserProfile'); 'some text' | Set-Content C:\lab\note.txt
$places = [ordered]@{ Downloads = "$me\Downloads"; Pictures = "$me\Pictures"; Documents = "$me\Documents"; 'This PC' = 'shell:MyComputerFolder'; lab = 'C:\lab' }
foreach ($p in $places.Keys) {
    Start-Process explorer.exe $places[$p]; Start-Sleep 4; if ($p -eq 'Pictures') { & $faces windows }
    check "File Explorer keeps its icon when it opens $p" (look 'File Explorer') $own; close
}
Start-Process explorer.exe C:\lab; Start-Sleep 4
foreach ($p in 'Downloads', 'Pictures', 'This PC') { (folders)[0].Navigate($places[$p]); Start-Sleep 4; check "and when it goes to $p" (look 'File Explorer') $own }
Start-Process control.exe; Start-Sleep 5
check 'the control panel has a button of its own, and its own icon' "$((look 'Control Panel') -notin '', $own) $((look 'File Explorer') -eq $own)" 'True True'; close
# Windows that nobody but themselves knows: their icon has a moment to come, then it stays
$run = { param($exe, $title, $rest) Start-Process "C:\lab\$exe.exe" (@($title, 300, 300) + $rest) }
& $run quiet Quiet 'dyes=FF0000,3000,00FF00', quietly; & $run loose Loose 'dyes=0000FF,3000,00FFFF,12000,FF00FF'; & $run group First 'dyes=FF0000'; Start-Sleep 1; & $run group Second 'dyes=0000FF'; Start-Sleep 1
check 'a program that Start does not know has the icon of its window' (look 'Loose') (both 0000FF)
check 'one button for two windows has the icon of the first' (look 'group') (both FF0000)
Start-Sleep 5; check 'an icon that comes a moment later counts' (look 'Loose+') (both 00FFFF)
Start-Sleep 6; check 'also one without a new title' (look 'Quiet') (both 00FF00)
Start-Sleep 5; check 'what comes after that does not' (look 'Loose++') (both 00FFFF)
Get-Process loose, quiet, group -ErrorAction SilentlyContinue | Stop-Process -Force
# Ordinary programs, to look at
$git = "$env:ProgramFiles\Git\cmd\git-gui.exe"; $chrome = "$env:ProgramFiles\Google\Chrome\Application\chrome.exe"
Start-Process regedit.exe; Start-Process mmc.exe devmgmt.msc; Start-Process charmap.exe; Start-Process notepad.exe; if (Test-Path $git) { Start-Process $git -WorkingDirectory $PWD }; if (Test-Path $chrome) { Start-Process $chrome '--no-first-run --no-default-browser-check' }
Start-Sleep 12; & $faces windows; foreach ($x in 'Registry', 'Device Manager', 'Character', 'otepad', 'Git Gui', 'Chrome') { "${x}: $(look $x)" }
Get-Process regedit, mmc, charmap, notepad, wish, chrome -ErrorAction SilentlyContinue | Stop-Process -Force
Stop-Process -Name $name -Force; "$script:pass passed, $script:fail failed"; Get-Content "$env:RUSTYBAR_HOME\log.txt" -ErrorAction SilentlyContinue | Select-Object -Last 25
if ($Print) { Get-ChildItem $t -Filter *.png | Sort-Object Name | ForEach-Object { "PIC $name-$($_.Name) $([Convert]::ToBase64String([IO.File]::ReadAllBytes($_.FullName)))"; Remove-Item $_.FullName } }
exit [int]($script:fail -gt 0)
