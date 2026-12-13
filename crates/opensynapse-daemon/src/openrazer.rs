use opensynapse_core::constants::USB_VID_RAZER;
use opensynapse_core::error::ErrorCode;
use opensynapse_core::lighting::{
    brightness_to_razer, openrazer_lighting_ready, should_request_openrazer_bus_name,
    wave_sysfs_value, LightingClient,
};
use opensynapse_core::types::DeviceModel;
use opensynapse_core::types::{Lighting, LightingEffect, Zone};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

pub const OPENRAZER_BUS_NAME: &str = "org.razer";
/// Where the OpenRazer kernel drivers list their devices: keypads and
/// keyboards, then mice.
const DRIVER_SYSFS: [&str; 2] = [
    "/sys/bus/hid/drivers/razerkbd",
    "/sys/bus/hid/drivers/razermouse",
];
/// A mouse's lighting files are per zone, each with this prefix: the logo,
/// the scroll wheel, and the side (on the Naga, the thumb grid).
const ZONE_PREFIXES: [&str; 3] = ["logo", "scroll", "right"];
const OPENRAZER_ROOT: &str = "/org/razer";
const DEVICES_INTERFACE: &str = "razer.devices";
const MISC_INTERFACE: &str = "razer.device.misc";
const CHROMA_INTERFACE: &str = "razer.device.lighting.chroma";
const BRIGHTNESS_INTERFACE: &str = "razer.device.lighting.brightness";
const DPI_INTERFACE: &str = "razer.device.dpi";
const FALLBACK_RGB: [u8; 3] = [255, 255, 255];
const EFFECT_SPEED: u8 = 2;
/// How long to wait for OpenRazer to answer one call. A hung OpenRazer (one
/// whose startup crashed on a device that does not answer) keeps its bus
/// name but never replies; without a limit the caller waits forever while
/// it holds the device's state, and the window never hears of the device.
pub(crate) const DBUS_METHOD_TIMEOUT: Duration = Duration::from_secs(3);

/// A session bus connection whose calls give up after
/// [`DBUS_METHOD_TIMEOUT`].
fn session_connection() -> zbus::Result<zbus::blocking::Connection> {
    zbus::blocking::connection::Builder::session()?
        .method_timeout(DBUS_METHOD_TIMEOUT)
        .build()
}

pub struct OpenRazerClient {
    vid: Option<u16>,
    pid: Option<u16>,
}

impl OpenRazerClient {
    pub fn new(vid: Option<u16>, pid: Option<u16>) -> Self {
        Self { vid, pid }
    }

    pub fn set_usb(&mut self, vid: u16, pid: u16) {
        self.vid = Some(vid);
        self.pid = Some(pid);
    }

    pub fn clear_usb(&mut self) {
        self.vid = None;
        self.pid = None;
    }
}

impl LightingClient for OpenRazerClient {
    fn apply(&mut self, lighting: &Lighting) -> Result<(), ErrorCode> {
        let vid = self.vid;
        let pid = self.pid;
        let dbus_ok = off_tokio(|| {
            session_has_openrazer_blocking() && apply_via_dbus(lighting, vid, pid).is_ok()
        });
        if dbus_ok {
            return Ok(());
        }
        apply_via_sysfs(lighting, vid, pid)
    }

