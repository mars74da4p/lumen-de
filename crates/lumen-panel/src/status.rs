//! System status widgets: battery (UPower), network (NetworkManager) and
//! volume (PipeWire via `wpctl`, events via `pactl subscribe`).
//!
//! Each source runs in its own background thread and reports snapshots to the
//! panel through one channel. A missing service disables only its own widget.

use std::error::Error;
use std::io::{BufRead, BufReader};
use std::os::unix::process::CommandExt;
use std::process::{Command, Stdio};
use std::time::Duration;

use smol::channel::{Receiver, Sender, unbounded};
use zbus::blocking::fdo::PropertiesProxy;
use zbus::blocking::{Connection, Proxy};
use zbus::zvariant::OwnedObjectPath;

/// Battery state as reported by UPower (`org.freedesktop.UPower.Device.State`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BatteryState {
    /// Battery is charging.
    Charging,
    /// Battery is discharging.
    Discharging,
    /// Battery is full.
    Full,
    /// Any other state (unknown, empty, pending, ...).
    Unknown,
}

/// Battery information from UPower's display device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BatteryInfo {
    /// Charge percentage, 0–100.
    pub percent: u8,
    /// Charging state.
    pub state: BatteryState,
}

/// Kind of the active network connection.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NetworkKind {
    /// Wi-Fi connection.
    Wifi,
    /// Wired Ethernet connection.
    Ethernet,
    /// Some other active connection (VPN, bridge, ...).
    Other,
}

/// Network status from NetworkManager.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NetworkInfo {
    /// Active connection kind.
    pub kind: NetworkKind,
    /// Wi-Fi signal strength (0–100), if known.
    pub strength: Option<u8>,
}

/// Audio output status from PipeWire / WirePlumber.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VolumeInfo {
    /// Volume percentage (can exceed 100 with software boost).
    pub percent: u8,
    /// True when the default sink is muted.
    pub muted: bool,
}

/// Update pushed from a status thread to the panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StatusUpdate {
    /// Battery state (`None` when no battery is present).
    Battery(Option<BatteryInfo>),
    /// Network state (`None` when disconnected/unavailable).
    Network(Option<NetworkInfo>),
    /// Audio state (`None` when no default sink is available).
    Volume(Option<VolumeInfo>),
}

/// Handle to the background status threads.
pub struct StatusHandle {
    events: Receiver<StatusUpdate>,
    id: u64,
}

impl StatusHandle {
    /// Starts the status threads. The threads exit when the panel exits.
    #[must_use]
    pub fn spawn() -> Self {
        let (tx, rx) = unbounded();
        let id = unique_id();

        spawn_source("lumen-battery", "battery", tx.clone(), battery_loop);
        spawn_source("lumen-network", "network", tx.clone(), network_loop);
        spawn_source("lumen-volume", "volume", tx, volume_loop);

        Self { events: rx, id }
    }

    /// Receiver of status updates (cloned into the subscription).
    #[must_use]
    pub fn events(&self) -> &Receiver<StatusUpdate> {
        &self.events
    }

    /// Stable id used as a subscription key.
    #[must_use]
    pub fn id(&self) -> u64 {
        self.id
    }
}

fn unique_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering};
    static NEXT: AtomicU64 = AtomicU64::new(1);
    NEXT.fetch_add(1, Ordering::Relaxed)
}

fn spawn_source<F>(thread_name: &'static str, label: &'static str, tx: Sender<StatusUpdate>, run: F)
where
    F: FnOnce(Sender<StatusUpdate>) -> Result<(), Box<dyn Error>> + Send + 'static,
{
    let spawn_result = std::thread::Builder::new()
        .name(thread_name.to_string())
        .spawn(move || {
            if let Err(err) = run(tx) {
                eprintln!("[lumen-panel] {label} unavailable: {err}");
            }
        });
    if let Err(err) = spawn_result {
        eprintln!("[lumen-panel] failed to start {label} thread: {err}");
    }
}

