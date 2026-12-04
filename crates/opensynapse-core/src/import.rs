//! Brings profiles over from OpenTartarus and OpenNaga the first time
//! OpenSynapse runs, so nothing set up in either is lost. Both old config
//! folders are only read, never changed.
//!
//! - OpenTartarus profiles are OpenSynapse profiles already: they are copied
//!   as they are, and so is its state file (active profile, stick rotation).
//! - OpenNaga profiles are converted: its button names become the `naga_*`
//!   keys, its three lighting zones become zone lighting, and its DPI
//!   settings carry over. Its `default` becomes the user's copy of
//!   `naga-default`.

use crate::error::ErrorCode;
use crate::pack::is_shipped;
use crate::paths::Paths;
use crate::store::{list_user_profile_ids, write_active_id, write_profile};
use crate::types::{
    Action, DeviceModel, GameId, Lighting, LightingEffect, Performance, Profile, StickMode, Zone,
};
use serde_json::Value;
use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

const OPENTARTARUS_DIR: &str = "opentartarus";
const OPENNAGA_DIR: &str = "opennaga";
const NAGA_DEFAULT_ID: &str = "naga-default";
const OPENNAGA_DEFAULT_ID: &str = "default";
const NAGA_ID_PREFIX: &str = "naga-";

/// What an import did, for the log.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct ImportReport {
    pub copied: Vec<String>,
    pub converted: Vec<String>,
    /// Profiles or bindings left behind, with why.
    pub skipped: Vec<String>,
}

/// Imports from the old apps if OpenSynapse has no config folder yet.
/// `config_root` is the folder that holds every app's config (`~/.config`).
/// Returns `None` when there was nothing to do.
pub fn import_on_first_run(paths: &Paths, config_root: &Path) -> Option<ImportReport> {
    if paths.config_dir.exists() {
        return None;
    }
    let tartarus = config_root.join(OPENTARTARUS_DIR);
    let naga = config_root.join(OPENNAGA_DIR);
    if !tartarus.exists() && !naga.exists() {
        return None;
    }
    let mut report = ImportReport::default();
    if fs::create_dir_all(&paths.profiles_dir).is_err() {
        report
            .skipped
            .push(String::from("could not create the profiles folder"));
        return Some(report);
    }
    import_opentartarus(paths, &tartarus, &mut report);
    import_opennaga(paths, &naga, &mut report);
    Some(report)
}

fn json_files(dir: &Path) -> Vec<std::path::PathBuf> {
    let mut files: Vec<_> = fs::read_dir(dir)
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "json"))
        .collect();
    files.sort();
    files
}

fn import_opentartarus(paths: &Paths, dir: &Path, report: &mut ImportReport) {
    for file in json_files(&dir.join("profiles")) {
        let Some(name) = file.file_name() else {
            continue;
        };
        match fs::copy(&file, paths.profiles_dir.join(name)) {
            Ok(_) => report.copied.push(name.to_string_lossy().into_owned()),
            Err(err) => report.skipped.push(format!("{}: {err}", file.display())),
        }
    }
    let state = dir.join("state.json");
    if state.exists() {
        if let Err(err) = fs::copy(&state, &paths.state_file) {
            report.skipped.push(format!("{}: {err}", state.display()));
        }
    }
}

fn import_opennaga(paths: &Paths, dir: &Path, report: &mut ImportReport) {
    let mut taken = list_user_profile_ids(paths).unwrap_or_default();
    let mut renamed: BTreeMap<String, String> = BTreeMap::new();
    for file in json_files(&dir.join("profiles")) {
        let parsed = fs::read(&file)
            .ok()
            .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok());
        let Some(raw) = parsed else {
            report
                .skipped
                .push(format!("{}: not readable", file.display()));
            continue;
        };
        match convert_opennaga_profile(&raw, &taken, &mut report.skipped) {
            Ok(profile) => {
                let old_id = raw.get("id").and_then(Value::as_str).unwrap_or_default();
                if let Err(code) = write_profile(paths, &profile) {
                    report
                        .skipped
                        .push(format!("{}: {}", profile.id, code.user_message()));
                    continue;
                }
                renamed.insert(old_id.to_owned(), profile.id.clone());
                taken.push(profile.id.clone());
                report.converted.push(profile.id);
            }
            Err(code) => {
                report
                    .skipped
                    .push(format!("{}: {}", file.display(), code.user_message()))
            }
        }
    }
    // OpenNaga's live profile, or its first, which is what it fell back to.
    let active = fs::read(dir.join("state.json"))
        .ok()
        .and_then(|bytes| serde_json::from_slice::<Value>(&bytes).ok())
        .and_then(|state| state.get("active")?.as_str().map(str::to_owned))
        .unwrap_or_else(|| OPENNAGA_DEFAULT_ID.to_owned());
    if let Some(id) = renamed.get(&active) {
        let _ = write_active_id(paths, DeviceModel::NagaLeftHanded, id);
    }
}