    // Each of these goes through OpenRazer first and, when it cannot (it is
    // not running, or it lost the device, as it can when a mouse is
    // replugged), writes the kernel driver's files itself, as OpenRazer
    // would.
    fn apply_zone(&mut self, zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        let dbus = off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                apply_dbus_zone(conn, path, zone, lighting)
            })
        });
        dbus.or_else(|_| {
            let node = find_sysfs_node(vid, pid).ok_or(ErrorCode::Lighting)?;
            write_zone(&node, zone, lighting)
        })
    }

    fn set_dpi(&mut self, dpi: u16) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        let dbus = off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                dbus_call(conn, path, DPI_INTERFACE, "setDPI", &(dpi, dpi))
            })
        });
        dbus.or_else(|_| {
            let node = find_driver_node(vid, pid, |node| node.join("dpi").is_file())
                .ok_or(ErrorCode::Lighting)?;
            write_dpi(&node, dpi)
        })
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        let dbus = off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                dbus_call(conn, path, MISC_INTERFACE, "setPollRate", &(hz,))
            })
        });
        dbus.or_else(|_| {
            let node = find_driver_node(vid, pid, |node| node.join("poll_rate").is_file())
                .ok_or(ErrorCode::Lighting)?;
            write_poll_rate(&node, hz)
        })
    }

    fn available(&self) -> bool {
        debug_assert!(!should_request_openrazer_bus_name());
        let driver_files = find_sysfs_node(self.vid, self.pid).is_some();
        let daemon_owns_bus = if driver_files {
            true
        } else {
            session_has_openrazer()
        };
        openrazer_lighting_ready(daemon_owns_bus, driver_files, 0)
    }
}