fn battery_loop(tx: Sender<StatusUpdate>) -> Result<(), Box<dyn Error>> {
    let conn = Connection::system()?;
    let device = Proxy::new(
        &conn,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower/devices/DisplayDevice",
        "org.freedesktop.UPower.Device",
    )?;

    let mut last: Option<Option<BatteryInfo>> = None;
    let mut publish = |info: Option<BatteryInfo>| {
        if last.as_ref() != Some(&info) {
            let _ = tx.try_send(StatusUpdate::Battery(info.clone()));
            last = Some(info);
        }
    };

    // UPower's composite DisplayDevice does not reliably emit
    // PropertiesChanged for every state transition, so re-read it on a short
    // interval. Three cheap D-Bus property reads every two seconds are
    // negligible for CPU and keep the charging indicator in sync.
    let mut reported_error = false;
    loop {
        match read_battery(&device) {
            Ok(info) => {
                reported_error = false;
                publish(info);
            }
            Err(err) => {
                if !reported_error {
                    eprintln!("[lumen-panel] battery unavailable: {err}");
                    reported_error = true;
                }
                publish(None);
            }
        }
        std::thread::sleep(Duration::from_secs(2));
    }
}

fn read_battery(device: &Proxy<'_>) -> zbus::Result<Option<BatteryInfo>> {
    let present: bool = device.get_property("IsPresent")?;
    if !present {
        return Ok(None);
    }
    let percentage: f64 = device.get_property("Percentage")?;
    let state: u32 = device.get_property("State")?;
    Ok(Some(BatteryInfo {
        percent: battery_percent(percentage),
        state: battery_state(state),
    }))
}

fn battery_percent(raw: f64) -> u8 {
    raw.round().clamp(0.0, 100.0) as u8
}

fn battery_state(code: u32) -> BatteryState {
    match code {
        1 => BatteryState::Charging,
        2 => BatteryState::Discharging,
        4 => BatteryState::Full,
        _ => BatteryState::Unknown,
    }
}

fn network_loop(tx: Sender<StatusUpdate>) -> Result<(), Box<dyn Error>> {
    let conn = Connection::system()?;
    let manager = Proxy::new(
        &conn,
        "org.freedesktop.NetworkManager",
        "/org/freedesktop/NetworkManager",
        "org.freedesktop.NetworkManager",
    )?;
    let props = PropertiesProxy::builder(&conn)
        .destination("org.freedesktop.NetworkManager")?
        .path("/org/freedesktop/NetworkManager")?
        .build()?;
    let changed = props.receive_properties_changed()?;

    let mut last: Option<Option<NetworkInfo>> = None;
    let mut publish = |info: Option<NetworkInfo>| {
        if last.as_ref() != Some(&info) {
            let _ = tx.try_send(StatusUpdate::Network(info.clone()));
            last = Some(info);
        }
    };

    publish(read_network(&conn, &manager)?);
    for _event in changed {
        match read_network(&conn, &manager) {
            Ok(info) => publish(info),
            Err(_) => {
                publish(None);
                break;
            }
        }
    }
    Ok(())
}

fn read_network(conn: &Connection, manager: &Proxy<'_>) -> zbus::Result<Option<NetworkInfo>> {
    let state: u32 = manager.get_property("State")?;
    // NetworkManager states: 50 = connected local, 60 = site, 70 = global.
    if state < 50 {
        return Ok(None);
    }
    let devices: Vec<OwnedObjectPath> = manager.call("GetDevices", &())?;
    let mut other = None;
    for path in devices {
        let device = Proxy::new(
            conn,
            "org.freedesktop.NetworkManager",
            path.as_str(),
            "org.freedesktop.NetworkManager.Device",
        )?;
        let device_state: u32 = device.get_property("State")?;
        // NM_DEVICE_STATE_ACTIVATED = 100.
        if device_state != 100 {
            continue;
        }
        let device_type: u32 = device.get_property("DeviceType")?;
        match device_type {
            1 => {
                return Ok(Some(NetworkInfo {
                    kind: NetworkKind::Ethernet,
                    strength: None,
                }));
            }
            2 => {
                let strength = wifi_strength(conn, path.as_str());
                return Ok(Some(NetworkInfo {
                    kind: NetworkKind::Wifi,
                    strength,
                }));
            }
            _ => {
                other = Some(NetworkInfo {
                    kind: NetworkKind::Other,
                    strength: None,
                });
            }
        }
    }
    Ok(other)
}

