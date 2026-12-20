//! Profile files the user exports and imports, one device at a time.
//!
//! A file holds one profile for one device model. Exporting narrows the
//! profile to that model: its layout for the model becomes the only layout,
//! and keys, zones and settings the model lacks are dropped. Importing takes
//! a file only on the model it names, so a profile can never be applied to a
//! device it was not made for.

use crate::error::ErrorCode;
use crate::types::{DeviceModel, GameId, Profile};
use serde::{Deserialize, Serialize};

/// Marks a file as a Venomap profile, so another app's JSON is refused.
pub const FORMAT: &str = "venomap-profile";
/// The newest file layout this build reads and the one it writes.
pub const VERSION: u32 = 1;
/// What an exported file is named with, after the profile's id.
pub const FILE_SUFFIX: &str = ".venomap.json";

#[derive(Serialize, Deserialize)]
struct ProfileFile {
    format: String,
    version: u32,
    /// The model the profile was exported from and the only one it fits.
    device: DeviceModel,
    profile: Profile,
}

/// Why a file cannot be imported on a device.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ImportError {
    /// Not a Venomap profile file, or a damaged one.
    NotAProfile,
    /// Written by a newer Venomap.
    TooNew,
    /// Made for another device model.
    WrongDevice(DeviceModel),
    /// A profile file for this device whose content does not hold up.
    Invalid(ErrorCode),
}

impl ImportError {
    pub fn message(&self) -> String {
        match self {
            Self::NotAProfile => String::from("That file isn’t a Venomap profile."),
            Self::TooNew => {
                String::from("That profile is from a newer Venomap. Update to import it.")
            }
            Self::WrongDevice(model) => {
                format!("That profile is for the {}.", model.spec().name)
            }
            Self::Invalid(_) => String::from("That profile file is damaged."),
        }
    }

    /// The code the daemon answers with.
    pub fn code(&self) -> ErrorCode {
        match self {
            Self::WrongDevice(_) => ErrorCode::WrongDevice,
            Self::Invalid(code) => *code,
            Self::NotAProfile | Self::TooNew => ErrorCode::InvalidProfile,
        }
    }
}

/// The file text for `profile` as used on `device`.
pub fn export_profile(profile: &Profile, device: DeviceModel) -> Result<String, ErrorCode> {
    if !profile.device_models.contains(&device) {
        return Err(ErrorCode::WrongDevice);
    }
    let caps = device.spec().caps;
    let mut out = profile.clone();
    out.bindings = profile
        .layout(Some(device))
        .iter()
        .filter(|(key, _)| device.has_key(**key))
        .map(|(key, action)| (*key, action.clone()))
        .collect();
    out.model_bindings.clear();
    out.device_models = vec![device];
    out.shipped_revision = None;
    out.zones.retain(|zone, _| caps.zones.contains(zone));
    if !caps.stick {
        out.stick_mode = Default::default();
    }
    if caps.dpi_max.is_none() {
        out.performance = None;
    }
    let file = ProfileFile {
        format: FORMAT.to_owned(),
        version: VERSION,
        device,
        profile: out,
    };
    serde_json::to_string_pretty(&file).map_err(|_| ErrorCode::Io)
}

/// The profile in `text`, if it is a file for `device`. The profile keeps
/// the id and name it was exported with; the importer gives it its own.
pub fn parse_import(text: &str, device: DeviceModel) -> Result<Profile, ImportError> {
    let value: serde_json::Value =
        serde_json::from_str(text).map_err(|_| ImportError::NotAProfile)?;
    if value.get("format").and_then(serde_json::Value::as_str) != Some(FORMAT) {
        return Err(ImportError::NotAProfile);
    }
    let version = value
        .get("version")
        .and_then(serde_json::Value::as_u64)
        .ok_or(ImportError::NotAProfile)?;
    if version > u64::from(VERSION) {
        return Err(ImportError::TooNew);
    }
    // The device is read before the profile, so a file for a model this
    // build knows is refused as that model's even if the rest is off.
    let named: DeviceModel = value
        .get("device")
        .cloned()
        .and_then(|device| serde_json::from_value(device).ok())
        .ok_or(ImportError::NotAProfile)?;
    if named != device {
        return Err(ImportError::WrongDevice(named));
    }
    let file: ProfileFile = serde_json::from_value(value).map_err(|_| ImportError::NotAProfile)?;
    let profile = file.profile;
    if profile.device_models != [device] || !profile.model_bindings.is_empty() {
        return Err(ImportError::Invalid(ErrorCode::InvalidProfile));
    }
    fits(&profile, device).map_err(ImportError::Invalid)?;
    profile.validate().map_err(ImportError::Invalid)?;
    Ok(profile)
}

