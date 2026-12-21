use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;
use venomap_core::constants::USB_VID_RAZER;
use venomap_core::devices::Caps;
use venomap_core::error::ErrorCode;
use venomap_core::lighting::{
    brightness_to_razer, openrazer_lighting_ready, should_request_openrazer_bus_name,
    wave_sysfs_value, LightingClient,
};
use venomap_core::types::DeviceModel;
use venomap_core::types::{Lighting, LightingEffect, Zone};

pub const OPENRAZER_BUS_NAME: &str = "org.razer";
const RAZERKBD_SYSFS: &str = "/sys/bus/hid/drivers/razerkbd";
const OPENRAZER_ROOT: &str = "/org/razer";
const DEVICES_INTERFACE: &str = "razer.devices";
const MISC_INTERFACE: &str = "razer.device.misc";
const CHROMA_INTERFACE: &str = "razer.device.lighting.chroma";
/// Effects of a backlight with one fixed colour, which take no colour.
const SINGLE_COLOR_INTERFACE: &str = "razer.device.lighting.bw2013";
const BRIGHTNESS_INTERFACE: &str = "razer.device.lighting.brightness";
const DPI_INTERFACE: &str = "razer.device.dpi";
const SCROLL_INTERFACE: &str = "razer.device.scroll";
const POWER_INTERFACE: &str = "razer.device.power";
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
        let lighting = &lighting_for_device(lighting, vid, pid);
        let dbus_ok = off_tokio(|| {
            session_has_openrazer_blocking() && apply_via_dbus(lighting, vid, pid).is_ok()
        });
        if dbus_ok {
            return Ok(());
        }
        apply_via_sysfs(lighting, vid, pid)
    }

    fn apply_zone(&mut self, zone: Zone, lighting: &Lighting) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        let grid_on_matrix = zone == Zone::Grid && grid_is_on_matrix(vid, pid);
        off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                if grid_on_matrix {
                    return apply_dbus_matrix_grid(conn, path, lighting);
                }
                apply_dbus_zone(conn, path, zone, lighting)
            })
        })
    }

    fn set_dpi(&mut self, dpi: u16) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                dbus_call(conn, path, DPI_INTERFACE, "setDPI", &(dpi, dpi))
            })
        })
    }

    fn set_poll_rate(&mut self, hz: u16) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                dbus_call(conn, path, MISC_INTERFACE, "setPollRate", &(hz,))
            })
        })
    }

    /// Reads the wheel's mode from the device each time, so a change made
    /// by the mouse's own button is toggled from, not undone.
    fn toggle_scroll_mode(&mut self) -> Result<(), ErrorCode> {
        let (vid, pid) = (self.vid, self.pid);
        off_tokio(|| {
            with_dbus_device(vid, pid, |conn, path| {
                let reply = conn
                    .call_method(
                        Some(OPENRAZER_BUS_NAME),
                        path,
                        Some(SCROLL_INTERFACE),
                        "getScrollMode",
                        &(),
                    )
                    .map_err(|err| dbus_failed("getScrollMode", err))?;
                let now: u8 = reply
                    .body()
                    .deserialize()
                    .map_err(|err| dbus_failed("getScrollMode", err))?;
                let next = toggled_scroll_mode(now);
                dbus_call(conn, path, SCROLL_INTERFACE, "setScrollMode", &(next,))
            })
        })
    }

    fn lighting_sync(&self) -> Option<bool> {
        off_tokio(|| {
            if !session_has_openrazer_blocking() {
                return None;
            }
            let conn = session_connection().ok()?;
            let reply = conn
                .call_method(
                    Some(OPENRAZER_BUS_NAME),
                    OPENRAZER_ROOT,
                    Some(DEVICES_INTERFACE),
                    "getSyncEffects",
                    &(),
                )
                .ok()?;
            reply.body().deserialize().ok()
        })
    }

    /// OpenRazer forgets a sync set over D-Bus when it restarts, and starts
    /// with sync on unless its config says otherwise, so the config is
    /// written too.
    fn set_lighting_sync(&mut self, on: bool) -> Result<(), ErrorCode> {
        off_tokio(|| {
            if !session_has_openrazer_blocking() {
                return Err(ErrorCode::Lighting);
            }
            let conn = session_connection().map_err(|err| dbus_failed("session bus", err))?;
            dbus_call(
                &conn,
                OPENRAZER_ROOT,
                DEVICES_INTERFACE,
                "syncEffects",
                &(on,),
            )
        })?;
        if let Err(err) = write_razer_conf_sync(on) {
            crate::log::write(&ErrorCode::Io.log_line(Some(&format!("razer.conf: {err}"))));
        }
        Ok(())
    }

    fn available(&self) -> bool {
        debug_assert!(!should_request_openrazer_bus_name());
        let tartarus_sysfs = find_sysfs_node(self.vid, self.pid).is_some();
        let daemon_owns_bus = if tartarus_sysfs {
            true
        } else {
            session_has_openrazer()
        };
        openrazer_lighting_ready(daemon_owns_bus, tartarus_sysfs, 0)
    }
}

