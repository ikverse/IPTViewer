<#
.SYNOPSIS
  Builds the PC release: one IPTViewer-PC.exe with the video player (libmpv) packed inside.

.DESCRIPTION
  Run from anywhere:  .\pc\build-release.ps1            (or .\build-release.ps1 in pc\)
  Also the installer: .\build-release.ps1 -Installer
  And the LG one:     .\build-release.ps1 -InstallerLG

  1. Checks libmpv-2.dll is there, so a release never comes out without the player.
  2. Checks IPTViewer is not running (Windows will not let the build replace a running exe).
     It never closes the app itself.
  3. cargo build --release -p iptviewer   (crates/app/build.rs packs the DLL into the exe)
  4. Checks the exe is big enough to hold the DLL.
  5. Copies it to pc\dist\IPTViewer-PC.exe, the file that goes into a GitHub Release.

  -Installer also builds the Samsung TV installer into pc\dist\IPTViewerInstaller.exe
  (build the TV app first: npm run package -- --unsigned, in samsung\).
  -InstallerLG also builds the LG TV installer into pc\dist\IPTViewerInstaller-LG.exe
  (its build makes the LG TV app itself: npm run package, in lg\).
  -MpvDll packs a libmpv-2.dll from another place.
#>
param(
    [switch]$Installer,
    [switch]$InstallerLG,
    [string]$MpvDll = ""
)

$ErrorActionPreference = "Stop"
$pc = $PSScriptRoot
$dist = Join-Path $pc "dist"

function Stop-Build([string]$why) {
    Write-Host ""
    Write-Host "Build stopped: $why" -ForegroundColor Red
    exit 1
}

# 1. the video player's DLL
if ($MpvDll -eq "") { $MpvDll = Join-Path $pc "crates\player\third_party\mpv\libmpv-2.dll" }
if (-not (Test-Path -LiteralPath $MpvDll -PathType Leaf)) {
    Stop-Build ("libmpv-2.dll is not at $MpvDll.`n" +
        "Download a mpv-dev-x86_64-*.7z build from https://github.com/shinchiro/mpv-winbuild-cmake/releases " +
        "and unpack it into pc\crates\player\third_party\mpv\.")
}
$env:IPTVIEWER_MPV_DLL = (Resolve-Path -LiteralPath $MpvDll).Path
# a release build checks GitHub for newer pc-v releases (src/update.rs); dev builds never do
$env:IPTVIEWER_RELEASE = "1"
$dllSize = (Get-Item -LiteralPath $MpvDll).Length
Write-Host ("libmpv-2.dll: {0:N1} MB" -f ($dllSize / 1MB))

# 2. the app must be closed
$running = @(Get-Process -Name "iptviewer" -ErrorAction SilentlyContinue)
if ($Installer) { $running += @(Get-Process -Name "IPTViewerInstaller" -ErrorAction SilentlyContinue) }
if ($InstallerLG) { $running += @(Get-Process -Name "IPTViewerInstaller-LG" -ErrorAction SilentlyContinue) }
if ($running.Count -gt 0) {
    Stop-Build "IPTViewer is running. Close it and run this again."
}

# 3. build
Push-Location $pc
try {
    Write-Host "Building iptviewer.exe (release)..."
    & cargo build --release -p iptviewer
    if ($LASTEXITCODE -ne 0) { Stop-Build "cargo build failed." }
    if ($Installer) {
        Write-Host "Building IPTViewerInstaller.exe (release)..."
        & cargo build --release -p iptviewer-installer
        if ($LASTEXITCODE -ne 0) { Stop-Build "cargo build of the installer failed." }
    }
    if ($InstallerLG) {
        Write-Host "Building IPTViewerInstaller-LG.exe (release)..."
        & cargo build --release -p iptviewer-installer-lg
        if ($LASTEXITCODE -ne 0) { Stop-Build "cargo build of the LG installer failed." }
    }
} finally {
    Pop-Location
}

# 4. the DLL must be inside: the exe alone is about 30 MB, the packed DLL about 45 MB more
$exe = Join-Path $pc "target\release\iptviewer.exe"
$exeSize = (Get-Item -LiteralPath $exe).Length
if ($exeSize -lt 60MB) {
    Stop-Build ("iptviewer.exe is only {0:N1} MB: libmpv was not packed in." -f ($exeSize / 1MB))
}

# 5. the release files
New-Item -ItemType Directory -Force -Path $dist | Out-Null
Copy-Item -LiteralPath $exe -Destination (Join-Path $dist "IPTViewer-PC.exe") -Force
Write-Host ""
Write-Host ("Done: pc\dist\IPTViewer-PC.exe  {0:N1} MB" -f ($exeSize / 1MB)) -ForegroundColor Green
if ($Installer) {
    $inst = Join-Path $pc "target\release\IPTViewerInstaller.exe"
    Copy-Item -LiteralPath $inst -Destination (Join-Path $dist "IPTViewerInstaller.exe") -Force
    Write-Host ("      pc\dist\IPTViewerInstaller.exe  {0:N1} MB" -f ((Get-Item -LiteralPath $inst).Length / 1MB)) -ForegroundColor Green
}
if ($InstallerLG) {
    $instLG = Join-Path $pc "target\release\IPTViewerInstaller-LG.exe"
    Copy-Item -LiteralPath $instLG -Destination (Join-Path $dist "IPTViewerInstaller-LG.exe") -Force
    Write-Host ("      pc\dist\IPTViewerInstaller-LG.exe  {0:N1} MB" -f ((Get-Item -LiteralPath $instLG).Length / 1MB)) -ForegroundColor Green
}