/// The OpenSynapse key for an OpenNaga button name.
fn naga_key(button: &str) -> Option<String> {
    if let Some(number) = button.strip_prefix("grid") {
        let number: u8 = number.parse().ok()?;
        return (1..=12)
            .contains(&number)
            .then(|| format!("naga_grid_{number:02}"));
    }
    match button {
        "tilt_left" | "tilt_right" | "top_front" | "top_back" | "bottom" => {
            Some(format!("naga_{button}"))
        }
        _ => None,
    }
}

fn zone_lighting(raw: &Value) -> Option<Lighting> {
    let effect = match raw.get("effect")?.as_str()? {
        "off" => LightingEffect::None,
        other => serde_json::from_value(Value::String(other.to_owned())).ok()?,
    };
    let color = raw
        .get("color")
        .and_then(|color| serde_json::from_value::<[u8; 3]>(color.clone()).ok());
    let brightness = raw
        .get("brightness")
        .and_then(Value::as_u64)
        .map_or(100, |value| value.min(100) as u8);
    Some(Lighting {
        effect,
        brightness,
        color,
    })
}

/// Turns one OpenNaga profile into an OpenSynapse profile for the Naga
/// Left-Handed. `taken` are the ids already in use; a clashing id gets a
/// `naga-` prefix. Bindings that cannot carry over are left out and named
/// in `skipped`.
pub fn convert_opennaga_profile(
    raw: &Value,
    taken: &[String],
    skipped: &mut Vec<String>,
) -> Result<Profile, ErrorCode> {
    let old_id = raw
        .get("id")
        .and_then(Value::as_str)
        .ok_or(ErrorCode::InvalidProfile)?;
    let name = raw
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or(old_id)
        .to_owned();
    let is_default = old_id == OPENNAGA_DEFAULT_ID;
    let id = if is_default {
        NAGA_DEFAULT_ID.to_owned()
    } else if is_shipped(old_id) || taken.iter().any(|id| id == old_id) {
        let mut candidate = format!("{NAGA_ID_PREFIX}{old_id}");
        let mut n = 2;
        while is_shipped(&candidate) || taken.contains(&candidate) {
            candidate = format!("{NAGA_ID_PREFIX}{old_id}-{n}");
            n += 1;
        }
        candidate
    } else {
        old_id.to_owned()
    };

    let mut bindings = BTreeMap::new();
    if let Some(map) = raw.get("bindings").and_then(Value::as_object) {
        for (button, action) in map {
            let Some(key) = naga_key(button) else {
                skipped.push(format!("{old_id}: unknown button {button}"));
                continue;
            };
            if action.get("type").and_then(Value::as_str) == Some("disabled") {
                skipped.push(format!(
                    "{old_id}: {button} was disabled; it now sends its own key"
                ));
                continue;
            }
            match serde_json::from_value::<Action>(action.clone()) {
                Ok(action) => {
                    bindings.insert(key, action);
                }
                Err(_) => skipped.push(format!("{old_id}: {button} has an action it cannot read")),
            }
        }
    }

    let mut zones = BTreeMap::new();
    if let Some(lighting) = raw.get("lighting") {
        for (zone, field) in [
            (Zone::Logo, "logo"),
            (Zone::Scroll, "scroll"),
            (Zone::Grid, "grid"),
        ] {
            if let Some(converted) = lighting.get(field).and_then(zone_lighting) {
                zones.insert(zone, converted);
            }
        }
    }
    let lighting = zones.get(&Zone::Logo).cloned().unwrap_or(Lighting {
        effect: LightingEffect::Spectrum,
        brightness: 100,
        color: None,
    });
    let performance = raw
        .get("performance")
        .and_then(|value| serde_json::from_value::<Performance>(value.clone()).ok());

    // Built through JSON so the bindings are keyed the way a saved profile
    // is, and any key name this build does not know is caught the same way.
    let profile = serde_json::json!({
        "id": id,
        "name": name,
        "game": if is_default { GameId::Default } else { GameId::Custom },
        "device_models": [DeviceModel::NagaLeftHanded],
        "bindings": bindings,
        "stick_mode": StickMode::default(),
        "lighting": lighting,
        "performance": performance,
        "zones": zones,
    });
    let profile: Profile =
        serde_json::from_value(profile).map_err(|_| ErrorCode::InvalidProfile)?;
    profile.validate()?;
    Ok(profile)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::store::{read_active_id, read_user_profile};
    use crate::types::{KeyId, MouseTarget, ScrollDir};
    use std::time::{SystemTime, UNIX_EPOCH};

    /// The shape OpenNaga 0.1.0 saved, from a real profile.
    fn opennaga_default() -> Value {
        serde_json::json!({
            "id": "default",
            "name": "Default",
            "bindings": {
                "tilt_left": { "type": "mouse", "scroll": "left" },
                "tilt_right": { "type": "mouse", "scroll": "right" },
                "top_front": { "type": "dpi_up" },
                "top_back": { "type": "dpi_down" },
                "grid3": { "type": "key", "key": "f13", "modifiers": ["ctrl"] },
                "bottom": { "type": "disabled" }
            },
            "performance": { "dpi_stages": [800, 1800, 3200], "active_stage": 1, "poll_hz": 1000 },
            "lighting": {
                "logo": { "effect": "static", "color": [255, 0, 0], "brightness": 75 },
                "scroll": { "effect": "spectrum", "color": [0, 255, 0], "brightness": 75 },
                "grid": { "effect": "off", "color": [0, 255, 0], "brightness": 75 }
            }
        })
    }

    #[test]
    fn an_opennaga_profile_converts_with_its_buttons_zones_and_dpi() {
        let mut skipped = Vec::new();
        let p = convert_opennaga_profile(&opennaga_default(), &[], &mut skipped).unwrap();
        assert_eq!(p.id, "naga-default");
        assert_eq!(p.device_models, vec![DeviceModel::NagaLeftHanded]);
        assert_eq!(
            p.bindings[&KeyId::NagaTiltLeft],
            Action::Mouse {
                target: MouseTarget::Scroll {
                    scroll: ScrollDir::Left
                }
            }
        );
        assert_eq!(p.bindings[&KeyId::NagaTopFront], Action::DpiUp);
        assert!(matches!(
            p.bindings[&KeyId::NagaGrid03],
            Action::Key {
                key: crate::types::KeyToken::F13,
                ..
            }
        ));
        assert!(!p.bindings.contains_key(&KeyId::NagaBottom));
        assert_eq!(skipped.len(), 1, "{skipped:?}");
        assert_eq!(p.zone_lighting(Zone::Logo).color, Some([255, 0, 0]));
        assert_eq!(p.zone_lighting(Zone::Grid).effect, LightingEffect::None);
        assert_eq!(p.performance.unwrap().dpi_stages, vec![800, 1800, 3200]);
    }

    #[test]
    fn a_clashing_id_gets_the_naga_prefix() {
        let mut raw = opennaga_default();
        raw["id"] = Value::from("wow");
        let mut skipped = Vec::new();
        let taken = vec![String::from("wow")];
        let p = convert_opennaga_profile(&raw, &taken, &mut skipped).unwrap();
        assert_eq!(p.id, "naga-wow");
        assert_eq!(p.game, GameId::Custom);
        raw["id"] = Value::from("dota-2");
        let p = convert_opennaga_profile(&raw, &[], &mut skipped).unwrap();
        assert_eq!(p.id, "naga-dota-2", "a shipped id is taken too");
    }

    #[test]
    fn the_first_run_brings_both_apps_over_once() {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("opensynapse-import-{n}"));
        let config = root.join("cfg");
        fs::create_dir_all(config.join("opentartarus/profiles")).unwrap();
        fs::create_dir_all(config.join("opennaga/profiles")).unwrap();
        fs::write(
            config.join("opentartarus/profiles/dota-2.json"),
            crate::pack::shipped_json("dota-2").unwrap(),
        )
        .unwrap();
        fs::write(
            config.join("opentartarus/state.json"),
            r#"{"active_profile_id":"dota-2","stick_rotation_deg":-90}"#,
        )
        .unwrap();
        fs::write(
            config.join("opennaga/profiles/default.json"),
            opennaga_default().to_string(),
        )
        .unwrap();
        let paths = Paths::from_dirs(config.clone(), root.join("run"), root.join("state"));

        let report = import_on_first_run(&paths, &config).unwrap();
        assert_eq!(report.copied, vec!["dota-2.json"]);
        assert_eq!(report.converted, vec!["naga-default"]);
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2Pro)
                .unwrap()
                .as_deref(),
            Some("dota-2")
        );
        assert_eq!(
            read_active_id(&paths, DeviceModel::NagaLeftHanded)
                .unwrap()
                .as_deref(),
            Some("naga-default")
        );
        assert_eq!(crate::store::read_stick_rotation(&paths), -90);
        let naga = read_user_profile(&paths, "naga-default").unwrap();
        assert!(
            naga.shipped_revision.is_none(),
            "an import counts as edited"
        );
        assert!(import_on_first_run(&paths, &config).is_none(), "only once");
    }
}