const RAZER_CONF_SECTION: &str = "[Startup]";
const RAZER_CONF_SYNC_KEY: &str = "sync_effects_enabled";

/// OpenRazer's config file, where its own daemon looks for it.
fn razer_conf_path() -> Option<PathBuf> {
    let config = venomap_core::autostart::config_home()?;
    Some(config.join("openrazer").join("razer.conf"))
}

fn write_razer_conf_sync(on: bool) -> std::io::Result<()> {
    let path = razer_conf_path().ok_or(std::io::ErrorKind::NotFound)?;
    let old = match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(err) => return Err(err),
    };
    let new = razer_conf_with_sync(&old, on);
    if new == old {
        return Ok(());
    }
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir)?;
    }
    fs::write(path, new)
}

/// The config text with effect sync set, every other line kept as it was.
pub(crate) fn razer_conf_with_sync(text: &str, on: bool) -> String {
    let setting = format!(
        "{RAZER_CONF_SYNC_KEY} = {}",
        if on { "True" } else { "False" }
    );
    let mut out: Vec<String> = Vec::new();
    let mut in_startup = false;
    let mut startup_at = None;
    let mut done = false;
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with('[') {
            in_startup = trimmed.eq_ignore_ascii_case(RAZER_CONF_SECTION);
            if in_startup && startup_at.is_none() {
                startup_at = Some(out.len() + 1);
            }
        } else if in_startup
            && trimmed
                .split(['=', ':'])
                .next()
                .is_some_and(|key| key.trim().eq_ignore_ascii_case(RAZER_CONF_SYNC_KEY))
        {
            out.push(setting.clone());
            done = true;
            continue;
        }
        out.push(line.to_owned());
    }
    if !done {
        match startup_at {
            Some(at) => out.insert(at, setting),
            None => {
                if out.last().is_some_and(|line| !line.trim().is_empty()) {
                    out.push(String::new());
                }
                out.push(RAZER_CONF_SECTION.to_owned());
                out.push(setting);
            }
        }
    }
    let mut text = out.join("\n");
    text.push('\n');
    text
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
    let conn = session_connection().map_err(|err| dbus_failed("session bus", err))?;
    // Not found is not logged here: a keypad OpenRazer does not know is lit
    // through its driver's files instead.
    let path = find_dbus_device(&conn, vid, pid)?.ok_or(ErrorCode::Lighting)?;
    if has_single_color(vid, pid) {
        if let Some(method) = single_color_method(lighting.effect) {
            dbus_call(&conn, &path, SINGLE_COLOR_INTERFACE, method, &())?;
            return apply_dbus_brightness(&conn, &path, lighting);
        }
    }
    apply_dbus_device(&conn, &path, lighting)
}

fn device_caps(vid: Option<u16>, pid: Option<u16>) -> Option<Caps> {
    venomap_core::devices::from_usb(vid?, pid?).map(|spec| spec.caps)
}

