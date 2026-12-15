use ksni::menu::StandardItem;
use ksni::Handle;
use ksni::Tray;
use opensynapse_core::pack::shipped_profile;
use opensynapse_core::types::Battery;
use opensynapse_core::types::DeviceModel;
use serde_json::Value;
use tokio::sync::mpsc::UnboundedSender;

pub const TRAY_ID: &str = "opensynapse";
pub const MENU_PROFILES: &str = "Profiles";
pub const MENU_OPEN: &str = "Open";
pub const MENU_QUIT: &str = "Quit";
const TRAY_ICON_NAME: &str = "opensynapse";
/// The shipped profile the daemon falls back to.
const DEFAULT_PROFILE_ID: &str = "default";

const TRAY_ICON_PNG: &[u8] = include_bytes!("../../../packaging/icons/opensynapse-64.png");
pub const TRAY_ICON_SIZE: i32 = 64;
pub const ICON_BYTES_PER_PIXEL: usize = 4;

const ALPHA_INDEX: usize = 3;

#[derive(Debug, Clone)]
pub enum TrayCmd {
    Open,
    Quit,
    ApplyProfile(DeviceModel, String),
}

pub fn tray_tooltip(profile_name: &str) -> String {
    format!("OpenSynapse — {profile_name}")
}

/// One row of the tray's profile submenu: the id to apply and the name to
/// show. Built from the same list the window reads, so a custom profile and
/// a renamed one read the same in both places.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TrayProfile {
    pub id: String,
    pub name: String,
}

/// Reads the rows of a `ListProfiles` result. A row without an id or a name
/// is left out rather than shown as a blank entry.
pub fn profiles_from_rows(result: &Value) -> Vec<TrayProfile> {
    let Some(rows) = result.get("profiles").and_then(Value::as_array) else {
        return Vec::new();
    };
    rows.iter()
        .filter_map(|row| {
            let id = row.get("id").and_then(Value::as_str)?;
            let name = row.get("name").and_then(Value::as_str)?;
            Some(TrayProfile {
                id: id.to_owned(),
                name: name.to_owned(),
            })
        })
        .collect()
}

/// What the tooltip calls the live profile. The list carries the name the
/// user sees, which a shipped lookup would miss for a custom or renamed one.
pub fn active_profile_name(active_id: Option<&str>, profiles: &[TrayProfile]) -> String {
    let Some(active_id) = active_id else {
        return default_profile_name();
    };
    profiles
        .iter()
        .find(|profile| profile.id == active_id)
        .map(|profile| profile.name.clone())
        .unwrap_or_else(|| active_id.to_owned())
}

/// The name of the profile the daemon falls back to with nothing applied.
pub fn default_profile_name() -> String {
    shipped_profile(DEFAULT_PROFILE_ID)
        .map(|profile| profile.name)
        .unwrap_or_else(|_| DEFAULT_PROFILE_ID.to_owned())
}

pub fn tray_cmd_requests_quit(cmd: Option<TrayCmd>) -> bool {
    matches!(cmd, Some(TrayCmd::Quit))
}

/// The names the submenu shows, in the order the list gives them: the
/// shipped profiles in pack order, then the user's own.
pub fn tray_profile_submenu_labels(profiles: &[TrayProfile]) -> Vec<String> {
    profiles
        .iter()
        .map(|profile| profile.name.clone())
        .collect()
}

/// The top level of the tray menu. Profiles live one level down.
pub fn tray_menu_labels(_active_name: &str) -> Vec<String> {
    vec![
        String::from(MENU_PROFILES),
        String::from(MENU_OPEN),
        String::from(MENU_QUIT),
    ]
}

/// Decodes the embedded PNG. Returns `None` rather than panicking, so a bad
/// asset degrades to the old blank icon instead of taking the daemon down.
pub fn tray_icon_rgba() -> Option<(u32, u32, Vec<u8>)> {
    let decoder = png::Decoder::new(TRAY_ICON_PNG);
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0u8; reader.output_buffer_size()];
    let info = reader.next_frame(&mut buffer).ok()?;
    if info.color_type != png::ColorType::Rgba || info.bit_depth != png::BitDepth::Eight {
        return None;
    }
    buffer.truncate(info.buffer_size());
    Some((info.width, info.height, buffer))
}

