# Switches the second monitor off and on, with maximized, ordinary and minimized windows on it, without RustyBar and with it. For machines that are thrown away afterwards.
Add-Type -AssemblyName System.Windows.Forms
Add-Type @'
using System; using System.Runtime.InteropServices;
public static class Mon {
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Mode { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dev; public short sv, dv, size, extra; public int fields, x, y, orient, fixedOut; public short color, duplex, yres, tt, collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string form; public short logpix; public int bpp, w, h, flags, hz, a, b, c, d, e, f, g, i; }
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, ref Mode m, IntPtr h, int f, IntPtr l);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, IntPtr m, IntPtr h, int f, IntPtr l);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern IntPtr FindWindowW(string c, string t);
  [DllImport("user32")] static extern bool ShowWindow(IntPtr h, int n);
  public static string Set(string name, int x, int w, int h) { var m = new Mode(); m.size = (short)Marshal.SizeOf(typeof(Mode)); m.x = x; m.w = w; m.h = h; m.bpp = 32; m.fields = 0x20 | 0x80000 | 0x100000 | (w > 0 ? 0x40000 : 0);
    return ChangeDisplaySettingsExW(name, ref m, IntPtr.Zero, 0x10000000 | 1, IntPtr.Zero) + " " + ChangeDisplaySettingsExW(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero); }
  public static void Show(string title, int n) { ShowWindow(FindWindowW("TestApp", title), n); }
}
'@
$name = ([System.Windows.Forms.Screen]::AllScreens | Where-Object { -not $_.Primary } | Select-Object -First 1).DeviceName; "the second monitor is $name"
$t0 = Get-Date
function Say($what) { $l = & .\test\probe.exe list | Where-Object { $_ -match '^TestApp' } | ForEach-Object { $f = $_ -split '\|'; "$($f[1]) $($f[3] -replace ' fg','') $($f[4] -replace 'mon@1280','2nd' -replace 'mon@0','main')" } | Sort-Object; '{0,5:n1} s  {1,-22} {2}' -f ((Get-Date) - $t0).TotalSeconds, $what, ($l -join '  |  ') }
function Round($off) {
  $script:t0 = Get-Date; Say 'before'
  [void][Mon]::Set($name, 0, 0, 0); Start-Sleep $off; Say "off for $off s"
  $r = [Mon]::Set($name, 1280, 1280, 800); foreach ($s in 1, 2, 3, 4, 6) { Start-Sleep $s; Say 'on again' }
  if ($r -ne '0 0') { "  switching on said $r" }
}
function Open-All {
  Get-Process left, right, jumpy, solo -ErrorAction SilentlyContinue | Stop-Process -Force; Start-Sleep 1
  foreach ($a in @('left', 'Big 1500 200 max'), @('right', 'Plain 1700 250'), @('jumpy', 'Small 1600 150 max'), @('solo', 'Main 200 200 max')) { Start-Process "C:\t\$($a[0]).exe" $a[1]; Start-Sleep -Milliseconds 900 }
  [Mon]::Show('Small', 6); Start-Sleep 1
}
foreach ($bar in $false, $true) {
  Write-Host "--- $(if ($bar) { 'with RustyBar' } else { 'without RustyBar' })"
  if ($bar) { New-Item -ItemType Directory -Force "$env:APPDATA\RustyBar" | Out-Null; [IO.File]::WriteAllText("$env:APPDATA\RustyBar\settings.txt", "seen=1`r`n"); Remove-Item "$env:APPDATA\RustyBar\log.txt" -ErrorAction SilentlyContinue; Start-Process .\RustyBar.exe '--quiet'; Start-Sleep 5 }
  foreach ($off in 10, 2) { Open-All; Start-Sleep 4; Round $off }
}
[Mon]::Show('Small', 9); Start-Sleep 1; Say 'Small opened again'
Get-Content "$env:APPDATA\RustyBar\log.txt"
Stop-Process -Name RustyBar -Force -ErrorAction SilentlyContinue