/// The lighting with its effect replaced by the nearest the device has.
pub(crate) fn lighting_for_device(
    lighting: &Lighting,
    vid: Option<u16>,
    pid: Option<u16>,
) -> Lighting {
    let mut lighting = lighting.clone();
    if let Some(caps) = device_caps(vid, pid) {
        lighting.effect = caps.nearest_effect(lighting.effect);
    }
    lighting
}

fn has_single_color(vid: Option<u16>, pid: Option<u16>) -> bool {
    device_caps(vid, pid).is_some_and(|caps| caps.single_color)
}

/// OpenRazer's call for an effect on a one-colour backlight. Turning it off
/// is the same call as on every other device.
pub(crate) fn single_color_method(effect: LightingEffect) -> Option<&'static str> {
    match effect {
        LightingEffect::Static => Some("setStatic"),
        LightingEffect::Breath => Some("setPulsate"),
        _ => None,
    }
}

/// The object path of the OpenRazer device with these USB ids, or `None`
/// while OpenRazer does not serve it.
fn find_dbus_device(
    conn: &zbus::blocking::Connection,
    vid: Option<u16>,
    pid: Option<u16>,
) -> Result<Option<String>, ErrorCode> {
    let reply = conn
        .call_method(
            Some(OPENRAZER_BUS_NAME),
            OPENRAZER_ROOT,
            Some(DEVICES_INTERFACE),
            "getDevices",
            &(),
        )
        .map_err(|err| dbus_failed("getDevices", err))?;
    let serials: Vec<String> = reply
        .body()
        .deserialize()
        .map_err(|err| dbus_failed("getDevices", err))?;
    Ok(serials
        .into_iter()
        .map(|serial| format!("/org/razer/device/{serial}"))
        .find(|path| dbus_device_matches(conn, path, vid, pid)))
}

/// The signal OpenRazer sends once it serves a new device.
const DEVICE_ADDED_SIGNAL: &str = "device_added";
const DBUS_INTERFACE: &str = "org.freedesktop.DBus";
const NAME_OWNER_CHANGED_SIGNAL: &str = "NameOwnerChanged";

/// Calls `on_gained` each time OpenRazer may have started serving a device
/// it did not serve before: when it adds one, and when OpenRazer itself
/// starts. Blocks for as long as the session bus is up, so it runs on a
/// thread of its own.
pub fn watch_openrazer_devices(mut on_gained: impl FnMut()) -> zbus::Result<()> {
    use zbus::message::Type;
    let conn = zbus::blocking::Connection::session()?;
    let added = zbus::MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(DEVICES_INTERFACE)?
        .member(DEVICE_ADDED_SIGNAL)?
        .build();
    let owner = zbus::MatchRule::builder()
        .msg_type(Type::Signal)
        .interface(DBUS_INTERFACE)?
        .member(NAME_OWNER_CHANGED_SIGNAL)?
        .arg(0, OPENRAZER_BUS_NAME)?
        .build();
    // Listening starts before the rules are added, so no signal falls
    // between the two.
    let messages = zbus::blocking::MessageIterator::from(&conn);
    let proxy = zbus::blocking::fdo::DBusProxy::new(&conn)?;
    proxy.add_match_rule(added)?;
    proxy.add_match_rule(owner)?;
    for msg in messages.flatten() {
        if openrazer_gained_device(&msg) {
            on_gained();
        }
    }
    Ok(())
}

/// Whether a message means OpenRazer may serve a device it did not before:
/// it added one, or it took its bus name, starting or restarting.
pub(crate) fn openrazer_gained_device(msg: &zbus::message::Message) -> bool {
    if msg.message_type() != zbus::message::Type::Signal {
        return false;
    }
    let header = msg.header();
    let (Some(interface), Some(member)) = (header.interface(), header.member()) else {
        return false;
    };
    match (interface.as_str(), member.as_str()) {
        (DEVICES_INTERFACE, DEVICE_ADDED_SIGNAL) => true,
        (DBUS_INTERFACE, NAME_OWNER_CHANGED_SIGNAL) => msg
            .body()
            .deserialize::<(String, String, String)>()
            .is_ok_and(|(name, _old, new)| name == OPENRAZER_BUS_NAME && !new.is_empty()),
        _ => false,
    }
}