/// The tray icon, in the ARGB32 network byte order `ksni` asks for.
pub fn tray_icon_pixmap() -> Vec<ksni::Icon> {
    let Some((width, height, rgba)) = tray_icon_rgba() else {
        return Vec::new();
    };
    let mut argb = Vec::with_capacity(rgba.len());
    for pixel in rgba.chunks_exact(ICON_BYTES_PER_PIXEL) {
        argb.push(pixel[ALPHA_INDEX]);
        argb.push(pixel[0]);
        argb.push(pixel[1]);
        argb.push(pixel[2]);
    }
    vec![ksni::Icon {
        width: width as i32,
        height: height as i32,
        data: argb,
    }]
}

/// One connected device as the tray shows it: its profiles and the live
/// one's name.
#[derive(Debug, Clone)]
pub struct TrayDevice {
    pub model: DeviceModel,
    pub name: String,
    pub profile_name: String,
    pub profiles: Vec<TrayProfile>,
    /// The charge, on a wireless device OpenRazer can read.
    pub battery: Option<Battery>,
}

/// A device's charge as the tray words it, such as "Naga V3 Pro: 74%".
pub fn battery_label(name: &str, battery: Battery) -> String {
    let state = if battery.charging {
        ", charging"
    } else if battery.is_low() {
        ", low"
    } else {
        ""
    };
    format!("{name}: {}%{state}", battery.percent)
}