fn off_tokio<T: Send>(f: impl FnOnce() -> T + Send) -> T {
    std::thread::scope(|scope| {
        scope
            .spawn(f)
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}

fn session_has_openrazer() -> bool {
    off_tokio(session_has_openrazer_blocking)
}

fn session_has_openrazer_blocking() -> bool {
    let Ok(conn) = session_connection() else {
        return false;
    };
    let Ok(proxy) = zbus::blocking::fdo::DBusProxy::new(&conn) else {
        return false;
    };
    let Ok(name) = zbus::names::BusName::try_from(OPENRAZER_BUS_NAME) else {
        return false;
    };
    proxy.name_has_owner(name).unwrap_or(false)
}

fn apply_via_dbus(
    lighting: &Lighting,
    vid: Option<u16>,
    pid: Option<u16>,
) -> Result<(), ErrorCode> {
    let conn = session_connection().map_err(|_| ErrorCode::Lighting)?;
    let reply = conn
        .call_method(
            Some(OPENRAZER_BUS_NAME),
            OPENRAZER_ROOT,
            Some(DEVICES_INTERFACE),
            "getDevices",
            &(),
        )
        .map_err(|_| ErrorCode::Lighting)?;
    let serials: Vec<String> = reply
        .body()
        .deserialize()
        .map_err(|_| ErrorCode::Lighting)?;
    let mut applied = false;
    for serial in serials {
        let path = format!("/org/razer/device/{serial}");
        if !dbus_device_matches(&conn, &path, vid, pid) {
            continue;
        }
        if apply_dbus_device(&conn, &path, lighting).is_ok() {
            applied = true;
            break;
        }
    }
    if applied {
        Ok(())
    } else {
        Err(ErrorCode::Lighting)
    }
}

fn dbus_device_matches(
    conn: &zbus::blocking::Connection,
    path: &str,
    vid: Option<u16>,
    pid: Option<u16>,
) -> bool {
    lighting_ids_match(dbus_vid_pid(conn, path), vid, pid)
}

pub(crate) fn lighting_ids_match(
    got: Option<(u16, u16)>,
    want_vid: Option<u16>,
    want_pid: Option<u16>,
) -> bool {
    let Some((got_vid, got_pid)) = got else {
        return false;
    };
    if !opensynapse_core::remap::allow_grab(got_vid, got_pid) {
        return false;
    }
    match (want_vid, want_pid) {
        (Some(want_vid), Some(want_pid)) => got_vid == want_vid && got_pid == want_pid,
        _ => true,
    }
}

/// OpenRazer's `getVidPid` returns `[vid, pid]` as an array of int32.
fn dbus_vid_pid(conn: &zbus::blocking::Connection, path: &str) -> Option<(u16, u16)> {
    let reply = conn
        .call_method(
            Some(OPENRAZER_BUS_NAME),
            path,
            Some(MISC_INTERFACE),
            "getVidPid",
            &(),
        )
        .ok()?;
    let ids: Vec<i32> = reply.body().deserialize().ok()?;
    vid_pid_from_ids(&ids)
}

pub(crate) fn vid_pid_from_ids(ids: &[i32]) -> Option<(u16, u16)> {
    match ids {
        [vid, pid] => Some((u16::try_from(*vid).ok()?, u16::try_from(*pid).ok()?)),
        _ => None,
    }
}

fn apply_dbus_device(
    conn: &zbus::blocking::Connection,
    path: &str,
    lighting: &Lighting,
) -> Result<(), ErrorCode> {
    let rgb = lighting.color.unwrap_or(FALLBACK_RGB);
    match lighting.effect {
        LightingEffect::None => {
            dbus_chroma(conn, path, "setNone", &())?;
        }
        LightingEffect::Static => {
            dbus_chroma(conn, path, "setStatic", &(rgb[0], rgb[1], rgb[2]))?;
        }
        LightingEffect::Wave => {
            // OpenRazer declares `setWave` with an int32 direction.
            dbus_chroma(conn, path, "setWave", &(i32::from(wave_sysfs_value()),))?;
        }
        LightingEffect::Spectrum => {
            dbus_chroma(conn, path, "setSpectrum", &())?;
        }
        LightingEffect::Breath => {
            dbus_chroma(conn, path, "setBreathSingle", &(rgb[0], rgb[1], rgb[2]))?;
        }
        LightingEffect::Reactive => {
            dbus_chroma(
                conn,
                path,
                "setReactive",
                &(rgb[0], rgb[1], rgb[2], EFFECT_SPEED),
            )?;
        }
        LightingEffect::Starlight => {
            dbus_chroma(
                conn,
                path,
                "setStarlightSingle",
                &(rgb[0], rgb[1], rgb[2], EFFECT_SPEED),
            )?;
        }
    }
    conn.call_method(
        Some(OPENRAZER_BUS_NAME),
        path,
        Some(BRIGHTNESS_INTERFACE),
        "setBrightness",
        &(f64::from(lighting.brightness),),
    )
    .map_err(|_| ErrorCode::Lighting)?;
    Ok(())
}

/// Runs `f` on the OpenRazer device with these USB ids.
fn with_dbus_device(
    vid: Option<u16>,
    pid: Option<u16>,
    f: impl FnOnce(&zbus::blocking::Connection, &str) -> Result<(), ErrorCode>,
) -> Result<(), ErrorCode> {
    if !session_has_openrazer_blocking() {
        return Err(ErrorCode::Lighting);
    }
    let conn = session_connection().map_err(|_| ErrorCode::Lighting)?;
    let reply = conn
        .call_method(
            Some(OPENRAZER_BUS_NAME),
            OPENRAZER_ROOT,
            Some(DEVICES_INTERFACE),
            "getDevices",
            &(),
        )
        .map_err(|_| ErrorCode::Lighting)?;
    let serials: Vec<String> = reply
        .body()
        .deserialize()
        .map_err(|_| ErrorCode::Lighting)?;
    let path = serials
        .into_iter()
        .map(|serial| format!("/org/razer/device/{serial}"))
        .find(|path| dbus_device_matches(&conn, path, vid, pid))
        .ok_or(ErrorCode::Lighting)?;
    f(&conn, &path)
}

fn dbus_call<A: zbus::zvariant::DynamicType + serde::Serialize>(
    conn: &zbus::blocking::Connection,
    path: &str,
    interface: &str,
    method: &str,
    body: &A,
) -> Result<(), ErrorCode> {
    conn.call_method(
        Some(OPENRAZER_BUS_NAME),
        path,
        Some(interface),
        method,
        body,
    )
    .map(|_| ())
    .map_err(|_| ErrorCode::Lighting)
}

/// Lights one zone of a mouse through OpenRazer's per-zone interfaces,
/// whose methods carry the zone's name: `setLogoStatic`, `setScrollWave`.
fn apply_dbus_zone(
    conn: &zbus::blocking::Connection,
    path: &str,
    zone: Zone,
    lighting: &Lighting,
) -> Result<(), ErrorCode> {
    let (interface, name) = match zone {
        Zone::Logo => ("razer.device.lighting.logo", "Logo"),
        Zone::Scroll => ("razer.device.lighting.scroll", "Scroll"),
        Zone::Grid => ("razer.device.lighting.right", "Right"),
    };
    let [r, g, b] = lighting.color.unwrap_or(FALLBACK_RGB);
    let method = |effect: &str| format!("set{name}{effect}");
    match lighting.effect {
        LightingEffect::None => dbus_call(conn, path, interface, &method("None"), &())?,
        LightingEffect::Static => dbus_call(conn, path, interface, &method("Static"), &(r, g, b))?,
        LightingEffect::Spectrum => dbus_call(conn, path, interface, &method("Spectrum"), &())?,
        LightingEffect::Breath => {
            dbus_call(conn, path, interface, &method("BreathSingle"), &(r, g, b))?
        }
        LightingEffect::Reactive => dbus_call(
            conn,
            path,
            interface,
            &method("Reactive"),
            &(r, g, b, EFFECT_SPEED),
        )?,
        LightingEffect::Wave => dbus_call(
            conn,
            path,
            interface,
            &method("Wave"),
            &(i32::from(wave_sysfs_value()),),
        )?,
        // The mouse zones have no starlight; the nearest is a steady colour.
        LightingEffect::Starlight => {
            dbus_call(conn, path, interface, &method("Static"), &(r, g, b))?
        }
    }
    if lighting.effect != LightingEffect::None {
        dbus_call(
            conn,
            path,
            interface,
            &method("Brightness"),
            &(f64::from(lighting.brightness),),
        )?;
    }
    Ok(())
}

fn dbus_chroma<A: zbus::zvariant::DynamicType + serde::Serialize>(
    conn: &zbus::blocking::Connection,
    path: &str,
    method: &str,
    body: &A,
) -> Result<(), ErrorCode> {
    conn.call_method(
        Some(OPENRAZER_BUS_NAME),
        path,
        Some(CHROMA_INTERFACE),
        method,
        body,
    )
    .map(|_| ())
    .map_err(|_| ErrorCode::Lighting)
}

fn apply_via_sysfs(
    lighting: &Lighting,
    vid: Option<u16>,
    pid: Option<u16>,
) -> Result<(), ErrorCode> {
    let node = find_sysfs_node(vid, pid).ok_or(ErrorCode::Lighting)?;
    write_whole(&node, lighting)
}

/// Lights a whole device through its driver node: its one lighting matrix
/// (a keypad or keyboard), or else every zone it has (a mouse).
fn write_whole(node: &Path, lighting: &Lighting) -> Result<(), ErrorCode> {
    if node.join(brightness_file(None)).is_file() {
        return write_lighting(node, None, lighting);
    }
    let zones: Vec<&str> = ZONE_PREFIXES
        .into_iter()
        .filter(|prefix| node.join(brightness_file(Some(prefix))).is_file())
        .collect();
    if zones.is_empty() {
        return Err(ErrorCode::Lighting);
    }
    let mut result = Ok(());
    for prefix in zones {
        if write_lighting(node, Some(prefix), lighting).is_err() {
            result = Err(ErrorCode::Lighting);
        }
    }
    result
}

/// Lights one zone of a mouse through its driver node.
fn write_zone(node: &Path, zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
    let prefix = zone_prefix(zone);
    if !node.join(brightness_file(Some(prefix))).is_file() {
        return Err(ErrorCode::Lighting);
    }
    write_lighting(node, Some(prefix), lighting)
}

fn zone_prefix(zone: Zone) -> &'static str {
    match zone {
        Zone::Logo => "logo",
        Zone::Scroll => "scroll",
        Zone::Grid => "right",
    }
}

/// The driver file for an effect: `matrix_effect_static` for a whole
/// device, `logo_matrix_effect_static` for a mouse's logo.
fn effect_file(prefix: Option<&str>, effect: &str) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}_matrix_effect_{effect}"),
        None => format!("matrix_effect_{effect}"),
    }
}