fn wifi_strength(conn: &Connection, device_path: &str) -> Option<u8> {
    let wireless = Proxy::new(
        conn,
        "org.freedesktop.NetworkManager",
        device_path,
        "org.freedesktop.NetworkManager.Device.Wireless",
    )
    .ok()?;
    let access_point: OwnedObjectPath = wireless.get_property("ActiveAccessPoint").ok()?;
    if access_point.as_str() == "/" {
        return None;
    }
    let ap = Proxy::new(
        conn,
        "org.freedesktop.NetworkManager",
        access_point.as_str(),
        "org.freedesktop.NetworkManager.AccessPoint",
    )
    .ok()?;
    let strength: u8 = ap.get_property("Strength").ok()?;
    Some(strength.min(100))
}

fn volume_loop(tx: Sender<StatusUpdate>) -> Result<(), Box<dyn Error>> {
    let mut last: Option<Option<VolumeInfo>> = None;
    let mut publish = |info: Option<VolumeInfo>| {
        if last.as_ref() != Some(&info) {
            let _ = tx.try_send(StatusUpdate::Volume(info.clone()));
            last = Some(info);
        }
    };

    publish(read_volume());
    let mut child = spawn_subscriber()?;
    let stdout = child.stdout.take().ok_or("pactl subscribe has no stdout")?;
    for line in BufReader::new(stdout).lines() {
        let line = match line {
            Ok(line) => line,
            Err(_) => break,
        };
        if line.starts_with("Event") && (line.contains("sink") || line.contains("server")) {
            publish(read_volume());
        }
    }
    let _ = child.wait();
    Ok(())
}

fn spawn_subscriber() -> Result<std::process::Child, Box<dyn Error>> {
    let mut command = Command::new("pactl");
    command
        .arg("subscribe")
        .stdout(Stdio::piped())
        .stderr(Stdio::null());
    // Kill `pactl subscribe` if the panel process dies, including SIGKILL.
    // SAFETY: `prctl` is async-signal-safe and the closure runs between
    // fork and exec in the child.
    unsafe {
        command.pre_exec(|| {
            libc::prctl(libc::PR_SET_PDEATHSIG, libc::SIGTERM);
            Ok(())
        });
    }
    command.spawn().map_err(Into::into)
}

fn read_volume() -> Option<VolumeInfo> {
    let output = Command::new("wpctl")
        .args(["get-volume", "@DEFAULT_AUDIO_SINK@"])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    parse_wpctl_volume(&String::from_utf8_lossy(&output.stdout))
}

fn parse_wpctl_volume(text: &str) -> Option<VolumeInfo> {
    let rest = text.trim().strip_prefix("Volume:")?;
    let mut parts = rest.split_whitespace();
    let volume: f64 = parts.next()?.parse().ok()?;
    let muted = rest.contains("[MUTED]");
    let percent = (volume * 100.0).round().clamp(0.0, 999.0) as u8;
    Some(VolumeInfo { percent, muted })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_wpctl_volume() {
        assert_eq!(
            parse_wpctl_volume("Volume: 0.43\n"),
            Some(VolumeInfo {
                percent: 43,
                muted: false,
            })
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 1.25 [MUTED]"),
            Some(VolumeInfo {
                percent: 125,
                muted: true,
            })
        );
        assert_eq!(
            parse_wpctl_volume("Volume: 0.00"),
            Some(VolumeInfo {
                percent: 0,
                muted: false,
            })
        );
        assert_eq!(parse_wpctl_volume("garbage"), None);
        assert_eq!(parse_wpctl_volume("Volume: nope"), None);
    }

    #[test]
    fn maps_upower_battery_values() {
        assert_eq!(battery_percent(95.6), 96);
        assert_eq!(battery_percent(-3.0), 0);
        assert_eq!(battery_percent(140.0), 100);
        assert_eq!(battery_state(1), BatteryState::Charging);
        assert_eq!(battery_state(2), BatteryState::Discharging);
        assert_eq!(battery_state(4), BatteryState::Full);
        assert_eq!(battery_state(3), BatteryState::Unknown);
        assert_eq!(battery_state(99), BatteryState::Unknown);
    }
}
