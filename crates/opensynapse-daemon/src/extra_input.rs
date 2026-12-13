//! Driver mode and hidraw input for devices whose spec asks for them.
//!
//! Some devices only report every key on its own in OpenRazer's driver mode
//! (`device_mode` = `03 00`), and some keys then arrive only as vendor
//! reports on a hidraw node:
//!
//! - The Tartarus V2 Pro's three thumb buttons send B, M and C in normal
//!   mode, the same codes as two face keys. In driver mode they arrive as a
//!   `0x04` report on interface 1.
//!
//! This module switches a device to driver mode while the daemon holds it,
//! reads its hidraw node through the spec's [`HidDecoder`], and puts every
//! device it switched back to normal mode when the daemon stops.
//!
//! If the daemon dies without restoring normal mode, the device's keys still
//! type; only the hidraw-only keys go quiet until it is replugged.

use opensynapse_core::constants::USB_VID_RAZER;
use opensynapse_core::devices::{naga::side_plate_report, DeviceSpec, HidDecoder};
use opensynapse_core::types::SidePlate;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HID_DEVICES: &str = "/sys/bus/hid/devices";
const DEVICE_MODE_FILE: &str = "device_mode";
const DRIVER_MODE: [u8; 2] = [0x03, 0x00];
const NORMAL_MODE: [u8; 2] = [0x00, 0x00];
const REPORT_BUFFER: usize = 64;
/// The shortest time between two driver-mode writes made because a key
/// arrived on the normal-mode interface, so a device that refuses the mode is
/// not hammered with writes on every key.
const REASSERT_INTERVAL: Duration = Duration::from_secs(2);

/// Every device_mode node the daemon switched to driver mode, so quitting
/// can put each device back however the daemon stops.
static DRIVER_MODE_NODES: Mutex<Vec<PathBuf>> = Mutex::new(Vec::new());

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct HidPaths {
    /// The `/dev/hidrawN` node of the spec's extra input interface.
    pub hidraw: Option<PathBuf>,
    /// OpenRazer's `device_mode` sysfs node.
    pub device_mode: Option<PathBuf>,
    /// The hidraw node that reports side plate swaps, on a mouse that
    /// takes side plates.
    pub side_plate: Option<PathBuf>,
}

/// Finds a device's extra input hidraw node and its device_mode node, for
/// the USB product id it is plugged in as.
pub fn find_hid_paths(spec: &DeviceSpec, pid: u16) -> HidPaths {
    let prefix = format!("0003:{USB_VID_RAZER:04X}:{pid:04X}.");
    let mut out = HidPaths::default();
    let Ok(entries) = fs::read_dir(HID_DEVICES) else {
        return out;
    };
    let mut dirs: Vec<PathBuf> = entries
        .flatten()
        .filter(|entry| {
            entry
                .file_name()
                .to_string_lossy()
                .to_uppercase()
                .starts_with(&prefix)
        })
        .map(|entry| entry.path())
        .collect();
    dirs.sort();
    for dir in dirs {
        let mode = dir.join(DEVICE_MODE_FILE);
        if out.device_mode.is_none() && mode.exists() {
            out.device_mode = Some(mode);
        }
        if let Some(extra) = spec.extra_input {
            if out.hidraw.is_none() && interface_number(&dir) == Some(extra.interface) {
                out.hidraw = hidraw_node(&dir);
            }
        }
        if let Some(interface) = spec.side_plate_interface {
            if out.side_plate.is_none() && interface_number(&dir) == Some(interface) {
                out.side_plate = hidraw_node(&dir);
            }
        }
    }
    out
}

/// The USB interface an evdev node (`/dev/input/eventN`) belongs to.
pub fn evdev_interface_number(node: &Path) -> Option<u8> {
    let name = node.file_name()?;
    let real = fs::canonicalize(Path::new("/sys/class/input").join(name)).ok()?;
    real.ancestors().find_map(|dir| {
        let text = fs::read_to_string(dir.join("bInterfaceNumber")).ok()?;
        u8::from_str_radix(text.trim(), 16).ok()
    })
}

fn interface_number(hid_dir: &Path) -> Option<u8> {
    let real = fs::canonicalize(hid_dir).ok()?;
    let text = fs::read_to_string(real.parent()?.join("bInterfaceNumber")).ok()?;
    u8::from_str_radix(text.trim(), 16).ok()
}

fn hidraw_node(hid_dir: &Path) -> Option<PathBuf> {
    fs::read_dir(hid_dir.join("hidraw"))
        .ok()?
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .find(|name| name.starts_with("hidraw"))
        .map(|name| PathBuf::from("/dev").join(name))
}

fn write_mode(path: &Path, mode: [u8; 2]) -> std::io::Result<()> {
    OpenOptions::new().write(true).open(path)?.write_all(&mode)
}

/// Puts a device in driver mode and remembers the node for
/// [`restore_normal_mode`].
pub fn enter_driver_mode(path: &Path) -> std::io::Result<()> {
    write_mode(path, DRIVER_MODE)?;
    if let Ok(mut held) = DRIVER_MODE_NODES.lock() {
        if !held.iter().any(|node| node == path) {
            held.push(path.to_path_buf());
        }
    }
    Ok(())
}

