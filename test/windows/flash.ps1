# Opens real programs and files from a folder on the right monitor, after they were last on the left one, and tells whether they showed there first.
#   flash.ps1 -Set own|code|files|apps|bar|desktop -Bar path: which ones (the last two from the bar and the desktop of the right monitor), and with which RustyBar (none: without)
#   flash.ps1 -Set twins -App firefox|chrome|edge|code: with two windows of a program, one on each monitor. What is opened on the right one belongs into the window there
param([string]$Set = 'own', [string]$App = '', [string]$Bar = '', [string]$Rules = '', [string]$Tools = './lab/debug/examples')
$ErrorActionPreference = 'Continue'; $ProgressPreference = 'SilentlyContinue' # downloads take ten times as long with it
$flash = (Resolve-Path "$Tools/flash.exe").Path; $own = (Resolve-Path "$Tools/testapp.exe").Path
$t = $env:RUNNER_TEMP; $shots = "$t\shots"; New-Item -ItemType Directory -Force $shots, 'C:\lab' | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function shot($name) { try { $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $i.Size); $i.Save("$shots\$name.png"); $g.Dispose(); $i.Dispose() } catch { Write-Host "no picture: $_" } }
$ws = New-Object -ComObject WScript.Shell
function link($name, $to, $with) { $l = $ws.CreateShortcut("C:\lab\$name.lnk"); $l.TargetPath = $to; $l.Arguments = $with; $l.Save() }
$arm = $env:RUNNER_ARCH -eq 'ARM64'
function getCode { $zip = "$t\code.zip"; Invoke-WebRequest "https://update.code.visualstudio.com/latest/win32-$(if ($arm) { 'arm64' } else { 'x64' })-archive/stable" -OutFile $zip; New-Item -ItemType Directory -Force C:\code | Out-Null; tar -xf $zip -C C:\code }
$runs = @(); $hows = 'click', 'enter'; $pins = @()
switch ($Set) {
    'code' {
        getCode
        link 'vscode' 'C:\code\Code.exe' '--user-data-dir C:\codedata --disable-extensions --skip-welcome --skip-release-notes --disable-workspace-trust'
        $runs = @('vscode.lnk', 'max'), @('vscode.lnk', 'normal'), @('vscode.lnk', 'max'), @('vscode.lnk', 'max')
    }
    'files' {
        'some text' | Set-Content C:\lab\note.txt
        $b = New-Object System.Drawing.Bitmap 1600, 1000; $g = [System.Drawing.Graphics]::FromImage($b); $g.Clear([System.Drawing.Color]::SteelBlue); $b.Save('C:\lab\picture.png'); $g.Dispose(); $b.Dispose()
        Copy-Item C:\Windows\Media\Alarm01.wav C:\lab\sound.wav
        '<h1>A page</h1>' | Set-Content C:\lab\page.html
        "%PDF-1.1`n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj`n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj`n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]>>endobj`ntrailer<</Root 1 0 R>>" | Set-Content C:\lab\paper.pdf
        "@echo off`r`nping -n 5 127.0.0.1 >nul" | Set-Content C:\lab\batch.bat
        link 'paint' 'mspaint.exe' ''; link 'calc' 'calc.exe' ''; link 'registry' 'C:\Windows\regedit.exe' ''; link 'charmap' 'charmap.exe' ''
        "[InternetShortcut]`r`nURL=ms-settings:display" | Set-Content C:\lab\settings.url
        $runs = @('note.txt', 'normal'), @('note.txt', 'max'), @('picture.png', 'max'), @('sound.wav', 'normal'), @('page.html', 'normal'), @('paper.pdf', 'max'), @('batch.bat', 'normal'), @('paint.lnk', 'normal'), @('calc.lnk', 'normal'), @('charmap.lnk', 'normal'), @('settings.url', 'normal')
    }
    'apps' { # what else the machines have, and Windows' own
        foreach ($a in @('chrome', "$env:ProgramFiles\Google\Chrome\Application\chrome.exe", '--no-first-run --no-default-browser-check --user-data-dir=C:\chromedata'), @('firefox', "$env:ProgramFiles\Mozilla Firefox\firefox.exe", '-no-remote'), @('edge', "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", '--no-first-run --user-data-dir=C:\edgedata'), @('git', "$env:ProgramFiles\Git\cmd\git-gui.exe", ''), @('info', 'msinfo32.exe', ''), @('power', 'powershell.exe', ''), @('tasks', 'taskmgr.exe', ''), @('console', 'mmc.exe', ''), @('wordpad', 'write.exe', '')) {
            if ($a[1] -notmatch '\\' -or (Test-Path $a[1])) { link $a[0] $a[1] $a[2]; $runs += , @("$($a[0]).lnk", 'normal') } else { Write-Host "no $($a[0]) here" }
        }
    }
    'own' {
        # stand-ins for each way in which a program can show its window
        link 'busy' $own 'Busy 100 100 deaf=200'; link 'busymax' $own 'Busy 100 100 deaf=200 max'; link 'placed' $own 'Placed 100 100 placed'; link 'placedbusy' $own 'Placed 100 100 placed deaf=200'
        link 'placedmax' $own 'Placed 100 100 placed max deaf=100'; link 'born' $own 'Born 100 100 born deaf=100'; link 'hides' $own 'Hides 100 100 hides=100'; link 'jump' $own 'Jump 100 100 jump=1500'
        link 'asks' $own 'Asks 100 100 asks'; link 'asksalone' $own 'Asks 100 100 asks=alone'; link 'quick' $own 'Quick 100 100'; link 'splash' $own 'Splash 100 100 splash'
        link 'aware' $own 'Aware 100 100 aware'; link 'awarebusy' $own 'Aware 100 100 aware deaf=300'; link 'awaremax' $own 'Aware 100 100 aware max deaf=300'; link 'awareplaced' $own 'Aware 100 100 aware placed deaf=300'; link 'awarehangs' $own 'Aware 100 100 aware deaf=4000'
        $runs = 'quick', 'busy', 'busymax', 'placed', 'placedbusy', 'placedmax', 'born', 'hides', 'jump', 'asks', 'asksalone', 'splash', 'aware', 'awarebusy', 'awaremax', 'awareplaced', 'awarehangs' | ForEach-Object { , @("$_.lnk", 'none') }
    }
    'bar' { # each with a program of its own, or they would share a button
        $hows = @('bar'); $i = 0
        foreach ($a in @('Quick', ''), @('Busy', 'deaf=200'), @('Placed', 'placed deaf=200'), @('Aware', 'aware placed deaf=300'), @('Max', 'placed max deaf=100'), @('Asks', 'asks'), @('Splash', 'splash')) {
            $i++; Copy-Item $own "C:\lab\own$i.exe"; $pins += "pin=$($a[0])`tC:\lab\own$i.exe`t$($a[0]) 100 100 $($a[1])`t`tC:\lab"; $runs += , @($a[0], 'none')
        }
        $pins += "pin=Characters`tC:\Windows\System32\charmap.exe`t`t`tC:\lab", "pin=System`tC:\Windows\System32\msinfo32.exe`t`t`tC:\lab"; $runs += @('Characters', 'none'), @('System', 'none')
    }
    'desktop' {
        $hows = @('desktop'); $desk = [Environment]::GetFolderPath('Desktop'); Get-ChildItem $desk, 'C:\Users\Public\Desktop' -Filter *.lnk | Remove-Item -ErrorAction SilentlyContinue
        'some text' | Set-Content C:\lab\note.txt
        link 'busy' $own 'Busy 100 100 deaf=200'; link 'aware' $own 'Aware 100 100 aware placed deaf=300'; link 'quick' $own 'Quick 100 100'; link 'asks' $own 'Asks 100 100 asks'; link 'charmap' 'charmap.exe' ''
        foreach ($n in 'quick.lnk', 'busy.lnk', 'aware.lnk', 'asks.lnk', 'charmap.lnk', 'note.txt') { Copy-Item "C:\lab\$n" $desk; $runs += , @($n, 'none') }
        Start-Sleep 3
    }
}
if ($Set -eq 'twins') {
    $desk = [Environment]::GetFolderPath('Desktop'); Get-ChildItem $desk, 'C:\Users\Public\Desktop' -Filter *.lnk | Remove-Item -ErrorAction SilentlyContinue
    $kind = if ($App -eq 'code') { 'txt' } else { 'pdf' }
    $exe, $with, $new = switch ($App) {
        'firefox' {
            $f = "$env:ProgramFiles\Mozilla Firefox"; New-Item -ItemType Directory -Force "$f\distribution" | Out-Null
            '{"policies":{"DontCheckDefaultBrowser":true,"OverrideFirstRunPage":"","OverridePostUpdatePage":"","DisableAppUpdate":true,"SkipTermsOfUse":true,"DisableTelemetry":true,"DisableProfileImport":true}}' | Set-Content "$f\distribution\policies.json"
            "$f\firefox.exe", '-osint -url', '-new-window'
        }
        'chrome' { "$env:ProgramFiles\Google\Chrome\Application\chrome.exe", '--no-first-run --no-default-browser-check --user-data-dir=C:\chromedata', '--new-window' }
        'edge' { "${env:ProgramFiles(x86)}\Microsoft\Edge\Application\msedge.exe", '--no-first-run --user-data-dir=C:\edgedata', '--new-window' }
        'code' { getCode; 'C:\code\Code.exe', '--user-data-dir C:\codedata --disable-extensions --skip-welcome --skip-release-notes --disable-workspace-trust', '--new-window' }
    }
    foreach ($i in 1..12) {
        if ($kind -eq 'pdf') { "%PDF-1.1`n1 0 obj<</Type/Catalog/Pages 2 0 R>>endobj`n2 0 obj<</Type/Pages/Kids[3 0 R]/Count 1>>endobj`n3 0 obj<</Type/Page/Parent 2 0 R/MediaBox[0 0 300 300]>>endobj`ntrailer<</Root 1 0 R>>" | Set-Content "C:\lab\p$i-.pdf" } else { 'text' | Set-Content "C:\lab\p$i-.txt" }
        link "f$i" $exe "$with C:\lab\p$i-.$kind"; Copy-Item "C:\lab\f$i.lnk" $desk
    }
    $pins += "pin=Paper`t$exe`t$with C:\lab\p8-.$kind`t`tC:\lab"; Start-Process $own 'Other 100 100'
    'one' | Set-Content C:\lab\one.txt; 'two' | Set-Content C:\lab\two.txt
    foreach ($n in 'one', 'two') { Start-Process $exe "$(if ($App -ne 'firefox') { $with }) $new C:\lab\$n.txt"; Start-Sleep $(if ($n -eq 'one') { 15 } else { 5 }) }
}
shot "$Set-before"
if ($Set -eq 'own') { & $flash open 'C:\lab\quick.lnk' click 1 3000 'without RustyBar' } # it has to show that something is seen there
if ($Bar) {
    $env:RUSTYBAR_HOME = "$t\bar"; New-Item -ItemType Directory -Force $env:RUSTYBAR_HOME | Out-Null; 'seen=1' | Set-Content "$env:RUSTYBAR_HOME\settings.txt"; if ($Rules) { $Rules | Set-Content "$env:RUSTYBAR_HOME\rules.txt" }
    Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 4
    if ($pins) { # the first start has written down which monitors there are
        Stop-Process -Name RustyBar -Force; Start-Sleep 1; $c = "$env:RUSTYBAR_HOME\settings.txt"
        (Get-Content $c) -notmatch '^pin=' | ForEach-Object { $_; if ($_ -like 'monitor=*') { $pins } } | Set-Content $c; Start-Process (Resolve-Path $Bar) '--quiet'; Start-Sleep 4
    }
    shot "$Set-bars"
    if ($Set -eq 'bar') { # what it costs while nobody does anything, and while the mouse moves; in percent of one processor
        function cost($what, $do) { Start-Sleep 2; $c = { (Get-Process RustyBar | Measure-Object CPU -Sum).Sum }; $a = & $c; $w = [Diagnostics.Stopwatch]::StartNew(); while ($w.ElapsedMilliseconds -lt 15000) { & $do }; $b = & $c; '{0}: {1:n2} %' -f $what, (100 * ($b - $a) / $w.Elapsed.TotalSeconds) }
        Start-Sleep 20; cost 'at rest' { Start-Sleep 1 }
        $m = Add-Type -PassThru -Name Mouse -MemberDefinition '[DllImport("user32")] public static extern void mouse_event(uint f, int x, int y, uint d, UIntPtr e);'
        $script:x = 3; cost 'with the mouse' { $script:x = -$script:x; $m::mouse_event(1, $script:x, 0, 0, [UIntPtr]::Zero); Start-Sleep -Milliseconds 15 }
    }
}
if ($Set -eq 'twins') {
    $i = 0; $name = "$(Split-Path -Leaf $exe)".ToLower()
    foreach ($r in 'click', 'enter', 'enter still', 'enter again', 'enter max', 'desktop', 'enter') {
        $i++; $how, $state = -split $r; & $flash twins $name $(if ($how -eq 'bar') { 'Paper' } elseif ($how -eq 'desktop') { "$desk\f$i.lnk" } else { "C:\lab\f$i.lnk" }) $how 1 5000 "p$i-" "$App $r" "$state"; if ($i -lt 5) { shot "twins-$App-$i" }
    }
}
if ($App -eq 'firefox') { Start-Process $exe '-private-window C:\lab\one.txt'; Start-Sleep 6; & $flash ids firefox.exe }
if ($App -eq 'chrome') { Start-Process $exe "$with --incognito C:\lab\one.txt"; Start-Sleep 6; & $flash ids chrome.exe }
if ($Set -eq 'keys') { link 'quick' $own 'Quick 100 100'; Start-Sleep 11
    if ($App -eq 'chrome') { foreach ($m in 0, 0, 4, 1, 3, 1, 3) { & $flash keys $m C:\lab\quick.lnk plain }
        foreach ($m in 0, 0, 1, 2, 3, 4) { & $flash keys $m C:\lab\quick.lnk max }; & $flash keys 0 C:\lab\quick.lnk last }
    else { foreach ($i in 1, 2) { foreach ($m in 0..8) { & $flash keys $m C:\lab\quick.lnk select } } } }
foreach ($a in $runs) {
    $n = "$($a[0]) $($a[1])"
    if ($a[1] -ne 'none') { & $flash teach "C:\lab\$($a[0])" 0 $a[1] $n 5000 }
    foreach ($how in $hows) { & $flash open $(if ($Set -eq 'bar') { $a[0] } elseif ($Set -eq 'desktop') { "$desk\$($a[0])" } else { "C:\lab\$($a[0])" }) $how 1 5000 "$n $how" }
}
shot "$Set-after"
if ($Bar) { Get-Content "$env:RUSTYBAR_HOME\log.txt" -ErrorAction SilentlyContinue }
exit 0