/// Logs a D-Bus call OpenRazer did not carry out, with its reason, and
/// gives the error the lighting callers expect.
fn dbus_failed(method: &str, err: impl std::fmt::Display) -> ErrorCode {
    crate::log::write(&lighting_failure_line(method, &err.to_string()));
    ErrorCode::Lighting
}

pub(crate) fn lighting_failure_line(method: &str, reason: &str) -> String {
    format!("{} {method}: {reason}", crate::log::LIGHTING_ERROR_TOKEN)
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
    let Some(got_spec) = venomap_core::devices::from_usb(got_vid, got_pid) else {
        return false;
    };
    // A device that comes on a cable and through a receiver is one device
    // to OpenRazer, served under whichever id it took first, so any of the
    // model's ids is the device asked for.
    match (want_vid, want_pid) {
        (Some(want_vid), Some(want_pid)) => venomap_core::devices::from_usb(want_vid, want_pid)
            .is_some_and(|want_spec| want_spec.model == got_spec.model),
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
    apply_dbus_matrix_effect(conn, path, lighting)?;
    apply_dbus_brightness(conn, path, lighting)
}

/// Sets the effect on the device's lighting matrix.
fn apply_dbus_matrix_effect(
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
    Ok(())
}

/// Sets the brightness of the device's lighting matrix.
fn apply_dbus_brightness(
    conn: &zbus::blocking::Connection,
    path: &str,
    lighting: &Lighting,
) -> Result<(), ErrorCode> {
    conn.call_method(
        Some(OPENRAZER_BUS_NAME),
        path,
        Some(BRIGHTNESS_INTERFACE),
        "setBrightness",
        &(f64::from(lighting.brightness),),
    )
    .map(|_| ())
    .map_err(|err| dbus_failed("setBrightness", err))
}

/// The charge of the device with these USB ids, if OpenRazer can read it.
pub fn read_battery(vid: u16, pid: u16) -> Option<venomap_core::types::Battery> {
    // Read every few seconds, so a device OpenRazer does not serve (yet)
    // is not an error worth a log line each time.
    off_tokio(|| {
        if !session_has_openrazer_blocking() {
            return None;
        }
        let conn = session_connection().ok()?;
        let path = find_dbus_device(&conn, Some(vid), Some(pid)).ok()??;
        let call = |method: &str| {
            conn.call_method(
                Some(OPENRAZER_BUS_NAME),
                path.as_str(),
                Some(POWER_INTERFACE),
                method,
                &(),
            )
            .ok()
        };
        let percent: f64 = call("getBattery")?.body().deserialize().ok()?;
        let charging: bool = call("isCharging")?.body().deserialize().ok()?;
        Some(battery_from(percent, charging))
    })
}

/// OpenRazer gives the charge as a fraction of 100, such as 74.1176.
pub(crate) fn battery_from(percent: f64, charging: bool) -> venomap_core::types::Battery {
    venomap_core::types::Battery {
        percent: percent.round().clamp(0.0, 100.0) as u8,
        charging,
    }
}

/// OpenRazer's scroll modes: 0 tactile, 1 free spin, 2 precision tactile.
/// Free spin goes back to tactile; either tactile mode goes to free spin.
pub(crate) fn toggled_scroll_mode(now: u8) -> u8 {
    const TACTILE: u8 = 0;
    const FREE_SPIN: u8 = 1;
    if now == FREE_SPIN {
        TACTILE
    } else {
        FREE_SPIN
    }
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
    let conn = session_connection().map_err(|err| dbus_failed("session bus", err))?;
    let Some(path) = find_dbus_device(&conn, vid, pid)? else {
        let wanted = match (vid, pid) {
            (Some(vid), Some(pid)) => format!("{vid:04x}:{pid:04x}"),
            _ => String::from("any supported id"),
        };
        return Err(dbus_failed(
            "getDevices",
            format!("OpenRazer serves no device for {wanted}"),
        ));
    };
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
    .map_err(|err| dbus_failed(method, err))
}

/// Lights one zone of a mouse through OpenRazer's per-zone interfaces,
/// whose methods carry the zone's name: `setLogoStatic`, `setScrollWave`.
/// Whether the device lights its `Grid` zone through its lighting matrix
/// (the Naga V3 Pro) rather than a side zone of its own.
fn grid_is_on_matrix(vid: Option<u16>, pid: Option<u16>) -> bool {
    match (vid, pid) {
        (Some(vid), Some(pid)) => {
            venomap_core::devices::from_usb(vid, pid).is_some_and(|spec| spec.caps.grid_on_matrix)
        }
        _ => false,
    }
}

/// Lights a grid that OpenRazer drives as the device's lighting matrix.
/// That matrix has no wave and no starlight on these mice, so wave shows as
/// spectrum and starlight as a steady colour. Its brightness is the
/// device's own `setBrightness`, as Polychromatic sets it. Both the effect
/// and the brightness reach every LED, so the logo and wheel are lit after.
fn apply_dbus_matrix_grid(
    conn: &zbus::blocking::Connection,
    path: &str,
    lighting: &Lighting,
) -> Result<(), ErrorCode> {
    let effect = match lighting.effect {
        LightingEffect::Wave => LightingEffect::Spectrum,
        LightingEffect::Starlight => LightingEffect::Static,
        effect => effect,
    };
    apply_dbus_matrix_effect(
        conn,
        path,
        &Lighting {
            effect,
            ..lighting.clone()
        },
    )?;
    if lighting.effect == LightingEffect::None {
        return Ok(());
    }
    apply_dbus_brightness(conn, path, lighting)
}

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
    .map_err(|err| dbus_failed(method, err))
}

