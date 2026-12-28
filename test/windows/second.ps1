# Gives a Windows machine without screens two of them, side by side, for the tests that need real Windows. Only for machines that are
# thrown away afterwards, as those of GitHub are: it installs the Virtual Display Driver (MIT, https://github.com/VirtualDrivers/Virtual-Display-Driver).
#   second.ps1 -W 3840 -H 2160 -Scales 150,175: their size, and the scaling of the left and the right one
param([int]$Count = 2, [int]$W = 1920, [int]$H = 1080, [int]$Hz = 60, [int[]]$Scales = @())
$ErrorActionPreference = 'Stop'
$at = Join-Path $env:RUNNER_TEMP 'vdd'; New-Item -ItemType Directory -Force $at | Out-Null
$arm = $env:PROCESSOR_ARCHITECTURE -eq 'ARM64' -or $env:RUNNER_ARCH -eq 'ARM64'
$rel = Invoke-RestMethod 'https://api.github.com/repos/VirtualDrivers/Virtual-Display-Driver/releases/latest' -Headers $(if ($env:GH_TOKEN) { @{ Authorization = "Bearer $env:GH_TOKEN" } } else { @{} })
Write-Host "release $($rel.tag_name)"; $rel.assets | ForEach-Object { Write-Host "  $($_.name) $($_.size) $($_.digest)" }
$want = $rel.assets | Where-Object { $_.name -match $(if ($arm) { 'ARM64' } else { 'x64|x86' }) -and $_.name -match 'Driver.?Only' } | Select-Object -First 1
Write-Host "taking $($want.name)"
Invoke-WebRequest $want.browser_download_url -OutFile "$at\d.zip"
Expand-Archive "$at\d.zip" "$at\d" -Force
Get-ChildItem -Recurse "$at\d" | ForEach-Object { Write-Host "  $($_.FullName) $($_.Length)" }
$inf = (Get-ChildItem -Recurse "$at\d" -Filter *.inf | Select-Object -First 1).FullName
$cat = (Get-ChildItem -Recurse "$at\d" -Filter *.cat | Select-Object -First 1).FullName
$sig = Get-AuthenticodeSignature $cat; Write-Host "signed: $($sig.Status) $($sig.SignerCertificate.Subject)"
$store = New-Object System.Security.Cryptography.X509Certificates.X509Store 'TrustedPublisher', 'LocalMachine'
$store.Open('ReadWrite'); $store.Add($sig.SignerCertificate); $store.Close()
$set = Get-ChildItem -Recurse "$at\d" -Filter vdd_settings.xml | Select-Object -First 1
# Where the driver looks for its settings
New-Item -ItemType Directory -Force 'C:\VirtualDisplayDriver' | Out-Null
$x = [xml](Get-Content $set.FullName -Raw)
$x.vdd_settings.monitors.count = "$Count"
$x.Save('C:\VirtualDisplayDriver\vdd_settings.xml')
Add-Type -TypeDefinition @'
using System; using System.Runtime.InteropServices; using System.ComponentModel;
public static class Vdd {
  [StructLayout(LayoutKind.Sequential)] struct Info { public int size; public Guid cls; public uint inst; public IntPtr r; }
  [DllImport("setupapi", SetLastError=true)] static extern IntPtr SetupDiCreateDeviceInfoList(ref Guid g, IntPtr h);
  [DllImport("setupapi", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool SetupDiCreateDeviceInfoW(IntPtr l, string name, ref Guid g, string d, IntPtr h, int f, ref Info i);
  [DllImport("setupapi", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool SetupDiSetDeviceRegistryPropertyW(IntPtr l, ref Info i, int p, byte[] b, int n);
  [DllImport("setupapi", SetLastError=true)] static extern bool SetupDiCallClassInstaller(int f, IntPtr l, ref Info i);
  [DllImport("newdev", SetLastError=true, CharSet=CharSet.Unicode)] static extern bool UpdateDriverForPlugAndPlayDevicesW(IntPtr h, string id, string inf, int f, out bool again);
  public static void Install(string inf, string id) {
    var g = new Guid("4d36e968-e325-11ce-bfc1-08002be10318"); var l = SetupDiCreateDeviceInfoList(ref g, IntPtr.Zero);
    var i = new Info(); i.size = Marshal.SizeOf(typeof(Info));
    if (!SetupDiCreateDeviceInfoW(l, "Display", ref g, null, IntPtr.Zero, 1, ref i)) throw new Win32Exception();
    var b = System.Text.Encoding.Unicode.GetBytes(id + "\0\0");
    if (!SetupDiSetDeviceRegistryPropertyW(l, ref i, 1, b, b.Length)) throw new Win32Exception();
    if (!SetupDiCallClassInstaller(0x19, l, ref i)) throw new Win32Exception();
    bool again; if (!UpdateDriverForPlugAndPlayDevicesW(IntPtr.Zero, id, inf, 1, out again)) throw new Win32Exception();
  }
  // ---- the arrangement of the monitors
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Dev { public int cb; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string name; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string text; public int state; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string id; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=128)] public string key; }
  [StructLayout(LayoutKind.Sequential, CharSet=CharSet.Unicode)] public struct Mode { [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string dev; public short sv, dv, size, extra; public int fields, x, y, orient, fixedOut; public short color, duplex, yres, tt, collate; [MarshalAs(UnmanagedType.ByValTStr, SizeConst=32)] public string form; public short logpix; public int bpp, w, h, flags, hz, a, b, c, d, e, f, g, i; }
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern bool EnumDisplayDevicesW(string d, int i, ref Dev x, int f);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern bool EnumDisplaySettingsW(string d, int i, ref Mode m);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, ref Mode m, IntPtr h, int f, IntPtr l);
  [DllImport("user32", CharSet=CharSet.Unicode)] static extern int ChangeDisplaySettingsExW(string d, IntPtr m, IntPtr h, int f, IntPtr l);
  public static string List() { var s = ""; var d = new Dev(); d.cb = Marshal.SizeOf(typeof(Dev)); for (int i = 0; EnumDisplayDevicesW(null, i, ref d, 0); i++) { var m = new Mode(); m.size = (short)Marshal.SizeOf(typeof(Mode)); EnumDisplaySettingsW(d.name, -1, ref m); s += d.name + " | " + d.text + " | state " + d.state + " | " + m.x + "," + m.y + " " + m.w + "x" + m.h + " @" + m.hz + "\n"; } return s; }
  // The two monitors of the driver beside each other, the one the machine came with switched off
  public static string Arrange(int w, int h, int hz) {
    var s = ""; int n = 0; var d = new Dev(); d.cb = Marshal.SizeOf(typeof(Dev)); var off = "";
    for (int i = 0; EnumDisplayDevicesW(null, i, ref d, 0); i++) {
      if (!d.text.Contains("Virtual Display") && !d.text.Contains("MttVDD")) { if ((d.state & 1) != 0) off = d.name; continue; }
      var m = new Mode(); m.size = (short)Marshal.SizeOf(typeof(Mode)); m.w = w; m.h = h; m.hz = hz; m.bpp = 32; m.x = n * w; m.y = 0; m.fields = 0x20 | 0x40000 | 0x80000 | 0x100000 | 0x400000;
      s += d.name + ": " + ChangeDisplaySettingsExW(d.name, ref m, IntPtr.Zero, 0x10000000 | 1 | (n == 0 ? 0x10 : 0), IntPtr.Zero) + "\n"; n++; if (n == 2) break;
    }
    if (off != "" && n > 1) { var m = new Mode(); m.size = (short)Marshal.SizeOf(typeof(Mode)); m.fields = 0x20 | 0x80000 | 0x100000; s += off + " off: " + ChangeDisplaySettingsExW(off, ref m, IntPtr.Zero, 0x10000000 | 1, IntPtr.Zero) + "\n"; }
    return s + "all: " + ChangeDisplaySettingsExW(null, IntPtr.Zero, IntPtr.Zero, 0, IntPtr.Zero) + "\n";
  }
  // ---- the scaling, in percent. There is no documented call for it; this is what the Settings app does
  [DllImport("user32")] static extern int GetDisplayConfigBufferSizes(int f, out int paths, out int modes);
  [DllImport("user32")] static extern int QueryDisplayConfig(int f, ref int paths, byte[] p, ref int modes, byte[] m, IntPtr x);
  [DllImport("user32")] static extern int DisplayConfigGetDeviceInfo(byte[] b);
  [DllImport("user32")] static extern int DisplayConfigSetDeviceInfo(byte[] b);
  static byte[] Ask(int what, int size, byte[] paths, int i) { var b = new byte[size]; BitConverter.GetBytes(what).CopyTo(b, 0); BitConverter.GetBytes(size).CopyTo(b, 4); Array.Copy(paths, i * 72, b, 8, 12); return b; }
  public static string Scale(int[] want) {
    var all = new[] { 100, 125, 150, 175, 200, 225, 250, 300, 350, 400, 450, 500 }; int n, m; GetDisplayConfigBufferSizes(2, out n, out m); var p = new byte[n * 72]; var q = new byte[m * 64]; QueryDisplayConfig(2, ref n, p, ref m, q, IntPtr.Zero);
    var names = new System.Collections.Generic.SortedDictionary<string, int>(); for (int i = 0; i < n; i++) { var b = Ask(1, 84, p, i); DisplayConfigGetDeviceInfo(b); names[System.Text.Encoding.Unicode.GetString(b, 20, 64).TrimEnd('\0')] = i; }
    var s = ""; int k = 0; foreach (var o in names) {
      if (k >= want.Length) break;
      var g = Ask(-3, 32, p, o.Value); DisplayConfigGetDeviceInfo(g); int least = BitConverter.ToInt32(g, 20);
      var t = Ask(-4, 24, p, o.Value); BitConverter.GetBytes(Array.IndexOf(all, want[k]) + least).CopyTo(t, 20);
      s += o.Key + " " + want[k++] + " %: " + DisplayConfigSetDeviceInfo(t) + "\n";
    }
    return s;
  }
}
'@
[Vdd]::Install($inf, 'Root\MttVDD')
for ($i = 0; $i -lt 20; $i++) { Start-Sleep 1; if (([Vdd]::List() -split "`n" | Where-Object { $_ -match 'Virtual Display|MttVDD' }).Count -ge $Count) { break } }
Write-Host ([Vdd]::List())
Write-Host ([Vdd]::Arrange($W, $H, $Hz)); Start-Sleep 3
if ($Scales) { Write-Host ([Vdd]::Scale($Scales)); Start-Sleep 3 }
Write-Host ([Vdd]::List())
Add-Type -AssemblyName System.Windows.Forms; [System.Windows.Forms.Screen]::AllScreens | ForEach-Object { Write-Host "$($_.DeviceName) $($_.Bounds) work $($_.WorkingArea) $($_.Primary)" }
