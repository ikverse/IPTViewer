<#
.SYNOPSIS
  Deletes the old debug build files when pc\target has grown past a size limit.

.DESCRIPTION
  Run from anywhere:  .\pc\clean-builds.ps1            (add -WhatIf to only see what it would do)

  Cargo never deletes old build files: every change of build options, library versions or
  the set of parts being built can leave another full copy behind (pc\target reached 48 GB).

  Over the limit, it deletes pc\target\debug and pc\target\ex. The next debug build is a
  full, slow one. Release builds (pc\target\release), pc\dist and the source are never touched.
  It does nothing while a build, IPTViewer or a program from pc\target is running.
#>
[CmdletBinding(SupportsShouldProcess = $true)]
param(
    [double]$LimitGB = 15
)

$ErrorActionPreference = "Stop"
$target = Join-Path $PSScriptRoot "target"

function Get-SizeGB([string]$folder) {
    # files can vanish while counting (a build that just ended), so missing ones are skipped
    $sum = (Get-ChildItem -LiteralPath $folder -Recurse -File -Force -ErrorAction SilentlyContinue |
        Measure-Object -Property Length -Sum).Sum
    return [double]$sum / 1GB
}

if (-not (Test-Path -LiteralPath $target -PathType Container)) {
    Write-Host "Nothing to clean: there is no pc\target."
    return
}

$size = Get-SizeGB $target
if ($size -le $LimitGB) {
    Write-Host ("pc\target is {0:N1} GB, under the {1:N0} GB limit: nothing to clean." -f $size, $LimitGB)
    return
}

# checked after the slow counting, right before deleting
$busy = @(Get-Process | Where-Object {
    $_.ProcessName -in "cargo", "rustc", "iptviewer", "IPTViewerInstaller" -or
    ($_.Path -and $_.Path.StartsWith($target + "\", [StringComparison]::OrdinalIgnoreCase))
})
if ($busy.Count -gt 0) {
    $names = ($busy.ProcessName | Sort-Object -Unique) -join ", "
    Write-Host ("pc\target is {0:N1} GB, but these are running: {1}. Nothing deleted; run this again later." -f $size, $names) -ForegroundColor Yellow
    return
}

foreach ($name in "debug", "ex") {
    $folder = Join-Path $target $name
    if ((Test-Path -LiteralPath $folder) -and $PSCmdlet.ShouldProcess($folder, "Delete")) {
        Remove-Item -LiteralPath $folder -Recurse -Force -Confirm:$false
    }
}

if (-not $WhatIfPreference) {
    Write-Host ("Cleaned pc\target: {0:N1} GB before, {1:N1} GB now." -f $size, (Get-SizeGB $target)) -ForegroundColor Green
}
