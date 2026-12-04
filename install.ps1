<#
.SYNOPSIS
  NexusDroid 1-Click Installer for Windows (Open Source, Ad-Free Android 15 Emulator)
.EXAMPLE
  powershell -ExecutionPolicy Bypass -File .\install.ps1 -InstallDir D:\Android
#>
param(
    [string]$InstallDir = $(if (Test-Path 'D:\') { 'D:\Android' } else { "$env:LOCALAPPDATA\NexusDroid" }),
    [string]$AvdName = 'AOSP_15_Play'
)

$ErrorActionPreference = 'Stop'
Write-Host "=== NexusDroid Installer ===" -ForegroundColor Cyan
Write-Host "Target directory: $InstallDir"

$sdk = Join-Path $InstallDir 'sdk'
$avd = Join-Path $InstallDir 'avd'
$shots = Join-Path $InstallDir 'screenshots'
New-Item -ItemType Directory -Force -Path "$sdk\cmdline-tools", $avd, $shots | Out-Null

# 1. Check Java
if (-not (Get-Command java -ErrorAction SilentlyContinue)) {
    Write-Host "Java (JDK 17+) not found. Installing Temurin JDK via winget..." -ForegroundColor Yellow
    winget install --id EclipseAdoptium.Temurin.21.JDK -e --silent --accept-package-agreements --accept-source-agreements
}

# 2. Download Android SDK Command-line Tools
$sdkmgr = "$sdk\cmdline-tools\latest\bin\sdkmanager.bat"
if (-not (Test-Path $sdkmgr)) {
    Write-Host "Downloading Android SDK Command-line Tools..." -ForegroundColor Cyan
    $zip = Join-Path $InstallDir 'cmdline-tools.zip'
    $html = (curl.exe -fsSL 'https://developer.android.com/studio') -join "`n"
    $m = [regex]::Match($html, 'https://dl\.google\.com/android/repository/commandlinetools-win-\d+_latest\.zip')
    if (-not $m.Success) { throw "Could not find Android commandlinetools download URL" }
    curl.exe -fSL $m.Value -o $zip
    if (Test-Path "$sdk\cmdline-tools\cmdline-tools") { Remove-Item -Recurse -Force "$sdk\cmdline-tools\cmdline-tools" }
    if (Test-Path "$sdk\cmdline-tools\latest") { Remove-Item -Recurse -Force "$sdk\cmdline-tools\latest" }
    tar.exe -xf $zip -C "$sdk\cmdline-tools"
    Rename-Item "$sdk\cmdline-tools\cmdline-tools" 'latest'
    Remove-Item -Force $zip
}

# 3. Set User Environment Variables
[Environment]::SetEnvironmentVariable('ANDROID_HOME', $sdk, 'User')
[Environment]::SetEnvironmentVariable('ANDROID_SDK_ROOT', $sdk, 'User')
[Environment]::SetEnvironmentVariable('ANDROID_AVD_HOME', $avd, 'User')
$env:ANDROID_HOME = $sdk
$env:ANDROID_SDK_ROOT = $sdk
$env:ANDROID_AVD_HOME = $avd

$userPath = [Environment]::GetEnvironmentVariable('Path', 'User')
$parts = if ($userPath) { $userPath -split ';' | Where-Object { $_ -ne '' } } else { @() }
foreach ($p in @("$sdk\cmdline-tools\latest\bin", "$sdk\platform-tools", "$sdk\emulator")) {
    if ($parts -notcontains $p) { $parts += $p }
}
[Environment]::SetEnvironmentVariable('Path', ($parts -join ';'), 'User')

# 4. Install platform-tools, emulator, and Android 15 (Google Play x86_64)
Write-Host "Installing platform-tools, emulator, and Android 15 Google Play image (~2 GB)..." -ForegroundColor Cyan
1..30 | ForEach-Object { 'y' } | & $sdkmgr --licenses | Out-Null
& $sdkmgr "platform-tools" "emulator" "system-images;android-35;google_apis_playstore;x86_64"

# 5. Create & tune AVD
$avdmgr = "$sdk\cmdline-tools\latest\bin\avdmanager.bat"
$cfgPath = "$avd\$AvdName.avd\config.ini"
if (-not (Test-Path $cfgPath)) {
    Write-Host "Creating AVD '$AvdName'..." -ForegroundColor Cyan
    'no' | & $avdmgr create avd --force --name $AvdName --package "system-images;android-35;google_apis_playstore;x86_64" --device "pixel_7"
}

$cfg = Get-Content $cfgPath
$overrides = @{
    'hw.cpu.ncore'                           = '4'
    'hw.ramSize'                             = '4096M'
    'vm.heapSize'                            = '512M'
    'disk.dataPartition.size'                = '16G'
    'hw.lcd.width'                           = '1280'
    'hw.lcd.height'                          = '720'
    'hw.lcd.density'                         = '240'
    'hw.lcd.vsync'                           = '60'
    'hw.initialOrientation'                  = 'landscape'
    'hw.gpu.enabled'                         = 'yes'
    'hw.gpu.mode'                            = 'host'
    'hw.keyboard'                            = 'yes'
    'hw.mainKeys'                            = 'yes'
    'showDeviceFrame'                        = 'no'
    'skin.path'                              = '_no_skin'
    'skin.name'                              = '1280x720'
    'skin.dynamic'                           = 'yes'
    'hw.camera.back'                         = 'none'
    'hw.camera.front'                        = 'none'
    'hw.audioInput'                          = 'no'
    'hw.gps'                                 = 'no'
    'hw.gsmModem'                            = 'no'
    'hw.sdCard'                              = 'no'
    'hw.accelerometer_uncalibrated'          = 'no'
    'hw.sensors.gyroscope_uncalibrated'      = 'no'
    'hw.sensors.magnetic_field'              = 'no'
    'hw.sensors.magnetic_field_uncalibrated' = 'no'
    'hw.sensors.humidity'                    = 'no'
    'hw.sensors.pressure'                    = 'no'
    'hw.sensors.temperature'                 = 'no'
    'hw.sensors.light'                       = 'no'
    'hw.sensors.proximity'                   = 'no'
    'fastboot.forceFastBoot'                 = 'yes'
    'fastboot.forceColdBoot'                 = 'no'
}
$updated = @(); $seen = @{}
foreach ($line in $cfg) {
    if ($line -match '^([^=]+)=(.*)$') {
        $k = $matches[1].Trim()
        if ($overrides.ContainsKey($k)) { $updated += "$k=$($overrides[$k])"; $seen[$k] = $true; continue }
    }
    if ($line.Trim() -ne '') { $updated += $line }
}
foreach ($k in $overrides.Keys) { if (-not $seen.ContainsKey($k)) { $updated += "$k=$($overrides[$k])" } }
Set-Content -Path $cfgPath -Value $updated -Encoding ASCII

# 6. Enable NTFS transparent compression to cut disk usage by ~35-50%
Write-Host "Applying NTFS compression to save disk space..." -ForegroundColor Cyan
compact.exe /c /s:"$avd" /i /q | Out-Null
compact.exe /c /s:"$sdk\system-images" /exe:lzx /i /q | Out-Null
compact.exe /c /s:"$sdk\emulator" /exe:lzx /i /q | Out-Null

# 7. Build AOSP-Play.exe if Rust is installed and Cargo.toml is present
if ((Test-Path "$PSScriptRoot\Cargo.toml") -and (Get-Command cargo -ErrorAction SilentlyContinue)) {
    Write-Host "Building NexusDroid (AOSP-Play.exe)..." -ForegroundColor Cyan
    Push-Location $PSScriptRoot
    cargo build --release
    Copy-Item -Force "$PSScriptRoot\target\release\aosp-play.exe" (Join-Path $InstallDir 'AOSP-Play.exe')
    Pop-Location
    Write-Host "Built: $(Join-Path $InstallDir 'AOSP-Play.exe')" -ForegroundColor Green
}

Write-Host "`nDone! Launch AOSP-Play.exe from $InstallDir" -ForegroundColor Green