fn apply_via_sysfs(
    lighting: &Lighting,
    vid: Option<u16>,
    pid: Option<u16>,
) -> Result<(), ErrorCode> {
    let node = find_sysfs_node(vid, pid).ok_or(ErrorCode::Lighting)?;
    let rgb = lighting.color.unwrap_or(FALLBACK_RGB);
    let effect_ok = match lighting.effect {
        LightingEffect::None => write_sysfs(&node, "matrix_effect_none", b"1"),
        LightingEffect::Static => write_sysfs(&node, "matrix_effect_static", &rgb),
        LightingEffect::Wave => write_sysfs(
            &node,
            "matrix_effect_wave",
            wave_sysfs_value().to_string().as_bytes(),
        ),
        LightingEffect::Spectrum => write_sysfs(&node, "matrix_effect_spectrum", b"1"),
        LightingEffect::Breath if has_single_color(vid, pid) => {
            write_sysfs(&node, "matrix_effect_pulsate", b"1")
        }
        LightingEffect::Breath => write_sysfs(&node, "matrix_effect_breath", &rgb),
        LightingEffect::Reactive => write_sysfs(
            &node,
            "matrix_effect_reactive",
            &[EFFECT_SPEED, rgb[0], rgb[1], rgb[2]],
        ),
        LightingEffect::Starlight => write_sysfs(
            &node,
            "matrix_effect_starlight",
            &[EFFECT_SPEED, rgb[0], rgb[1], rgb[2]],
        ),
    };
    let brightness = brightness_to_razer(lighting.brightness).to_string();
    let bright_ok = write_sysfs(&node, "matrix_brightness", brightness.as_bytes());
    if effect_ok && bright_ok {
        Ok(())
    } else {
        Err(ErrorCode::Lighting)
    }
}

fn write_sysfs(node: &Path, name: &str, bytes: &[u8]) -> bool {
    fs::write(node.join(name), bytes).is_ok()
}

pub fn find_sysfs_node(vid: Option<u16>, pid: Option<u16>) -> Option<PathBuf> {
    let dir = fs::read_dir(RAZERKBD_SYSFS).ok()?;
    for entry in dir.flatten() {
        let path = entry.path();
        if !path.join("matrix_brightness").is_file() {
            continue;
        }
        let name = entry.file_name();
        let name = name.to_string_lossy();
        if sysfs_entry_matches(&name, vid, pid) {
            return Some(path);
        }
    }
    None
}