fn brightness_file(prefix: Option<&str>) -> String {
    match prefix {
        Some(prefix) => format!("{prefix}_led_brightness"),
        None => String::from("matrix_brightness"),
    }
}

/// Writes one effect and the brightness, in the bytes OpenRazer writes to
/// the same files.
fn write_lighting(node: &Path, prefix: Option<&str>, lighting: &Lighting) -> Result<(), ErrorCode> {
    let rgb = lighting.color.unwrap_or(FALLBACK_RGB);
    let file = |effect: &str| effect_file(prefix, effect);
    let effect_ok = match lighting.effect {
        LightingEffect::None => write_sysfs(node, &file("none"), b"1"),
        LightingEffect::Static => write_sysfs(node, &file("static"), &rgb),
        LightingEffect::Wave => write_sysfs(
            node,
            &file("wave"),
            wave_sysfs_value().to_string().as_bytes(),
        ),
        LightingEffect::Spectrum => write_sysfs(node, &file("spectrum"), b"1"),
        LightingEffect::Breath => write_sysfs(node, &file("breath"), &rgb),
        LightingEffect::Reactive => write_sysfs(
            node,
            &file("reactive"),
            &[EFFECT_SPEED, rgb[0], rgb[1], rgb[2]],
        ),
        // The mouse zones have no starlight; the nearest is a steady colour.
        LightingEffect::Starlight if prefix.is_some() => write_sysfs(node, &file("static"), &rgb),
        LightingEffect::Starlight => write_sysfs(
            node,
            &file("starlight"),
            &[EFFECT_SPEED, rgb[0], rgb[1], rgb[2]],
        ),
    };
    let brightness = brightness_to_razer(lighting.brightness).to_string();
    let bright_ok = write_sysfs(node, &brightness_file(prefix), brightness.as_bytes());
    if effect_ok && bright_ok {
        Ok(())
    } else {
        Err(ErrorCode::Lighting)
    }
}

