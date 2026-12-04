//! The Tartarus V2 Pro's three thumb buttons.
//!
//! In normal device mode the pad sends B, M and C for them on its boot
//! keyboard, the same codes two face keys send, so they cannot be told apart.
//! In driver mode (`device_mode` = `03 00`, set through OpenRazer's
//! `razerkbd` sysfs node) the face keys move to the interface 1 keyboard,
//! which the daemon already grabs, and the thumb buttons arrive only as a
//! vendor `0x04` report on interface 1's hidraw node, each with a code of its
//! own. This module puts the pad in driver mode while the daemon holds it,
//! reads that hidraw node, and turns the reports into key events.
//!
//! If the daemon dies without restoring normal mode, the face keys still
//! type through interface 1; only the thumb buttons go quiet until the pad
//! is replugged.

use opentartarus_core::keymap::{v2_pro_thumb_code_from_vendor, V2_PRO_THUMB_REPORT_ID};
use std::collections::BTreeSet;
use std::fs::{self, File, OpenOptions};
use std::io::{ErrorKind, Read, Write};
use std::os::fd::{AsRawFd, RawFd};
use std::os::unix::fs::OpenOptionsExt;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::{Duration, Instant};

const HID_DEVICES: &str = "/sys/bus/hid/devices";
const V2_PRO_HID_PREFIX: &str = "0003:1532:02EB.";
const THUMB_INTERFACE: u8 = 1;
const DEVICE_MODE_FILE: &str = "device_mode";
const DRIVER_MODE: [u8; 2] = [0x03, 0x00];
const NORMAL_MODE: [u8; 2] = [0x00, 0x00];
const REPORT_BUFFER: usize = 64;
/// The shortest time between two driver-mode writes made because a key
/// arrived on the boot keyboard, so a pad that refuses the mode is not
/// hammered with writes on every key.
const REASSERT_INTERVAL: Duration = Duration::from_secs(2);

/// The device_mode node the daemon last switched to driver mode, so quitting
/// can put the pad back however the daemon stops.
static DRIVER_MODE_NODE: Mutex<Option<PathBuf>> = Mutex::new(None);

#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct V2ProHidPaths {
    /// The `/dev/hidrawN` node of interface 1.
    pub thumb_hidraw: Option<PathBuf>,
    /// OpenRazer's `device_mode` sysfs node (on interface 3).
    pub device_mode: Option<PathBuf>,
}

/// Finds the V2 Pro's interface 1 hidraw node and its device_mode node.
pub fn find_v2_pro_hid_paths() -> V2ProHidPaths {
    let mut out = V2ProHidPaths::default();
    let Ok(entries) = fs::read_dir(HID_DEVICES) else {
        return out;
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().to_uppercase();
        if !name.starts_with(V2_PRO_HID_PREFIX) {
            continue;
        }
        let dir = entry.path();
        let mode = dir.join(DEVICE_MODE_FILE);
        if out.device_mode.is_none() && mode.exists() {
            out.device_mode = Some(mode);
        }
        if out.thumb_hidraw.is_none() && interface_number(&dir) == Some(THUMB_INTERFACE) {
            out.thumb_hidraw = hidraw_node(&dir);
        }
    }
    out
}

/// The V2 Pro's boot keyboard interface. Keys arrive here only in normal
/// mode; in driver mode they come through interface 1.
pub const BOOT_KEYBOARD_INTERFACE: u8 = 2;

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

/// Puts the pad in driver mode and remembers the node for [`restore_normal_mode`].
pub fn enter_driver_mode(path: &Path) -> std::io::Result<()> {
    write_mode(path, DRIVER_MODE)?;
    if let Ok(mut held) = DRIVER_MODE_NODE.lock() {
        *held = Some(path.to_path_buf());
    }
    Ok(())
}

/// Puts the pad back in normal mode if the daemon switched it, so it works
/// as Razer ships it once the daemon is gone. Safe to call more than once.
pub fn restore_normal_mode() {
    let path = DRIVER_MODE_NODE
        .lock()
        .ok()
        .and_then(|mut held| held.take());
    if let Some(path) = path {
        if path.exists() {
            let _ = write_mode(&path, NORMAL_MODE);
        }
    }
}

/// Forgets the remembered node without writing to it, for an unplugged pad.
pub fn forget_driver_mode() {
    if let Ok(mut held) = DRIVER_MODE_NODE.lock() {
        *held = None;
    }
}

/// Turns one interface 1 report into thumb button edges, as
/// `(code, value)` pairs: releases first, then presses. `held` is the set of
/// vendor codes held after the previous report, and is updated. Reports that
/// are not the thumb report (the analog key depth reports, for one) change
/// nothing.
pub fn decode_thumb_report(held: &mut BTreeSet<u8>, report: &[u8]) -> Vec<(u16, i32)> {
    if report.first() != Some(&V2_PRO_THUMB_REPORT_ID) {
        return Vec::new();
    }
    let now: BTreeSet<u8> = report[1..]
        .iter()
        .copied()
        .filter(|vendor| v2_pro_thumb_code_from_vendor(*vendor).is_some())
        .collect();
    let mut edges = Vec::new();
    for vendor in held.difference(&now) {
        if let Some(code) = v2_pro_thumb_code_from_vendor(*vendor) {
            edges.push((code, 0));
        }
    }
    for vendor in now.difference(held) {
        if let Some(code) = v2_pro_thumb_code_from_vendor(*vendor) {
            edges.push((code, 1));
        }
    }
    *held = now;
    edges
}

