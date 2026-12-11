//! OS-level Bluetooth pairing, unpairing, and connection management for Co-op
//! Bluetooth handoff mode.

use serde::{Deserialize, Serialize};

/// A Bluetooth peripheral known to this host's OS Bluetooth stack.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OsBluetoothDevice {
    /// Bluetooth MAC address (e.g. `AA:BB:CC:DD:EE:FF`).
    pub address: String,
    /// Human-readable device name or alias.
    pub name: String,
    /// Whether the peripheral is currently connected to this host.
    pub connected: bool,
    /// Whether the peripheral is paired with this host.
    pub paired: bool,
}

/// Lists Bluetooth devices paired to this host.
pub async fn list_paired_bluetooth_devices() -> Result<Vec<OsBluetoothDevice>, String> {
    platform::list_paired().await
}

/// Disconnects a Bluetooth device from this host and optionally unpairs
/// (removes) it so it can pair with another computer or phone.
pub async fn release_bluetooth_device(address: &str, unpair: bool) -> Result<(), String> {
    platform::release(address, unpair).await
}

/// Pairs (if needed) and connects a Bluetooth device on this host.
pub async fn pair_and_connect_bluetooth_device(address: &str) -> Result<(), String> {
    platform::pair_and_connect(address).await
}

#[cfg(target_os = "linux")]
mod platform {
    use std::collections::HashMap;
    use std::time::Duration;

    use zbus::Connection;
    use zbus::zvariant::{OwnedObjectPath, OwnedValue, Value};

    use super::OsBluetoothDevice;

    type ManagedObjects = HashMap<OwnedObjectPath, HashMap<String, HashMap<String, OwnedValue>>>;

    fn normalize_mac(addr: &str) -> String {
        addr.trim().to_ascii_uppercase()
    }

    fn prop_str(props: &HashMap<String, OwnedValue>, key: &str) -> Option<String> {
        props
            .get(key)
            .and_then(|v| String::try_from(v.clone()).ok())
            .filter(|s| !s.is_empty())
    }

    fn prop_bool(props: &HashMap<String, OwnedValue>, key: &str) -> bool {
        props
            .get(key)
            .and_then(|v| bool::try_from(v.clone()).ok())
            .unwrap_or(false)
    }

    async fn managed_objects(conn: &Connection) -> Result<ManagedObjects, String> {
        let reply = conn
            .call_method(
                Some("org.bluez"),
                "/",
                Some("org.freedesktop.DBus.ObjectManager"),
                "GetManagedObjects",
                &(),
            )
            .await
            .map_err(|e| format!("BlueZ GetManagedObjects failed: {e}"))?;
        reply
            .body()
            .deserialize::<ManagedObjects>()
            .map_err(|e| format!("BlueZ GetManagedObjects decode failed: {e}"))
    }

    fn find_device_by_mac(
        objects: &ManagedObjects,
        address: &str,
    ) -> Option<(OwnedObjectPath, OwnedObjectPath, bool, bool)> {
        let target = normalize_mac(address);
        for (path, ifaces) in objects {
            let Some(dev) = ifaces.get("org.bluez.Device1") else {
                continue;
            };
            let Some(addr) = prop_str(dev, "Address") else {
                continue;
            };
            if normalize_mac(&addr) == target {
                let adapter = dev
                    .get("Adapter")
                    .and_then(|v| OwnedObjectPath::try_from(v.clone()).ok())
                    .unwrap_or_else(|| {
                        OwnedObjectPath::try_from("/org/bluez/hci0").expect("valid object path")
                    });
                let connected = prop_bool(dev, "Connected");
                let paired = prop_bool(dev, "Paired");
                return Some((path.clone(), adapter, connected, paired));
            }
        }
        None
    }

    fn first_adapter(objects: &ManagedObjects) -> Option<OwnedObjectPath> {
        objects
            .iter()
            .find(|(_, ifaces)| ifaces.contains_key("org.bluez.Adapter1"))
            .map(|(path, _)| path.clone())
    }

    pub(super) async fn list_paired() -> Result<Vec<OsBluetoothDevice>, String> {
        let conn = Connection::system()
            .await
            .map_err(|e| format!("D-Bus system bus unavailable: {e}"))?;
        let objects = managed_objects(&conn).await?;
        let mut out = Vec::new();
        for ifaces in objects.values() {
            let Some(dev) = ifaces.get("org.bluez.Device1") else {
                continue;
            };
            let paired = prop_bool(dev, "Paired");
            let connected = prop_bool(dev, "Connected");
            if !paired && !connected {
                continue;
            }
            let Some(address) = prop_str(dev, "Address") else {
                continue;
            };
            let name = prop_str(dev, "Alias")
                .or_else(|| prop_str(dev, "Name"))
                .unwrap_or_else(|| address.clone());
            out.push(OsBluetoothDevice {
                address,
                name,
                connected,
                paired,
            });
        }
        out.sort_by(|a, b| b.connected.cmp(&a.connected).then(a.name.cmp(&b.name)));
        Ok(out)
    }