/// The tooltip's text: one line per connected device.
pub fn tray_description(devices: &[TrayDevice]) -> String {
    if devices.is_empty() {
        return String::from("No device connected");
    }
    devices
        .iter()
        .map(|device| match device.battery {
            Some(battery) => format!(
                "{}: {} · {}%",
                device.name, device.profile_name, battery.percent
            ),
            None => format!("{}: {}", device.name, device.profile_name),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

pub struct OpenSynapseTray {
    pub devices: Vec<TrayDevice>,
    tx: UnboundedSender<TrayCmd>,
}

impl OpenSynapseTray {
    pub fn new(devices: Vec<TrayDevice>, tx: UnboundedSender<TrayCmd>) -> Self {
        Self { devices, tx }
    }

    fn send(&self, cmd: TrayCmd) {
        let _ = self.tx.send(cmd);
    }

    /// The title names the live profile when one device is connected, and
    /// leaves the per-device detail to the tooltip otherwise.
    fn title_text(&self) -> String {
        match self.devices.as_slice() {
            [one] => tray_tooltip(&one.profile_name),
            _ => String::from("OpenSynapse"),
        }
    }
}

impl Tray for OpenSynapseTray {
    fn id(&self) -> String {
        TRAY_ID.into()
    }

    fn title(&self) -> String {
        self.title_text()
    }

    fn icon_name(&self) -> String {
        TRAY_ICON_NAME.into()
    }

    fn icon_pixmap(&self) -> Vec<ksni::Icon> {
        tray_icon_pixmap()
    }

    fn tool_tip(&self) -> ksni::ToolTip {
        ksni::ToolTip {
            icon_name: TRAY_ICON_NAME.into(),
            icon_pixmap: tray_icon_pixmap(),
            title: self.title_text(),
            description: tray_description(&self.devices),
        }
    }

    fn activate(&mut self, _x: i32, _y: i32) {
        self.send(TrayCmd::Open);
    }

    fn menu(&self) -> Vec<ksni::MenuItem<Self>> {
        use ksni::menu::SubMenu;

        let mut items = Vec::new();
        // The charge of each wireless device first, as plain lines.
        for device in &self.devices {
            if let Some(battery) = device.battery {
                items.push(
                    StandardItem {
                        label: battery_label(&device.name, battery),
                        icon_name: String::from(if battery.charging {
                            "battery-good-charging"
                        } else if battery.is_low() {
                            "battery-caution"
                        } else {
                            "battery-good"
                        }),
                        enabled: false,
                        ..Default::default()
                    }
                    .into(),
                );
            }
        }
        if !items.is_empty() {
            items.push(ksni::MenuItem::Separator);
        }
        let one_device = self.devices.len() == 1;
        for device in &self.devices {
            let mut profiles = Vec::with_capacity(device.profiles.len());
            for profile in &device.profiles {
                let profile_id = profile.id.clone();
                let model = device.model;
                profiles.push(
                    StandardItem {
                        label: profile.name.clone(),
                        activate: Box::new(move |this: &mut Self| {
                            this.send(TrayCmd::ApplyProfile(model, profile_id.clone()));
                        }),
                        ..Default::default()
                    }
                    .into(),
                );
            }
            // With one device the submenu is plain "Profiles"; with more,
            // each is named after its device.
            let label = if one_device {
                MENU_PROFILES.to_owned()
            } else {
                format!("{} {}", device.name, MENU_PROFILES.to_lowercase())
            };
            items.push(
                SubMenu {
                    label,
                    submenu: profiles,
                    ..Default::default()
                }
                .into(),
            );
        }
        if !items.is_empty() {
            items.push(ksni::MenuItem::Separator);
        }
        items.extend([
            ksni::MenuItem::from(StandardItem {
                label: MENU_OPEN.into(),
                activate: Box::new(|this: &mut Self| this.send(TrayCmd::Open)),
                ..Default::default()
            }),
            ksni::MenuItem::from(StandardItem {
                label: MENU_QUIT.into(),
                activate: Box::new(|this: &mut Self| this.send(TrayCmd::Quit)),
                ..Default::default()
            }),
        ]);
        items
    }
}

pub async fn spawn_tray(tray: OpenSynapseTray) -> Option<Handle<OpenSynapseTray>> {
    use ksni::TrayMethods;
    match tray.spawn().await {
        Ok(handle) => Some(handle),
        Err(err) => {
            crate::log::write(&format!("tray {err}"));
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use opensynapse_core::pack::SHIPPED_IDS;

    #[test]
    fn the_top_level_menu_is_three_entries_long() {
        let labels = tray_menu_labels("Default");
        assert_eq!(
            labels,
            vec![
                String::from(MENU_PROFILES),
                String::from(MENU_OPEN),
                String::from(MENU_QUIT),
            ],
            "profiles must not flood the top level"
        );
    }

    /// The rows the daemon hands the tray: every shipped profile in pack
    /// order, then the user's own, which is what `ListProfiles` returns.
    fn rows() -> Value {
        let mut rows: Vec<Value> = SHIPPED_IDS
            .iter()
            .map(|id| {
                let name = shipped_profile(id).expect("shipped profile").name;
                serde_json::json!({ "id": id, "name": name })
            })
            .collect();
        rows.push(serde_json::json!({ "id": "my-layout", "name": "My layout" }));
        serde_json::json!({ "profiles": rows })
    }

    #[test]
    fn the_submenu_lists_the_shipped_profiles_in_pack_order() {
        let profiles = profiles_from_rows(&rows());
        let labels = tray_profile_submenu_labels(&profiles);
        assert_eq!(labels.len(), SHIPPED_IDS.len() + 1);
        assert_eq!(labels[0], "Default");
        for (index, id) in SHIPPED_IDS.iter().enumerate() {
            let expected = shipped_profile(id).expect("shipped profile").name;
            assert_eq!(labels[index], expected, "row {index} out of order");
        }
    }

    /// What issue #4 asked for: a profile the user made shows up in the tray
    /// submenu, under the name they gave it.
    #[test]
    fn the_submenu_shows_the_users_own_profiles_too() {
        let profiles = profiles_from_rows(&rows());
        let labels = tray_profile_submenu_labels(&profiles);
        assert!(
            labels.contains(&String::from("My layout")),
            "a custom profile must be in the submenu: {labels:?}"
        );
        let custom = profiles.last().expect("a row");
        assert_eq!(custom.id, "my-layout", "the submenu applies it by id");
    }

    #[test]
    fn a_renamed_profile_shows_its_new_name() {
        let renamed = serde_json::json!({
            "profiles": [{ "id": "dota-2", "name": "Dota, my way" }]
        });
        let profiles = profiles_from_rows(&renamed);
        assert_eq!(tray_profile_submenu_labels(&profiles), vec!["Dota, my way"]);
        assert_eq!(
            active_profile_name(Some("dota-2"), &profiles),
            "Dota, my way"
        );
    }

    #[test]
    fn a_row_without_an_id_or_a_name_is_left_out() {
        let broken = serde_json::json!({
            "profiles": [{ "name": "no id" }, { "id": "no-name" }]
        });
        assert!(profiles_from_rows(&broken).is_empty());
        assert!(profiles_from_rows(&serde_json::json!({})).is_empty());
    }

    #[test]
    fn the_submenu_names_are_unique() {
        let mut labels = tray_profile_submenu_labels(&profiles_from_rows(&rows()));
        let total = labels.len();
        labels.sort();
        labels.dedup();
        assert_eq!(labels.len(), total, "two profiles must not share a name");
    }

    #[test]
    fn the_tooltip_follows_the_active_profile() {
        let profiles = profiles_from_rows(&rows());
        let name = active_profile_name(Some("dota-2"), &profiles);
        assert_eq!(name, "Dota 2");
        assert_eq!(tray_tooltip(&name), "OpenSynapse — Dota 2");
        assert_eq!(active_profile_name(Some("default"), &profiles), "Default");
        assert_eq!(active_profile_name(None, &profiles), "Default");
        assert_eq!(default_profile_name(), "Default");
        assert_eq!(
            active_profile_name(Some("gone"), &profiles),
            "gone",
            "an id with no row still names something"
        );
    }

    #[test]
    fn the_battery_line_says_charging_or_low() {
        let at = |percent, charging| Battery { percent, charging };
        assert_eq!(
            battery_label("Naga V3 Pro", at(74, false)),
            "Naga V3 Pro: 74%"
        );
        assert_eq!(
            battery_label("Naga V3 Pro", at(74, true)),
            "Naga V3 Pro: 74%, charging"
        );
        assert_eq!(
            battery_label("Pro Click V2", at(15, false)),
            "Pro Click V2: 15%, low"
        );
    }

    #[test]
    fn closed_tray_channel_is_not_quit() {
        assert!(!tray_cmd_requests_quit(None));
        assert!(tray_cmd_requests_quit(Some(TrayCmd::Quit)));
        assert!(!tray_cmd_requests_quit(Some(TrayCmd::Open)));
    }

    #[test]
    fn the_embedded_icon_decodes_to_the_declared_size() {
        let (width, height, rgba) = tray_icon_rgba().expect("the embedded PNG must decode");
        assert_eq!(width as i32, TRAY_ICON_SIZE);
        assert_eq!(height as i32, TRAY_ICON_SIZE);
        assert_eq!(
            rgba.len(),
            (TRAY_ICON_SIZE as usize) * (TRAY_ICON_SIZE as usize) * ICON_BYTES_PER_PIXEL
        );
    }

    #[test]
    fn the_tray_pixmap_is_one_icon_of_the_right_shape() {
        let icons = tray_icon_pixmap();
        assert_eq!(icons.len(), 1, "one icon, at one size");
        let icon = &icons[0];
        assert_eq!(icon.width, TRAY_ICON_SIZE);
        assert_eq!(icon.height, TRAY_ICON_SIZE);
        assert_eq!(
            icon.data.len(),
            (TRAY_ICON_SIZE as usize) * (TRAY_ICON_SIZE as usize) * ICON_BYTES_PER_PIXEL
        );
    }

    #[test]
    fn the_icon_is_not_blank() {
        let icons = tray_icon_pixmap();
        let data = &icons[0].data;
        let opaque = data
            .chunks_exact(ICON_BYTES_PER_PIXEL)
            .filter(|pixel| pixel[0] > 0)
            .count();
        assert!(
            opaque > data.len() / ICON_BYTES_PER_PIXEL / 4,
            "at least a quarter of the icon must be opaque, or it will look blank"
        );
        let mut colors: Vec<&[u8]> = data.chunks_exact(ICON_BYTES_PER_PIXEL).collect();
        colors.sort_unstable();
        colors.dedup();
        assert!(colors.len() > 1, "a one-colour icon is a blank icon");
    }

    #[test]
    fn the_pixmap_is_argb_not_rgba() {
        // The mark is a green square with a light N. Sample a pixel inside the
        // square but left of the N: alpha first, then green must dominate red.
        let icons = tray_icon_pixmap();
        let size = TRAY_ICON_SIZE as usize;
        let x = size / 8;
        let y = size / 2;
        let offset = (y * size + x) * ICON_BYTES_PER_PIXEL;
        let pixel = &icons[0].data[offset..offset + ICON_BYTES_PER_PIXEL];
        assert_eq!(pixel[0], u8::MAX, "byte 0 must be alpha");
        assert!(
            pixel[2] > pixel[1],
            "byte 2 must be green and byte 1 red for an accent-green mark"
        );
    }

    #[test]
    fn the_tray_still_offers_a_themed_name_as_well() {
        let (tx, _rx) = tokio::sync::mpsc::unbounded_channel();
        let tray = OpenSynapseTray::new(Vec::new(), tx);
        assert_eq!(tray.icon_name(), TRAY_ICON_NAME);
        assert_eq!(tray.icon_pixmap().len(), 1);
        assert_eq!(tray.tool_tip().icon_pixmap.len(), 1);
    }
}