/// The same DPI on both axes, as two big-endian 16-bit values.
fn write_dpi(node: &Path, dpi: u16) -> Result<(), ErrorCode> {
    let [high, low] = dpi.to_be_bytes();
    if write_sysfs(node, "dpi", &[high, low, high, low]) {
        Ok(())
    } else {
        Err(ErrorCode::Lighting)
    }
}

fn write_poll_rate(node: &Path, hz: u16) -> Result<(), ErrorCode> {
    if write_sysfs(node, "poll_rate", hz.to_string().as_bytes()) {
        Ok(())
    } else {
        Err(ErrorCode::Lighting)
    }
}

fn write_sysfs(node: &Path, name: &str, bytes: &[u8]) -> bool {
    fs::write(node.join(name), bytes).is_ok()
}

/// Whether a driver node has lighting files: one matrix, or zones.
fn has_lighting(node: &Path) -> bool {
    node.join(brightness_file(None)).is_file()
        || ZONE_PREFIXES
            .into_iter()
            .any(|prefix| node.join(brightness_file(Some(prefix))).is_file())
}

/// The driver node with lighting files for the device, if any.
pub fn find_sysfs_node(vid: Option<u16>, pid: Option<u16>) -> Option<PathBuf> {
    find_driver_node(vid, pid, has_lighting)
}

/// The first driver node for the device (in name order, so the same one
/// each time) that passes `wanted`. A device lists one node per USB
/// interface, and only some of them carry the files.
fn find_driver_node(
    vid: Option<u16>,
    pid: Option<u16>,
    wanted: impl Fn(&Path) -> bool,
) -> Option<PathBuf> {
    let mut nodes: Vec<PathBuf> = DRIVER_SYSFS
        .iter()
        .filter_map(|dir| fs::read_dir(dir).ok())
        .flat_map(|entries| entries.flatten())
        .filter(|entry| sysfs_entry_matches(&entry.file_name().to_string_lossy(), vid, pid))
        .map(|entry| entry.path())
        .collect();
    nodes.sort();
    nodes.into_iter().find(|node| wanted(node))
}

