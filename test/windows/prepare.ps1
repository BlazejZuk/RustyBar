# Before the tests of test/*.sh on real Windows: two monitors of 1280x800, their names, and the programs in C:\t. For machines that are thrown away afterwards.
$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot 'second.ps1') -W 1280 -H 800
Add-Type 'using System; using System.Runtime.InteropServices; public static class Id { [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] struct Dev { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string text; public int state; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string key; } [DllImport("user32", CharSet=CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string d, int i, ref Dev x, int f); public static string Of(string d) { var x = new Dev(); x.cb = Marshal.SizeOf(typeof(Dev)); return EnumDisplayDevicesW(d, 0, ref x, 1) ? x.id : ""; } }'
$ids = [System.Windows.Forms.Screen]::AllScreens | Sort-Object { $_.Bounds.X } | ForEach-Object { [Id]::Of($_.DeviceName) }
[IO.File]::WriteAllText("$env:TEMP\monitors.txt", ($ids -join "`n") + "`n"); $ids
New-Item -ItemType Directory -Force C:\t | Out-Null; foreach ($n in 'left', 'right', 'jumpy', 'solo') { Copy-Item test\testapp.exe "C:\t\$n.exe" -Force }
$to = "$env:TEMP\pfx\drive_c\users\root\AppData"; New-Item -ItemType Directory -Force $to | Out-Null
cmd /c mklink /J "$to\Roaming" "$env:APPDATA"; cmd /c mklink /J "$env:TEMP\pfx\drive_c\t" C:\t
if (-not (Get-Command magick -ErrorAction SilentlyContinue)) { choco install imagemagick -y --no-progress | Select-Object -Last 2; "C:\Program Files\ImageMagick*" | Resolve-Path | ForEach-Object { $_.Path } | Out-File -Append -Encoding utf8 $env:GITHUB_PATH }
exit 0
