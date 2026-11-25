//! Windows Alternative A2DP-style Bluetooth Audio Driver manager.
//!
//! On Linux (BlueZ + PipeWire) and macOS (CoreAudio), custom A2DP driver
//! installation is redundant. On Windows, stock `BthA2dp.sys` lacks LDAC and
//! aptX HD/Adaptive, so OpenHID/BT provides an in-app setup/update/uninstall
//! flow for its Windows Bluetooth A2DP Codec Driver (`OpenHidBthA2dp`).

use std::path::PathBuf;

use serde::{Deserialize, Serialize};
use thiserror::Error;

/// Version of the bundled Windows A2DP Codec Driver package.
pub const BUNDLED_DRIVER_VERSION: &str = "0.9.0";

/// Installation state of the Windows Bluetooth A2DP Codec Driver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum WindowsDriverStatus {
    /// Platform does not need a custom A2DP driver (Linux / macOS).
    #[default]
    NotApplicable,
    /// Windows is running with stock `BthA2dp.sys`; custom driver not installed.
    NotInstalled,
    /// Custom OpenHID/BT A2DP driver is installed and up to date.
    Installed,
    /// An older version of the custom A2DP driver is installed; update available.
    UpdateAvailable,
}

/// Detailed status of the Windows A2DP driver and open-source codec DLLs.
#[derive(Debug, Clone, PartialEq, Eq, Default, Serialize, Deserialize)]
pub struct WindowsDriverInfo {
    pub status: WindowsDriverStatus,
    pub installed_version: Option<String>,
    pub bundled_version: String,
    pub driver_dir: Option<PathBuf>,
}

/// Errors from Windows driver inspection or installation.
#[derive(Debug, Error)]
pub enum WindowsDriverError {
    #[error("Windows Bluetooth A2DP driver setup is only applicable on Windows")]
    UnsupportedPlatform,
    #[error("driver package files not found at {0}")]
    PackageNotFound(String),
    #[error("failed to launch elevated driver installer: {0}")]
    LaunchFailed(String),
}

/// Returns `true` only on Windows (on Linux/macOS it is redundant).
#[must_use]
pub const fn is_driver_setup_applicable() -> bool {
    cfg!(target_os = "windows")
}

/// Directory where the Windows A2DP driver & codec DLLs are staged.
#[must_use]
pub fn driver_install_dir() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    {
        std::env::var_os("LOCALAPPDATA")
            .map(PathBuf::from)
            .map(|p| p.join("OpenHID-BT").join("drivers").join("bth-a2dp"))
    }
    #[cfg(not(target_os = "windows"))]
    {
        None
    }
}

const EMBEDDED_INF: &str =
    include_str!("../../../packaging/windows/bth-a2dp-driver/OpenHidBthA2dp.inf");
const EMBEDDED_INSTALL_PS1: &str =
    include_str!("../../../packaging/windows/bth-a2dp-driver/install-driver.ps1");
const EMBEDDED_UNINSTALL_PS1: &str =
    include_str!("../../../packaging/windows/bth-a2dp-driver/uninstall-driver.ps1");

/// Locate the bundled `packaging/windows/bth-a2dp-driver` directory next to the
/// executable or in the workspace tree.
#[must_use]
pub fn locate_driver_package_dir() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe()
        && let Some(dir) = exe.parent()
    {
        let sibling = dir.join("drivers").join("bth-a2dp");
        if sibling.join("OpenHidBthA2dp.inf").exists() {
            return Some(sibling);
        }
    }
    let dev = PathBuf::from("packaging/windows/bth-a2dp-driver");
    if dev.join("OpenHidBthA2dp.inf").exists() {
        return Some(dev);
    }
    None
}

/// Ensure the driver INF and PowerShell scripts exist on disk (preferring a
/// bundled `drivers/bth-a2dp` folder, or extracting the embedded scripts to
/// `%LocalAppData%\OpenHID-BT\drivers\bth-a2dp-staging`).
pub fn ensure_driver_package_dir() -> Result<PathBuf, WindowsDriverError> {
    if let Some(dir) = locate_driver_package_dir() {
        return Ok(dir);
    }
    let base = driver_install_dir()
        .and_then(|p| p.parent().map(|d| d.join("bth-a2dp-staging")))
        .ok_or_else(|| {
            WindowsDriverError::PackageNotFound("LOCALAPPDATA is not set".to_string())
        })?;
    std::fs::create_dir_all(&base)
        .map_err(|e| WindowsDriverError::LaunchFailed(format!("create staging dir: {e}")))?;
    std::fs::write(base.join("OpenHidBthA2dp.inf"), EMBEDDED_INF)
        .map_err(|e| WindowsDriverError::LaunchFailed(format!("write INF: {e}")))?;
    std::fs::write(base.join("install-driver.ps1"), EMBEDDED_INSTALL_PS1)
        .map_err(|e| WindowsDriverError::LaunchFailed(format!("write install script: {e}")))?;
    std::fs::write(base.join("uninstall-driver.ps1"), EMBEDDED_UNINSTALL_PS1)
        .map_err(|e| WindowsDriverError::LaunchFailed(format!("write uninstall script: {e}")))?;
    Ok(base)
}