/// Whether everything the profile sets is something `device` has.
fn fits(profile: &Profile, device: DeviceModel) -> Result<(), ErrorCode> {
    let caps = device.spec().caps;
    if profile.bindings.keys().any(|key| !device.has_key(*key)) {
        return Err(ErrorCode::UnknownKey);
    }
    if profile.zones.keys().any(|zone| !caps.zones.contains(zone)) {
        return Err(ErrorCode::InvalidProfile);
    }
    if !caps.stick && profile.stick_mode != Default::default() {
        return Err(ErrorCode::InvalidProfile);
    }
    if let Some(performance) = &profile.performance {
        let Some(max) = caps.dpi_max else {
            return Err(ErrorCode::InvalidProfile);
        };
        if performance.dpi_stages.iter().any(|dpi| *dpi > max) {
            return Err(ErrorCode::InvalidProfile);
        }
        if !caps.poll_rates.is_empty() && !caps.poll_rates.contains(&performance.poll_hz) {
            return Err(ErrorCode::InvalidProfile);
        }
    }
    Ok(())
}

/// `profile` made into a new profile of the user's own, with `id` and
/// `name`.
pub fn into_imported(mut profile: Profile, id: String, name: &str) -> Profile {
    profile.id = id;
    profile.name = name.trim().to_owned();
    profile.game = GameId::Custom;
    profile.shipped_revision = None;
    profile
}

/// A file name for exporting `profile`.
pub fn file_name(profile_id: &str) -> String {
    format!("{profile_id}{FILE_SUFFIX}")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pack::{all_shipped_ids, shipped_profile};

    #[test]
    fn every_shipped_profile_round_trips_on_each_of_its_devices() {
        for id in all_shipped_ids() {
            let profile = shipped_profile(id).unwrap();
            for device in &profile.device_models {
                let text = export_profile(&profile, *device).unwrap();
                let back = parse_import(&text, *device)
                    .unwrap_or_else(|err| panic!("{id} on {device:?}: {err:?}"));
                assert_eq!(back.device_models, vec![*device]);
                assert_eq!(
                    &back.bindings,
                    profile.layout(Some(*device)),
                    "{id} {device:?}"
                );
            }
        }
    }

    #[test]
    fn a_file_for_one_device_is_refused_on_every_other() {
        for id in all_shipped_ids() {
            let profile = shipped_profile(id).unwrap();
            let device = profile.device_models[0];
            let text = export_profile(&profile, device).unwrap();
            for other in DeviceModel::ALL.iter().filter(|m| **m != device) {
                assert_eq!(
                    parse_import(&text, *other).unwrap_err(),
                    ImportError::WrongDevice(device),
                    "{id}"
                );
            }
        }
    }

    #[test]
    fn a_file_whose_profile_claims_more_devices_is_refused() {
        let profile = shipped_profile("default").unwrap();
        let text = export_profile(&profile, DeviceModel::V2).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["profile"]["device_models"] = serde_json::json!(["v2", "naga-v3-pro"]);
        assert!(matches!(
            parse_import(&value.to_string(), DeviceModel::V2),
            Err(ImportError::Invalid(_))
        ));
    }

    #[test]
    fn keys_the_device_lacks_are_refused() {
        let profile = shipped_profile("default").unwrap();
        let text = export_profile(&profile, DeviceModel::V2).unwrap();
        let mut value: serde_json::Value = serde_json::from_str(&text).unwrap();
        value["profile"]["bindings"]["naga_tilt_left"] = serde_json::json!({ "type": "dpi_up" });
        let err = parse_import(&value.to_string(), DeviceModel::V2).unwrap_err();
        assert!(matches!(err, ImportError::Invalid(_)), "{err:?}");
    }

    #[test]
    fn other_files_are_not_profiles() {
        let v2 = DeviceModel::V2;
        assert_eq!(parse_import("not json", v2), Err(ImportError::NotAProfile));
        assert_eq!(parse_import("{}", v2), Err(ImportError::NotAProfile));
        let bare = serde_json::to_string(&shipped_profile("default").unwrap()).unwrap();
        assert_eq!(parse_import(&bare, v2), Err(ImportError::NotAProfile));
        let newer = format!(r#"{{"format":"{FORMAT}","version":99,"device":"v2","profile":{{}}}}"#);
        assert_eq!(parse_import(&newer, v2), Err(ImportError::TooNew));
    }

    #[test]
    fn exporting_for_a_device_the_profile_is_not_for_is_refused() {
        let profile = shipped_profile("default").unwrap();
        assert_eq!(
            export_profile(&profile, DeviceModel::NagaV3Pro),
            Err(ErrorCode::WrongDevice)
        );
    }
}
