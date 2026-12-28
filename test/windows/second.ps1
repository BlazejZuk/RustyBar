# Gives a Windows machine without screens two of them, side by side, for the tests that need real Windows. Only for machines that are
# thrown away afterwards, as those of GitHub are: it installs the Virtual Display Driver (MIT, https://github.com/VirtualDrivers/Virtual-Display-Driver).
param([int]$Count = 2, [int]$Hz = 60)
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
if ($set) { Write-Host (Get-Content $set.FullName -Raw) }
Select-String -Path $inf -Pattern 'Root\\|MttVDD' | ForEach-Object { Write-Host $_.Line }