/// Inspect whether the OpenHID/BT Windows A2DP driver is installed.
#[must_use]
pub fn check_driver_status() -> WindowsDriverInfo {
    if !is_driver_setup_applicable() {
        return WindowsDriverInfo {
            status: WindowsDriverStatus::NotApplicable,
            installed_version: None,
            bundled_version: BUNDLED_DRIVER_VERSION.to_string(),
            driver_dir: None,
        };
    }

    let dir = driver_install_dir();
    let version_marker = dir.as_ref().map(|d| d.join("VERSION"));
    let installed_version = version_marker
        .and_then(|p| std::fs::read_to_string(p).ok())
        .map(|s| s.trim().to_string())
        .filter(|s| !s.is_empty());

    let status = match installed_version.as_deref() {
        Some(v) if v == BUNDLED_DRIVER_VERSION => WindowsDriverStatus::Installed,
        Some(_) => WindowsDriverStatus::UpdateAvailable,
        None => WindowsDriverStatus::NotInstalled,
    };

    WindowsDriverInfo {
        status,
        installed_version,
        bundled_version: BUNDLED_DRIVER_VERSION.to_string(),
        driver_dir: dir,
    }
}

#[cfg(target_os = "windows")]
fn run_elevated_powershell(
    action: &str,
    script: &std::path::Path,
    version: Option<&str>,
    log_path: Option<PathBuf>,
) -> Result<(), WindowsDriverError> {
    use std::os::windows::process::CommandExt;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    let mut cmd = std::process::Command::new("powershell");
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.env("OPENHID_DRIVER_SCRIPT", script);

    let ps_command = if let Some(ver) = version {
        cmd.env("OPENHID_DRIVER_VERSION", ver);
        "$script = $env:OPENHID_DRIVER_SCRIPT; $ver = $env:OPENHID_DRIVER_VERSION; \
         $argList = @('-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-File', \"`\"$script`\"\", '-Version', \"`\"$ver`\"\"); \
         $p = Start-Process powershell -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList $argList; \
         exit $p.ExitCode"
    } else {
        "$script = $env:OPENHID_DRIVER_SCRIPT; \
         $argList = @('-NoProfile', '-WindowStyle', 'Hidden', '-ExecutionPolicy', 'Bypass', '-File', \"`\"$script`\"\"); \
         $p = Start-Process powershell -Verb RunAs -WindowStyle Hidden -PassThru -Wait -ArgumentList $argList; \
         exit $p.ExitCode"
    };

    let output = cmd
        .args([
            "-NoProfile",
            "-WindowStyle",
            "Hidden",
            "-ExecutionPolicy",
            "Bypass",
            "-Command",
            ps_command,
        ])
        .output()
        .map_err(|e| WindowsDriverError::LaunchFailed(e.to_string()))?;

    if output.status.success() {
        return Ok(());
    }

    let mut details = vec![format!("{action} exited with {}", output.status)];
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_string();
    if !stderr.is_empty() {
        details.push(format!("stderr: {stderr}"));
    }
    let stdout = String::from_utf8_lossy(&output.stdout).trim().to_string();
    if !stdout.is_empty() {
        details.push(format!("stdout: {stdout}"));
    }
    if let Some(path) = log_path
        && let Ok(log) = std::fs::read_to_string(&path)
    {
        let trimmed = log.trim();
        if !trimmed.is_empty() {
            details.push(format!("log ({}):\n{trimmed}", path.display()));
        }
    }

    Err(WindowsDriverError::LaunchFailed(details.join("\n")))
}

/// Install or update the Windows A2DP Codec Driver (elevated via UAC).
pub fn install_or_update_driver() -> Result<(), WindowsDriverError> {
    #[cfg(not(target_os = "windows"))]
    {
        Err(WindowsDriverError::UnsupportedPlatform)
    }

    #[cfg(target_os = "windows")]
    {
        let pkg = ensure_driver_package_dir()?;
        let script = pkg.join("install-driver.ps1");
        if !script.exists() {
            return Err(WindowsDriverError::PackageNotFound(
                script.display().to_string(),
            ));
        }
        let log_path = driver_install_dir().map(|d| d.join("install.log"));
        run_elevated_powershell("installer", &script, Some(BUNDLED_DRIVER_VERSION), log_path)
    }
}

/// Uninstall the OpenHID/BT A2DP driver and restore Windows' default `BthA2dp.sys`.
pub fn uninstall_driver() -> Result<(), WindowsDriverError> {
    #[cfg(not(target_os = "windows"))]
    {
        Err(WindowsDriverError::UnsupportedPlatform)
    }

    #[cfg(target_os = "windows")]
    {
        let pkg = ensure_driver_package_dir()?;
        let script = pkg.join("uninstall-driver.ps1");
        if !script.exists() {
            return Err(WindowsDriverError::PackageNotFound(
                script.display().to_string(),
            ));
        }
        let log_path =
            driver_install_dir().and_then(|d| d.parent().map(|p| p.join("bth-a2dp-uninstall.log")));
        run_elevated_powershell("uninstaller", &script, None, log_path)
    }
}