pub(crate) fn sysfs_entry_matches(name: &str, vid: Option<u16>, pid: Option<u16>) -> bool {
    match (vid, pid) {
        (Some(vid), Some(pid)) => {
            opensynapse_core::remap::allow_grab(vid, pid) && sysfs_name_matches(name, vid, pid)
        }
        _ => DeviceModel::ALL.iter().any(|model| {
            model
                .usb_pids()
                .iter()
                .any(|&pid| sysfs_name_matches(name, USB_VID_RAZER, pid))
        }),
    }
}

pub fn sysfs_name_matches(name: &str, vid: u16, pid: u16) -> bool {
    let upper = format!("{vid:04X}:{pid:04X}");
    let lower = format!("{vid:04x}:{pid:04x}");
    name.contains(&upper) || name.contains(&lower)
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensynapse_core::constants::{USB_PID_TARTARUS_PRO, USB_PID_TARTARUS_V2};

    #[test]
    fn sysfs_name_matches_tartarus_ids() {
        assert!(sysfs_name_matches(
            "0003:1532:022B.001B",
            USB_VID_RAZER,
            USB_PID_TARTARUS_V2
        ));
        assert!(sysfs_name_matches(
            "0003:1532:022b.001b",
            USB_VID_RAZER,
            USB_PID_TARTARUS_V2
        ));
        assert!(sysfs_name_matches(
            "0003:1532:0244.0001",
            USB_VID_RAZER,
            USB_PID_TARTARUS_PRO
        ));
        assert!(!sysfs_name_matches(
            "0003:1532:008F.0001",
            USB_VID_RAZER,
            USB_PID_TARTARUS_V2
        ));
        assert_eq!(OPENRAZER_BUS_NAME, "org.razer");
        assert!(!should_request_openrazer_bus_name());
    }

    #[test]
    fn get_vid_pid_reply_is_read_as_a_pair() {
        assert_eq!(vid_pid_from_ids(&[0x1532, 0x02eb]), Some((0x1532, 0x02eb)));
        assert_eq!(vid_pid_from_ids(&[0x1532]), None);
        assert_eq!(vid_pid_from_ids(&[0x1532, 0x02eb, 1]), None);
        assert_eq!(vid_pid_from_ids(&[-1, 0x02eb]), None);
        assert_eq!(vid_pid_from_ids(&[0x1532, 0x1_0000]), None);
    }

    #[test]
    fn lighting_refuses_naga_and_unknown_ids() {
        use opensynapse_core::constants::USB_PID_NAGA_PRO_1;
        assert!(!lighting_ids_match(None, None, None));
        assert!(!lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_NAGA_PRO_1)),
            None,
            None
        ));
        assert!(lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_TARTARUS_V2)),
            None,
            None
        ));
        assert!(lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_TARTARUS_PRO)),
            None,
            None
        ));
        assert!(!lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_TARTARUS_V2)),
            Some(USB_VID_RAZER),
            Some(USB_PID_TARTARUS_PRO)
        ));
        assert!(!lighting_ids_match(
            None,
            Some(USB_VID_RAZER),
            Some(USB_PID_TARTARUS_V2)
        ));
        assert!(!sysfs_entry_matches("0003:1532:008F.0001", None, None));
        assert!(sysfs_entry_matches("0003:1532:022B.001B", None, None));
        assert!(sysfs_entry_matches("0003:1532:00D1.000F", None, None));
        assert!(sysfs_entry_matches("0003:1532:00D0.0001", None, None));
        let only_naga = ["0003:1532:008F.0001", "0003:1532:0090.0002"];
        assert!(only_naga
            .iter()
            .all(|name| !sysfs_entry_matches(name, None, None)));
    }

    #[tokio::test]
    async fn openrazer_bus_probe_does_not_panic_inside_tokio_runtime() {
        use opensynapse_core::constants::USB_PID_NAGA_PRO_1;
        let _owned = session_has_openrazer();
        let naga = OpenRazerClient::new(Some(USB_VID_RAZER), Some(USB_PID_NAGA_PRO_1));
        let _ = naga.available();
        let tartarus = OpenRazerClient::new(Some(USB_VID_RAZER), Some(USB_PID_TARTARUS_V2));
        let _ = tartarus.available();
    }

    /// A stand-in driver node: an empty folder holding the named files.
    fn fake_node(name: &str, files: &[&str]) -> PathBuf {
        let node = std::env::temp_dir().join(format!(
            "opensynapse-openrazer-{name}-{}",
            std::process::id()
        ));
        let _ = fs::remove_dir_all(&node);
        fs::create_dir_all(&node).unwrap();
        for file in files {
            fs::write(node.join(file), b"").unwrap();
        }
        node
    }

    fn lighting(effect: LightingEffect) -> Lighting {
        Lighting {
            effect,
            color: Some([10, 20, 30]),
            brightness: 100,
        }
    }

    #[test]
    fn a_mouse_zone_gets_openrazers_bytes() {
        let node = fake_node("zone", &["right_led_brightness"]);
        write_zone(&node, Zone::Grid, &lighting(LightingEffect::Static)).unwrap();
        assert_eq!(
            fs::read(node.join("right_matrix_effect_static")).unwrap(),
            [10, 20, 30]
        );
        assert_eq!(
            fs::read_to_string(node.join("right_led_brightness")).unwrap(),
            "255"
        );
        write_zone(&node, Zone::Grid, &lighting(LightingEffect::Reactive)).unwrap();
        assert_eq!(
            fs::read(node.join("right_matrix_effect_reactive")).unwrap(),
            [EFFECT_SPEED, 10, 20, 30]
        );
        write_zone(&node, Zone::Grid, &lighting(LightingEffect::Spectrum)).unwrap();
        assert_eq!(
            fs::read(node.join("right_matrix_effect_spectrum")).unwrap(),
            b"1"
        );
        // A zone the mouse does not have is refused, not written.
        assert!(write_zone(&node, Zone::Logo, &lighting(LightingEffect::Static)).is_err());
        assert!(!node.join("logo_matrix_effect_static").exists());
        let _ = fs::remove_dir_all(&node);
    }

    #[test]
    fn a_whole_mouse_lights_every_zone_it_has() {
        let node = fake_node(
            "whole-mouse",
            &["logo_led_brightness", "scroll_led_brightness"],
        );
        write_whole(&node, &lighting(LightingEffect::Starlight)).unwrap();
        for prefix in ["logo", "scroll"] {
            // Mouse zones have no starlight: they get the steady colour.
            assert_eq!(
                fs::read(node.join(format!("{prefix}_matrix_effect_static"))).unwrap(),
                [10, 20, 30]
            );
        }
        assert!(!node.join("right_matrix_effect_static").exists());
        let _ = fs::remove_dir_all(&node);
    }

    #[test]
    fn a_keypad_keeps_its_one_matrix() {
        let node = fake_node("keypad", &["matrix_brightness"]);
        write_whole(&node, &lighting(LightingEffect::Static)).unwrap();
        assert_eq!(
            fs::read(node.join("matrix_effect_static")).unwrap(),
            [10, 20, 30]
        );
        assert_eq!(
            fs::read_to_string(node.join("matrix_brightness")).unwrap(),
            "255"
        );
        let _ = fs::remove_dir_all(&node);
    }

    #[test]
    fn a_node_with_no_lighting_is_refused() {
        let node = fake_node("bare", &["dpi"]);
        assert!(!has_lighting(&node));
        assert!(write_whole(&node, &lighting(LightingEffect::Static)).is_err());
        let _ = fs::remove_dir_all(&node);
    }

    #[test]
    fn dpi_and_poll_rate_are_written_as_openrazer_writes_them() {
        let node = fake_node("performance", &["dpi", "poll_rate"]);
        write_dpi(&node, 1600).unwrap();
        assert_eq!(
            fs::read(node.join("dpi")).unwrap(),
            [0x06, 0x40, 0x06, 0x40]
        );
        write_poll_rate(&node, 500).unwrap();
        assert_eq!(fs::read_to_string(node.join("poll_rate")).unwrap(), "500");
        let _ = fs::remove_dir_all(&node);
    }
}