/// Reads the thumb buttons from interface 1's hidraw node.
pub struct ThumbReader {
    file: File,
    held: BTreeSet<u8>,
}

impl ThumbReader {
    pub fn open(path: &Path) -> std::io::Result<Self> {
        let file = OpenOptions::new()
            .read(true)
            .custom_flags(libc::O_NONBLOCK)
            .open(path)?;
        Ok(Self {
            file,
            held: BTreeSet::new(),
        })
    }

    pub fn raw_fd(&self) -> RawFd {
        self.file.as_raw_fd()
    }

    /// Every thumb edge waiting on the node. `Err` means the node is gone.
    pub fn read_edges(&mut self) -> std::io::Result<Vec<(u16, i32)>> {
        let mut edges = Vec::new();
        let mut buf = [0u8; REPORT_BUFFER];
        loop {
            match self.file.read(&mut buf) {
                Ok(0) => return Err(ErrorKind::UnexpectedEof.into()),
                Ok(n) => edges.extend(decode_thumb_report(&mut self.held, &buf[..n])),
                Err(err) if err.kind() == ErrorKind::WouldBlock => return Ok(edges),
                Err(err) if err.kind() == ErrorKind::Interrupted => continue,
                Err(err) => return Err(err),
            }
        }
    }
}

/// What the daemon holds for a grabbed V2 Pro beyond its evdev nodes.
pub struct V2ProExtra {
    pub reader: Option<ThumbReader>,
    device_mode: Option<PathBuf>,
    last_assert: Option<Instant>,
}

impl V2ProExtra {
    /// Switches the pad to driver mode and opens the thumb reader. Either
    /// can fail on its own; the result is logged by the caller through
    /// `problems`, and the pad keeps working without the thumb buttons.
    pub fn start(paths: V2ProHidPaths, problems: &mut Vec<String>) -> Self {
        let mut extra = Self {
            reader: None,
            device_mode: paths.device_mode,
            last_assert: None,
        };
        match &extra.device_mode {
            Some(path) => {
                if let Err(err) = enter_driver_mode(path) {
                    problems.push(format!("v2pro driver mode {}: {err}", path.display()));
                }
                extra.last_assert = Some(Instant::now());
            }
            None => problems.push(String::from(
                "v2pro driver mode: no device_mode node (is OpenRazer's razerkbd bound?)",
            )),
        }
        match &paths.thumb_hidraw {
            Some(path) => match ThumbReader::open(path) {
                Ok(reader) => extra.reader = Some(reader),
                Err(err) => problems.push(format!("v2pro thumb hidraw {}: {err}", path.display())),
            },
            None => problems.push(String::from("v2pro thumb hidraw: interface 1 not found")),
        }
        extra
    }

    /// A key arrived on the boot keyboard, which only happens in normal mode:
    /// the pad left driver mode (a USB reset, a resume). Switch it back,
    /// at most once per [`REASSERT_INTERVAL`].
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use opentartarus_core::keymap::{
        V2_PRO_THUMB_BUTTON_1_CODE, V2_PRO_THUMB_BUTTON_2_CODE, V2_PRO_THUMB_BUTTON_3_CODE,
    };

    fn report(codes: &[u8]) -> Vec<u8> {
        let mut out = vec![0u8; 48];
        out[0] = 0x04;
        out[1..=codes.len()].copy_from_slice(codes);
        out
    }

    #[test]
    fn captured_presses_and_releases_decode() {
        let mut held = BTreeSet::new();
        // Recorded from a real V2 Pro in driver mode: thumb 1, 2, 3 in turn.
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x01])),
            vec![(V2_PRO_THUMB_BUTTON_1_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[])),
            vec![(V2_PRO_THUMB_BUTTON_1_CODE, 0)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x67])),
            vec![(V2_PRO_THUMB_BUTTON_2_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x68])),
            vec![
                (V2_PRO_THUMB_BUTTON_2_CODE, 0),
                (V2_PRO_THUMB_BUTTON_3_CODE, 1)
            ]
        );
    }

    #[test]
    fn two_buttons_held_together_release_one_at_a_time() {
        let mut held = BTreeSet::new();
        decode_thumb_report(&mut held, &report(&[0x67]));
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x67, 0x68])),
            vec![(V2_PRO_THUMB_BUTTON_3_CODE, 1)]
        );
        assert_eq!(
            decode_thumb_report(&mut held, &report(&[0x68])),
            vec![(V2_PRO_THUMB_BUTTON_2_CODE, 0)]
        );
    }

    #[test]
    fn other_reports_and_unknown_codes_are_ignored() {
        let mut held = BTreeSet::new();
        // An analog key depth report and a keyboard report, as captured.
        let mut depth = vec![0u8; 48];
        depth[..4].copy_from_slice(&[0x0b, 0x1f, 0x0a, 0x78]);
        assert!(decode_thumb_report(&mut held, &depth).is_empty());
        let mut keys = vec![0u8; 48];
        keys[..3].copy_from_slice(&[0x01, 0x00, 0x10]);
        assert!(decode_thumb_report(&mut held, &keys).is_empty());
        assert!(decode_thumb_report(&mut held, &report(&[0x55])).is_empty());
        assert!(held.is_empty());
    }
}