    pub(super) async fn release(address: &str, unpair: bool) -> Result<(), String> {
        let conn = Connection::system()
            .await
            .map_err(|e| format!("D-Bus system bus unavailable: {e}"))?;
        let objects = managed_objects(&conn).await?;
        let Some((dev_path, adapter_path, connected, _paired)) =
            find_device_by_mac(&objects, address)
        else {
            return Err(format!("Bluetooth device {address} not found on this host"));
        };

        if connected {
            let _ = conn
                .call_method(
                    Some("org.bluez"),
                    dev_path.as_str(),
                    Some("org.bluez.Device1"),
                    "Disconnect",
                    &(),
                )
                .await;
        }

        if unpair {
            conn.call_method(
                Some("org.bluez"),
                adapter_path.as_str(),
                Some("org.bluez.Adapter1"),
                "RemoveDevice",
                &(dev_path,),
            )
            .await
            .map_err(|e| format!("BlueZ RemoveDevice failed for {address}: {e}"))?;
        }
        Ok(())
    }

    pub(super) async fn pair_and_connect(address: &str) -> Result<(), String> {
        let conn = Connection::system()
            .await
            .map_err(|e| format!("D-Bus system bus unavailable: {e}"))?;
        let mut objects = managed_objects(&conn).await?;

        if find_device_by_mac(&objects, address).is_none()
            && let Some(adapter) = first_adapter(&objects)
        {
            let _ = conn
                .call_method(
                    Some("org.bluez"),
                    adapter.as_str(),
                    Some("org.bluez.Adapter1"),
                    "StartDiscovery",
                    &(),
                )
                .await;
            for _ in 0..10 {
                tokio::time::sleep(Duration::from_millis(500)).await;
                if let Ok(next) = managed_objects(&conn).await {
                    objects = next;
                    if find_device_by_mac(&objects, address).is_some() {
                        break;
                    }
                }
            }
            let _ = conn
                .call_method(
                    Some("org.bluez"),
                    adapter.as_str(),
                    Some("org.bluez.Adapter1"),
                    "StopDiscovery",
                    &(),
                )
                .await;
        }

        let Some((dev_path, _adapter, connected, paired)) = find_device_by_mac(&objects, address)
        else {
            return Err(format!(
                "Bluetooth device {address} did not advertise nearby; put it in pairing mode"
            ));
        };

        if !paired {
            conn.call_method(
                Some("org.bluez"),
                dev_path.as_str(),
                Some("org.bluez.Device1"),
                "Pair",
                &(),
            )
            .await
            .map_err(|e| format!("BlueZ Pair failed for {address}: {e}"))?;
        }

        let _ = conn
            .call_method(
                Some("org.bluez"),
                dev_path.as_str(),
                Some("org.freedesktop.DBus.Properties"),
                "Set",
                &("org.bluez.Device1", "Trusted", Value::from(true)),
            )
            .await;

        if !connected {
            conn.call_method(
                Some("org.bluez"),
                dev_path.as_str(),
                Some("org.bluez.Device1"),
                "Connect",
                &(),
            )
            .await
            .map_err(|e| format!("BlueZ Connect failed for {address}: {e}"))?;
        }
        Ok(())
    }
}

#[cfg(target_os = "windows")]
mod platform {
    use std::os::windows::process::CommandExt;
    use std::process::Command;

    use super::OsBluetoothDevice;

    const CREATE_NO_WINDOW: u32 = 0x0800_0000;

    fn run_ps(script: &str) -> Result<String, String> {
        let out = Command::new("powershell.exe")
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .creation_flags(CREATE_NO_WINDOW)
            .output()
            .map_err(|e| format!("failed to run powershell: {e}"))?;
        if !out.status.success() {
            let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
            return Err(if err.is_empty() {
                format!("PowerShell exited with {}", out.status)
            } else {
                err
            });
        }
        Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
    }

    pub(super) async fn list_paired() -> Result<Vec<OsBluetoothDevice>, String> {
        tokio::task::spawn_blocking(|| {
            let script = r#"
                Get-PnpDevice -Class Bluetooth | Where-Object { $_.InstanceId -like 'BTHENUM\DEV_*' } | ForEach-Object {
                    $id = $_.InstanceId
                    if ($id -match 'DEV_([0-9A-Fa-f]{12})') {
                        $mac = ($Matches[1] -replace '(.{2})(?=.)', '$1:').ToUpper()
                        $conn = if ($_.Status -eq 'OK') { '1' } else { '0' }
                        "$mac|$conn|$($_.FriendlyName)"
                    }
                }
            "#;
            let raw = run_ps(script)?;
            let mut out = Vec::new();
            for line in raw.lines() {
                let mut parts = line.splitn(3, '|');
                let (Some(addr), Some(conn), Some(name)) =
                    (parts.next(), parts.next(), parts.next())
                else {
                    continue;
                };
                out.push(OsBluetoothDevice {
                    address: addr.to_owned(),
                    name: name.to_owned(),
                    connected: conn == "1",
                    paired: true,
                });
            }
            Ok(out)
        })
        .await
        .map_err(|e| format!("Bluetooth list task failed: {e}"))?
    }