pub(crate) fn sysfs_entry_matches(name: &str, vid: Option<u16>, pid: Option<u16>) -> bool {
    match (vid, pid) {
        (Some(vid), Some(pid)) => {
            venomap_core::remap::allow_grab(vid, pid) && sysfs_name_matches(name, vid, pid)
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
    use venomap_core::constants::{USB_PID_TARTARUS_PRO, USB_PID_TARTARUS_V2};

    #[test]
    fn the_orbweavers_get_effects_openrazer_has_for_them() {
        use venomap_core::constants::{USB_PID_ORBWEAVER, USB_PID_ORBWEAVER_CHROMA};
        let shown = |pid, effect| {
            let wanted = Lighting {
                effect,
                brightness: 60,
                color: Some([1, 2, 3]),
            };
            let got = lighting_for_device(&wanted, Some(USB_VID_RAZER), Some(pid));
            assert_eq!((got.brightness, got.color), (60, wanted.color));
            got.effect
        };
        use LightingEffect::{Breath, Reactive, Static, Wave};
        assert_eq!(shown(USB_PID_ORBWEAVER, Wave), Static);
        assert_eq!(shown(USB_PID_ORBWEAVER, Breath), Breath);
        assert_eq!(shown(USB_PID_ORBWEAVER_CHROMA, Wave), Wave);
        assert_eq!(shown(USB_PID_ORBWEAVER_CHROMA, Reactive), Static);
        assert_eq!(shown(USB_PID_TARTARUS_V2, Reactive), Reactive);
        assert!(has_single_color(
            Some(USB_VID_RAZER),
            Some(USB_PID_ORBWEAVER)
        ));
        assert_eq!(single_color_method(Static), Some("setStatic"));
        assert_eq!(single_color_method(Breath), Some("setPulsate"));
        assert_eq!(single_color_method(LightingEffect::None), None);
    }

    #[test]
    fn battery_rounds_and_stays_in_range() {
        assert_eq!(battery_from(74.1176, false).percent, 74);
        assert_eq!(battery_from(99.6, true).percent, 100);
        assert_eq!(battery_from(-3.0, false).percent, 0);
        assert_eq!(battery_from(250.0, false).percent, 100);
        assert!(battery_from(50.0, true).charging);
    }

    #[test]
    fn scroll_mode_toggles_between_tactile_and_free_spin() {
        assert_eq!(toggled_scroll_mode(0), 1, "tactile to free spin");
        assert_eq!(toggled_scroll_mode(1), 0, "free spin to tactile");
        assert_eq!(toggled_scroll_mode(2), 1, "precision tactile to free spin");
    }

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
    fn razer_conf_sync_line_is_set_in_place() {
        let conf = "[General]\nverbose_logging = False\n\n[Startup]\nsync_effects_enabled = True\nrestore_persistence = True\n";
        assert_eq!(
            razer_conf_with_sync(conf, false),
            "[General]\nverbose_logging = False\n\n[Startup]\nsync_effects_enabled = False\nrestore_persistence = True\n"
        );
        assert_eq!(razer_conf_with_sync(conf, true), conf);
    }

    #[test]
    fn razer_conf_sync_line_is_added_where_missing() {
        assert_eq!(
            razer_conf_with_sync("[Startup]\nrestore_persistence = True\n", false),
            "[Startup]\nsync_effects_enabled = False\nrestore_persistence = True\n"
        );
        assert_eq!(
            razer_conf_with_sync("[General]\nverbose_logging = False\n", false),
            "[General]\nverbose_logging = False\n\n[Startup]\nsync_effects_enabled = False\n"
        );
        assert_eq!(
            razer_conf_with_sync("", false),
            "[Startup]\nsync_effects_enabled = False\n"
        );
    }

    #[test]
    fn razer_conf_sync_key_in_another_section_is_left_alone() {
        assert_eq!(
            razer_conf_with_sync("[General]\nsync_effects_enabled = True\n", false),
            "[General]\nsync_effects_enabled = True\n\n[Startup]\nsync_effects_enabled = False\n"
        );
    }

    #[test]
    fn lighting_refuses_naga_and_unknown_ids() {
        use venomap_core::constants::USB_PID_NAGA_PRO_1;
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
        assert!(!lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_TARTARUS_V2)),
            Some(USB_VID_RAZER),
            Some(0x0001)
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

    fn signal(
        interface: &str,
        member: &str,
        body: &(impl serde::Serialize + zbus::zvariant::DynamicType),
    ) -> zbus::message::Message {
        zbus::message::Message::signal("/org/razer", interface, member)
            .unwrap()
            .build(body)
            .unwrap()
    }

    #[test]
    fn openrazer_adding_a_device_or_starting_up_counts_as_a_new_device() {
        assert!(openrazer_gained_device(&signal(
            DEVICES_INTERFACE,
            DEVICE_ADDED_SIGNAL,
            &()
        )));
        let owner = |name: &str, new: &str| {
            signal(DBUS_INTERFACE, NAME_OWNER_CHANGED_SIGNAL, &(name, "", new))
        };
        assert!(openrazer_gained_device(&owner(OPENRAZER_BUS_NAME, ":1.42")));
        assert!(
            !openrazer_gained_device(&owner(OPENRAZER_BUS_NAME, "")),
            "OpenRazer quitting"
        );
        assert!(
            !openrazer_gained_device(&owner("org.kde.StatusNotifierWatcher", ":1.7")),
            "another name"
        );
        assert!(!openrazer_gained_device(&signal(
            DEVICES_INTERFACE,
            "device_removed",
            &()
        )));
    }

    #[test]
    fn a_failed_call_is_logged_with_its_method_and_reason() {
        assert_eq!(
            lighting_failure_line("setLogoStatic", "timed out"),
            "lighting_error setLogoStatic: timed out"
        );
    }

    #[test]
    fn the_v3_pro_is_found_under_either_of_its_ids() {
        use venomap_core::devices::naga::{
            USB_PID_NAGA_V3_PRO_RECEIVER, USB_PID_NAGA_V3_PRO_WIRED,
        };
        let receiver = Some((USB_VID_RAZER, USB_PID_NAGA_V3_PRO_RECEIVER));
        let wired = Some((USB_VID_RAZER, USB_PID_NAGA_V3_PRO_WIRED));
        let want = (Some(USB_VID_RAZER), Some(USB_PID_NAGA_V3_PRO_WIRED));
        assert!(lighting_ids_match(receiver, want.0, want.1));
        assert!(lighting_ids_match(wired, want.0, want.1));
        assert!(lighting_ids_match(
            wired,
            Some(USB_VID_RAZER),
            Some(USB_PID_NAGA_V3_PRO_RECEIVER)
        ));
        assert!(!lighting_ids_match(
            Some((USB_VID_RAZER, USB_PID_TARTARUS_V2)),
            want.0,
            want.1
        ));
    }

    #[tokio::test]
    async fn openrazer_bus_probe_does_not_panic_inside_tokio_runtime() {
        use venomap_core::constants::USB_PID_NAGA_PRO_1;
        let _owned = session_has_openrazer();
        let naga = OpenRazerClient::new(Some(USB_VID_RAZER), Some(USB_PID_NAGA_PRO_1));
        let _ = naga.available();
        let tartarus = OpenRazerClient::new(Some(USB_VID_RAZER), Some(USB_PID_TARTARUS_V2));
        let _ = tartarus.available();
    }

    #[test]
    fn only_the_v3_pro_lights_its_grid_through_the_matrix() {
        assert!(grid_is_on_matrix(Some(USB_VID_RAZER), Some(0x00e8)));
        assert!(grid_is_on_matrix(Some(USB_VID_RAZER), Some(0x00e7)));
        assert!(!grid_is_on_matrix(Some(USB_VID_RAZER), Some(0x008d)));
        assert!(!grid_is_on_matrix(None, None));
    }
}
