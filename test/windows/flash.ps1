# Opens real programs and files from a folder on the right monitor, after they were last on the left one, and tells whether they showed there first.
param([string[]]$Bars = @('without', 'with'))
$ErrorActionPreference = 'Continue'
$flash = Resolve-Path './lab/debug/examples/flash.exe'; $bar = Resolve-Path './lab/release/RustyBar.exe'
$t = $env:RUNNER_TEMP; $shots = "$t\shots"; New-Item -ItemType Directory -Force $shots, 'C:\lab' | Out-Null
Add-Type -AssemblyName System.Windows.Forms, System.Drawing
function shot($name) { $b = [System.Windows.Forms.SystemInformation]::VirtualScreen; $i = New-Object System.Drawing.Bitmap $b.Width, $b.Height; $g = [System.Drawing.Graphics]::FromImage($i); $g.CopyFromScreen($b.Left, $b.Top, 0, 0, $i.Size); $i.Save("$shots\$name.png"); $g.Dispose(); $i.Dispose() }
# ---- the programs
$arm = $env:RUNNER_ARCH -eq 'ARM64'
$zip = "$t\code.zip"; if (!(Test-Path 'C:\code\Code.exe')) { Invoke-WebRequest "https://update.code.visualstudio.com/latest/win32-$(if ($arm) { 'arm64' } else { 'x64' })-archive/stable" -OutFile $zip; New-Item -ItemType Directory -Force C:\code | Out-Null; tar -xf $zip -C C:\code }
$ws = New-Object -ComObject WScript.Shell
function link($name, $to, $with) { $l = $ws.CreateShortcut("C:\lab\$name.lnk"); $l.TargetPath = $to; $l.Arguments = $with; $l.Save() }
link 'vscode' 'C:\code\Code.exe' '--user-data-dir C:\codedata --disable-extensions --skip-welcome --skip-release-notes --disable-workspace-trust'
'some text' | Set-Content C:\lab\note.txt
$b = New-Object System.Drawing.Bitmap 1600, 1000; $g = [System.Drawing.Graphics]::FromImage($b); $g.Clear([System.Drawing.Color]::SteelBlue); $b.Save('C:\lab\picture.png'); $g.Dispose(); $b.Dispose()
shot 'before'
foreach ($with in $Bars) {
    Write-Host "==== $with RustyBar"
    if ($with -eq 'with') {
        $home_ = "$t\bar"; New-Item -ItemType Directory -Force $home_ | Out-Null; $env:RUSTYBAR_HOME = $home_; 'seen=1' | Set-Content "$home_\settings.txt"
        Start-Process $bar '--quiet'; Start-Sleep 5; shot 'bars'
    }
    foreach ($a in @(@('vscode.lnk', 'max'), @('vscode.lnk', 'normal'), @('note.txt', 'normal'), @('note.txt', 'max'), @('picture.png', 'max'), @('picture.png', 'normal'))) {
        $n = "$($a[0]) $($a[1])"
        & $flash teach "C:\lab\$($a[0])" 0 $a[1] $n 6000
        foreach ($how in 'click', 'enter') { & $flash open "C:\lab\$($a[0])" $how 1 6000 "$n $how" }
    }
}
shot 'after'
if ($env:RUSTYBAR_HOME) { Get-ChildItem $env:RUSTYBAR_HOME | ForEach-Object { Write-Host $_.Name }; Get-Content "$env:RUSTYBAR_HOME\log.txt" -ErrorAction SilentlyContinue }
exit 0