    pub(super) async fn release(address: &str, unpair: bool) -> Result<(), String> {
        let hex = address.replace(':', "").to_ascii_uppercase();
        tokio::task::spawn_blocking(move || {
            let script = if unpair {
                format!(
                    r#"
                    $devs = Get-PnpDevice -Class Bluetooth | Where-Object {{ $_.InstanceId -like '*DEV_{hex}*' }}
                    foreach ($d in $devs) {{ pnputil /remove-device "$($d.InstanceId)" | Out-Null }}
                    "#
                )
            } else {
                format!(
                    r#"
                    $devs = Get-PnpDevice -Class Bluetooth | Where-Object {{ $_.InstanceId -like '*DEV_{hex}*' }}
                    foreach ($d in $devs) {{ Disable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false | Out-Null; Enable-PnpDevice -InstanceId $d.InstanceId -Confirm:$false | Out-Null }}
                    "#
                )
            };
            run_ps(&script).map(|_| ())
        })
        .await
        .map_err(|e| format!("Bluetooth release task failed: {e}"))?
    }

    pub(super) async fn pair_and_connect(address: &str) -> Result<(), String> {
        Err(format!(
            "Automatic Windows Bluetooth pairing for {address} is not yet supported; pair from Windows Settings or Bluetooth quick settings"
        ))
    }
}

#[cfg(target_os = "macos")]
mod platform {
    use std::process::Command;

    use super::OsBluetoothDevice;

    pub(super) async fn list_paired() -> Result<Vec<OsBluetoothDevice>, String> {
        tokio::task::spawn_blocking(|| {
            if let Ok(out) = Command::new("blueutil")
                .args(["--paired", "--format", "json"])
                .output()
                && out.status.success()
                && let Ok(val) = serde_json::from_slice::<serde_json::Value>(&out.stdout)
                && let Some(arr) = val.as_array()
            {
                return Ok(arr
                    .iter()
                    .filter_map(|item| {
                        let address = item
                            .get("address")?
                            .as_str()?
                            .replace('-', ":")
                            .to_ascii_uppercase();
                        let name = item
                            .get("name")
                            .and_then(|v| v.as_str())
                            .unwrap_or(&address)
                            .to_owned();
                        let connected = item
                            .get("connected")
                            .and_then(serde_json::Value::as_bool)
                            .unwrap_or(false);
                        Some(OsBluetoothDevice {
                            address,
                            name,
                            connected,
                            paired: true,
                        })
                    })
                    .collect());
            }
            Ok(Vec::new())
        })
        .await
        .map_err(|e| format!("Bluetooth list task failed: {e}"))?
    }

    pub(super) async fn release(address: &str, unpair: bool) -> Result<(), String> {
        let addr = address.replace(':', "-");
        tokio::task::spawn_blocking(move || {
            let _ = Command::new("blueutil").args(["--disconnect", &addr]).output();
            if unpair {
                let out = Command::new("blueutil")
                    .args(["--unpair", &addr])
                    .output()
                    .map_err(|e| format!("blueutil --unpair failed (install blueutil or unpair in System Settings): {e}"))?;
                if !out.status.success() {
                    return Err(format!(
                        "blueutil --unpair failed: {}",
                        String::from_utf8_lossy(&out.stderr).trim()
                    ));
                }
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("Bluetooth release task failed: {e}"))?
    }

    pub(super) async fn pair_and_connect(address: &str) -> Result<(), String> {
        let addr = address.replace(':', "-");
        tokio::task::spawn_blocking(move || {
            let _ = Command::new("blueutil").args(["--pair", &addr]).output();
            let out = Command::new("blueutil")
                .args(["--connect", &addr])
                .output()
                .map_err(|e| format!("blueutil --connect failed: {e}"))?;
            if !out.status.success() {
                return Err(format!(
                    "blueutil --connect failed: {}",
                    String::from_utf8_lossy(&out.stderr).trim()
                ));
            }
            Ok(())
        })
        .await
        .map_err(|e| format!("Bluetooth connect task failed: {e}"))?
    }
}

#[cfg(not(any(target_os = "linux", target_os = "windows", target_os = "macos")))]
mod platform {
    use super::OsBluetoothDevice;

    pub(super) async fn list_paired() -> Result<Vec<OsBluetoothDevice>, String> {
        Ok(Vec::new())
    }

    pub(super) async fn release(_address: &str, _unpair: bool) -> Result<(), String> {
        Err("Bluetooth handoff is not supported on this platform".to_owned())
    }

    pub(super) async fn pair_and_connect(_address: &str) -> Result<(), String> {
        Err("Bluetooth handoff is not supported on this platform".to_owned())
    }
}