/// Puts every device the daemon switched back in normal mode, so each works
/// as Razer ships it once the daemon is gone. Safe to call more than once.
pub fn restore_normal_mode() {
    let nodes = DRIVER_MODE_NODES
        .lock()
        .map(|mut held| std::mem::take(&mut *held))
        .unwrap_or_default();
    for path in nodes {
        if path.exists() {
            let _ = write_mode(&path, NORMAL_MODE);
        }
    }
}

/// Forgets a remembered node without writing to it, for an unplugged device.
pub fn forget_driver_mode(path: &Path) {
    if let Ok(mut held) = DRIVER_MODE_NODES.lock() {
        held.retain(|node| node != path);
    }
}

/// Reads one device's hidraw node and decodes its reports.
pub struct HidReader {
    file: File,
    decoder: Box<dyn HidDecoder>,
}

impl HidReader {
    pub fn open(path: &Path, decoder: Box<dyn HidDecoder>) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self { file, decoder })
    }

    pub fn raw_fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Every edge waiting on the node. `Err` means the node is gone.
    pub fn read_edges(&mut self) -> std::io::Result<Vec<(u16, i32)>> {
        let mut edges = Vec::new();
        let mut buf = [0u8; REPORT_BUFFER];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => edges.extend(self.decoder.decode(&buf[..n])),
                Err(err) if err.kind() == ErrorKind::WouldBlock => return Ok(edges),
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            }
        }
    }
}

/// Reads a mouse's side plate swaps from its hidraw node.
pub struct SidePlateReader {
    file: File,
}

impl SidePlateReader {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self { file })
    }

    pub fn raw_fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// The plate the last swap waiting on the node put on, if one did. A
    /// plate taken off and not yet replaced says nothing. `Err` means the
    /// node is gone.
    pub fn read_swap(&mut self) -> std::io::Result<Option<SidePlate>> {
        let mut plate = None;
        let mut buf = [0u8; REPORT_BUFFER];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => {
                    if let Some(Some(on)) = side_plate_report(&buf[..n]) {
                        plate = Some(on);
                    }
                }
                Err(err) if err.kind() == ErrorKind::WouldBlock => return Ok(plate),
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            }
        }
    }
}

/// What the daemon holds for a grabbed device beyond its evdev nodes: its
/// driver mode and its hidraw reader.
pub struct ExtraInput {
    pub reader: Option<HidReader>,
    /// The node that reports side plate swaps, if the mouse takes plates.
    pub side_plate: Option<SidePlateReader>,
    device_mode: Option<PathBuf>,
    last_assert: Option<Instant>,
}

impl ExtraInput {
    /// Switches the device to driver mode if its spec asks for it, and opens
    /// its hidraw reader if it has one. Either can fail on its own; the
    /// result is logged by the caller through `problems`, and the device
    /// keeps working without the keys that need them.
    pub fn start(spec: &DeviceSpec, paths: HidPaths, problems: &mut Vec<String>) -> Self {
        let mut extra = Self {
            reader: None,
            side_plate: None,
            device_mode: None,
            last_assert: None,
        };
        if spec.needs_driver_mode {
            extra.device_mode = paths.device_mode;
            match &extra.device_mode {
                Some(path) => {
                    if let Err(err) = enter_driver_mode(path) {
                        problems.push(format!(
                            "{} driver mode {}: {err}",
                            spec.name,
                            path.display()
                        ));
                    }
                    extra.last_assert = Some(Instant::now());
                }
                None => problems.push(format!(
                    "{} driver mode: no device_mode node (is OpenRazer's driver bound?)",
                    spec.name
                )),
            }
        }
        if let Some(extra_spec) = spec.extra_input {
            match &paths.hidraw {
                Some(path) => match HidReader::open(path, (extra_spec.decoder)()) {
                    Ok(reader) => extra.reader = Some(reader),
                    Err(err) => {
                        problems.push(format!("{} hidraw {}: {err}", spec.name, path.display()))
                    }
                },
                None => problems.push(format!(
                    "{} hidraw: interface {} not found",
                    spec.name, extra_spec.interface
                )),
            }
        }
        if spec.side_plate_interface.is_some() {
            match &paths.side_plate {
                Some(path) => match SidePlateReader::open(path) {
                    Ok(reader) => extra.side_plate = Some(reader),
                    Err(err) => problems.push(format!(
                        "{} side plate hidraw {}: {err}",
                        spec.name,
                        path.display()
                    )),
                },
                None => problems.push(format!("{} side plate: hidraw node not found", spec.name)),
            }
        }
        extra
    }

    /// A key arrived on the normal-mode interface: the device left driver
    /// mode (a USB reset, a resume). Switch it back, at most once per
    /// [`REASSERT_INTERVAL`].
    pub fn reassert_driver_mode(&mut self) -> Option<std::io::Result<()>> {
        let path = self.device_mode.as_ref()?;
        if self
            .last_assert
            .is_some_and(|at| at.elapsed() < REASSERT_INTERVAL)
        {
            return None;
        }
        self.last_assert = Some(Instant::now());
        Some(enter_driver_mode(path))
    }

    /// The device went away: there is no mode to restore.
    pub fn forget(&self) {
        if let Some(path) = &self.device_mode {
            forget_driver_mode(path);
        }
    }
}
