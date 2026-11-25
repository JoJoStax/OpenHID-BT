param(
    [string]$Version = "0.9.0"
)

$ErrorActionPreference = "Stop"
$ScriptDir = Split-Path -Parent $MyInvocation.MyCommand.Path
$InstallDir = Join-Path $env:LOCALAPPDATA "OpenHID-BT\drivers\bth-a2dp"
$LogPath = Join-Path $InstallDir "install.log"

function Write-InstallLog {
    param([string]$Message)
    $line = "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] $Message"
    try {
        Add-Content -Path $LogPath -Value $line -Encoding utf8
    } catch {
        # Best-effort logging if directory is not writable yet
    }
}

try {
    New-Item -ItemType Directory -Force -Path $InstallDir | Out-Null
    Set-Content -Path $LogPath -Value "[$(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')] Starting OpenHID/BT A2DP driver v$Version install from $ScriptDir" -Encoding utf8

    # Stage INF and any bundled open-source codec DLLs (ldacBT_enc.dll, freeaptx.dll)
    Copy-Item -Path (Join-Path $ScriptDir "*") -Destination $InstallDir -Recurse -Force
    Write-InstallLog "Staged driver package files to $InstallDir"

    $InfPath = Join-Path $InstallDir "OpenHidBthA2dp.inf"
    if (Test-Path (Join-Path $InstallDir "OpenHidBthA2dp.cat")) {
        Write-InstallLog "Installing driver via pnputil: $InfPath"
        $pnpOutput = & pnputil /add-driver $InfPath /install 2>&1 | Out-String
        if ($pnpOutput) {
            Write-InstallLog $pnpOutput.TrimEnd()
        }
        # 0 = success, 3010 = ERROR_SUCCESS_REBOOT_REQUIRED
        if ($LASTEXITCODE -ne 0 -and $LASTEXITCODE -ne 3010) {
            throw "pnputil exited with code $LASTEXITCODE"
        }
    } else {
        Write-InstallLog "Signed catalog (.cat) not present; staging codec libraries & driver metadata only."
    }

    $Version | Out-File -FilePath (Join-Path $InstallDir "VERSION") -Encoding ascii -NoNewline
    Write-InstallLog "OpenHID/BT Bluetooth A2DP driver v$Version staged at $InstallDir"
} catch {
    $errText = ($_ | Out-String).TrimEnd()
    Write-InstallLog "ERROR: $errText"
    [Console]::Error.WriteLine($errText)
    exit 1
}
