$ErrorActionPreference = "Stop"
$DriversRoot = Join-Path $env:LOCALAPPDATA "OpenHID-BT\drivers"
$InstallDir = Join-Path $DriversRoot "bth-a2dp"
$LogPath = Join-Path $DriversRoot "bth-a2dp-uninstall.log"

try {
    New-Item -ItemType Directory -Force -Path $DriversRoot | Out-Null
    Set-Content -Path $LogPath -Value "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] Starting OpenHID/BT A2DP driver uninstall" -Encoding utf8

    # Remove any OpenHidBthA2dp OEM INF packages so Windows falls back to stock BthA2dp.sys
    $pnpList = & pnputil /enum-drivers 2>&1 | Out-String
    if ($pnpList -match "(oem\d+\.inf)\s+.*?OpenHidBthA2dp\.inf") {
        $oemInf = $Matches[1]
        $delOut = & pnputil /delete-driver $oemInf /uninstall /force 2>&1 | Out-String
        if ($delOut) {
            Add-Content -Path $LogPath -Value $delOut.TrimEnd() -Encoding utf8
        }
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010) {
            throw "pnputil /delete-driver exited with code $LASTEXITCODE"
        }
    }

    if (Test-Path $InstallDir) {
        Remove-Item -Path $InstallDir -Recurse -Force
    }

    Add-Content -Path $LogPath -Value "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] Restored default Windows Bluetooth A2DP driver." -Encoding utf8
} catch {
    $errText = ($_ | Out-String).TrimEnd()
    try {
        Add-Content -Path $LogPath -Value "ERROR: $errText" -Encoding utf8
    } catch {
        # Best-effort logging
    }
    [Console]::Error.WriteLine($errText)
    exit 1
}
