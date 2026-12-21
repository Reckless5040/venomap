use crate::error::ErrorCode;
use crate::paths::Paths;
use crate::types::{DeviceModel, Profile, SidePlate};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, PoisonError};

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize, Default)]
pub struct AppStateFile {
    /// The live profile before Venomap knew more than one device. Read
    /// as the Tartarus keypads' active profile when they have none of their
    /// own in `active_by_model`.
    #[serde(default)]
    pub active_profile_id: String,
    /// The live profile of each device model.
    #[serde(default)]
    pub active_by_model: BTreeMap<DeviceModel, String>,
    /// How far the thumbstick's directions are turned, in degrees. One
    /// setting for every profile, because it follows the player's hand.
    #[serde(default)]
    pub stick_rotation_deg: i32,
    /// The side plate last seen on each mouse that takes one. The mouse
    /// only says which plate it has when one is swapped, so this is what a
    /// fresh start goes by.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub side_plates: BTreeMap<DeviceModel, SidePlate>,
    /// Whether OpenRazer should copy lighting set on one device to all of
    /// them, as last set in Venomap. Put back each time Venomap or
    /// OpenRazer starts, so another app cannot change it for good. `None`
    /// until the user sets it: OpenRazer's own setting is then left alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lighting_sync: Option<bool>,
}

/// Profiles live as `<id>.json`. One constant, used to write the path and to
/// recognise a file when listing the directory, so the two cannot disagree.
const PROFILE_FILE_EXTENSION: &str = "json";

fn profile_path(paths: &Paths, id: &str) -> PathBuf {
    paths
        .profiles_dir
        .join(format!("{id}.{PROFILE_FILE_EXTENSION}"))
}

fn ensure_profile_dirs(paths: &Paths) -> Result<(), ErrorCode> {
    fs::create_dir_all(&paths.profiles_dir).map_err(|_| ErrorCode::Io)?;
    if let Some(parent) = paths.state_file.parent() {
        fs::create_dir_all(parent).map_err(|_| ErrorCode::Io)?;
    }
    Ok(())
}

/// Puts `bytes` at `path` in one step, so a reader finds the old file or the
/// new one and never a part of it. A linked file stays linked.
fn replace_file(path: &Path, bytes: &[u8]) -> Result<(), ErrorCode> {
    static NEXT: AtomicU64 = AtomicU64::new(0);
    let target = fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut temp = target.clone().into_os_string();
    temp.push(format!(
        ".{}-{}.tmp",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    let written = fs::write(&temp, bytes).and_then(|()| fs::rename(&temp, &target));
    if written.is_err() {
        let _ = fs::remove_file(&temp);
    }
    written.map_err(|_| ErrorCode::Io)
}

fn parse_profile(bytes: &[u8]) -> Result<Profile, ErrorCode> {
    serde_json::from_slice(bytes).map_err(|_| ErrorCode::InvalidProfile)
}

pub fn write_profile(paths: &Paths, profile: &Profile) -> Result<(), ErrorCode> {
    ensure_profile_dirs(paths)?;
    let path = profile_path(paths, &profile.id);
    let json = serde_json::to_vec_pretty(profile).map_err(|_| ErrorCode::InvalidProfile)?;
    replace_file(&path, &json)
}

pub fn read_user_profile(paths: &Paths, id: &str) -> Result<Profile, ErrorCode> {
    let path = profile_path(paths, id);
    let bytes = fs::read(path).map_err(|_| ErrorCode::Io)?;
    let mut profile = parse_profile(&bytes)?;
    if let Some(shipped) = crate::pack::shipped_json(id) {
        add_new_models(&mut profile, &parse_profile(shipped.as_bytes())?);
    }
    Ok(profile)
}

/// Gives a user's copy of a shipped profile the devices the shipped one has
/// gained since, with their layouts. A copy the user has edited is never
/// replaced, so without this it would not show up on a newer device. What
/// the copy already has stays as it is.
fn add_new_models(copy: &mut Profile, shipped: &Profile) {
    for model in &shipped.device_models {
        if copy.device_models.contains(model) {
            continue;
        }
        copy.device_models.push(*model);
        if let Some(layout) = shipped.model_bindings.get(model) {
            copy.model_bindings
                .entry(*model)
                .or_insert_with(|| layout.clone());
        }
    }
}

/// FNV-1a, 64 bit. This marks which revision of a shipped profile a user's
/// copy was made from. It only has to change when the shipped bytes change
/// and be identical on every machine and every Rust release, which is why it
/// is written out here rather than taken from `DefaultHasher`: that one is
/// explicitly not stable across releases, so a stored value would rot.
const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

pub fn content_revision(bytes: &[u8]) -> String {
    let mut hash = FNV_OFFSET_BASIS;
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    format!("{hash:016x}")
}

/// Writes the shipped content as the user's copy and marks it as untouched,
/// so a later pack update can recognise it and replace it. The file is named
/// by `id`, the profile the caller asked for, which is what every other
/// function here uses to find it again.
fn write_shipped_copy(
    paths: &Paths,
    shipped_json: &str,
    id: &str,
    revision: &str,
) -> Result<Profile, ErrorCode> {
    let mut profile = parse_profile(shipped_json.as_bytes())?;
    profile.shipped_revision = Some(revision.to_owned());
    ensure_profile_dirs(paths)?;
    let json = serde_json::to_vec_pretty(&profile).map_err(|_| ErrorCode::InvalidProfile)?;
    replace_file(&profile_path(paths, id), &json)?;
    Ok(profile)
}

/// The editable copy of a shipped profile, created on first use.
///
/// A copy the user has never changed is replaced whenever the pack ships
/// different content, so an improved layout reaches players instead of
/// sitting behind a copy made months ago. A copy the user has edited carries
/// no revision mark and is always kept: their work is never overwritten
/// without them asking, which is what `revert_to_shipped` is for.
pub fn copy_on_apply(paths: &Paths, shipped_json: &str, id: &str) -> Result<Profile, ErrorCode> {
    ensure_profile_dirs(paths)?;
    let revision = content_revision(shipped_json.as_bytes());
    if profile_path(paths, id).exists() {
        let existing = read_user_profile(paths, id)?;
        let is_untouched_and_current =
            existing.shipped_revision.as_deref() == Some(revision.as_str());
        let is_edited = existing.shipped_revision.is_none();
        if is_untouched_and_current || is_edited {
            return Ok(existing);
        }
    }
    write_shipped_copy(paths, shipped_json, id, &revision)
}

/// Every profile id that has a file in the user's profiles directory, in
/// filename order. A missing directory is an empty list, not an error: a
/// fresh install has no user profiles yet.
pub fn list_user_profile_ids(paths: &Paths) -> Result<Vec<String>, ErrorCode> {
    let entries = match fs::read_dir(&paths.profiles_dir) {
        Ok(entries) => entries,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(_) => return Err(ErrorCode::Io),
    };
    let mut ids = Vec::new();
    for entry in entries {
        let path = entry.map_err(|_| ErrorCode::Io)?.path();
        let is_json = path
            .extension()
            .and_then(|ext| ext.to_str())
            .map(|ext| ext == PROFILE_FILE_EXTENSION)
            .unwrap_or(false);
        if !is_json {
            continue;
        }
        if let Some(stem) = path.file_stem().and_then(|stem| stem.to_str()) {
            ids.push(stem.to_owned());
        }
    }
    ids.sort();
    Ok(ids)
}

/// Removes a user profile's file. Deleting one that is not there is not an
/// error: the end state the caller wanted is the state it is in.
pub fn delete_user_profile(paths: &Paths, id: &str) -> Result<(), ErrorCode> {
    match fs::remove_file(profile_path(paths, id)) {
        Ok(()) => Ok(()),
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(_) => Err(ErrorCode::Io),
    }
}

/// Throws away the user's edits and puts the shipped content back. The copy
/// is marked untouched again, so it follows later pack updates.
pub fn revert_to_shipped(
    paths: &Paths,
    shipped_json: &str,
    id: &str,
) -> Result<Profile, ErrorCode> {
    let revision = content_revision(shipped_json.as_bytes());
    write_shipped_copy(paths, shipped_json, id, &revision)
}

/// What a state file that cannot be read is renamed to.
const BAD_STATE_EXTENSION: &str = "json.bad";

fn read_state(paths: &Paths) -> Result<AppStateFile, ErrorCode> {
    let bytes = match fs::read(&paths.state_file) {
        Ok(bytes) => bytes,
        Err(err) if err.kind() == std::io::ErrorKind::NotFound => {
            return Ok(AppStateFile::default())
        }
        Err(_) => return Err(ErrorCode::Io),
    };
    serde_json::from_slice(&bytes).map_err(|_| ErrorCode::InvalidProfile)
}

/// Changes the state file. Every device shares it, so the whole read, change
/// and write happens under one lock, or one device's change would undo
/// another's. A file that cannot be reached is an error. One that can be read
/// but makes no sense is set aside, so it neither blocks every later change
/// nor is lost.
fn update_state(paths: &Paths, change: impl FnOnce(&mut AppStateFile)) -> Result<(), ErrorCode> {
    static STATE_FILE: Mutex<()> = Mutex::new(());
    let _held = STATE_FILE.lock().unwrap_or_else(PoisonError::into_inner);
    let before = match read_state(paths) {
        Err(ErrorCode::InvalidProfile) => {
            let aside = paths.state_file.with_extension(BAD_STATE_EXTENSION);
            fs::rename(&paths.state_file, aside).map_err(|_| ErrorCode::Io)?;
            AppStateFile::default()
        }
        read => read?,
    };
    let mut state = before.clone();
    change(&mut state);
    if state == before {
        return Ok(());
    }
    ensure_profile_dirs(paths)?;
    let json = serde_json::to_vec(&state).map_err(|_| ErrorCode::InvalidProfile)?;
    replace_file(&paths.state_file, &json)
}

pub fn write_active_id(paths: &Paths, model: DeviceModel, id: &str) -> Result<(), ErrorCode> {
    update_state(paths, |state| {
        state.active_by_model.insert(model, id.to_owned());
    })
}

pub fn read_active_id(paths: &Paths, model: DeviceModel) -> Result<Option<String>, ErrorCode> {
    let state = read_state(paths)?;
    let id = match state.active_by_model.get(&model) {
        Some(id) => id.clone(),
        None if model.spec().family == crate::devices::Family::Tartarus => state.active_profile_id,
        None => String::new(),
    };
    Ok(Some(id).filter(|id| !id.is_empty()))
}

pub fn write_stick_rotation(paths: &Paths, degrees: i32) -> Result<(), ErrorCode> {
    update_state(paths, |state| {
        state.stick_rotation_deg = degrees;
    })
}

/// The side plate last seen on `model`, if any.
pub fn read_side_plate(paths: &Paths, model: DeviceModel) -> Option<SidePlate> {
    read_state(paths)
        .ok()
        .and_then(|state| state.side_plates.get(&model).copied())
}

pub fn write_side_plate(
    paths: &Paths,
    model: DeviceModel,
    plate: SidePlate,
) -> Result<(), ErrorCode> {
    update_state(paths, |state| {
        state.side_plates.insert(model, plate);
    })
}

/// The lighting sync the user last chose, if they ever did.
pub fn read_lighting_sync(paths: &Paths) -> Option<bool> {
    read_state(paths).ok().and_then(|state| state.lighting_sync)
}

pub fn write_lighting_sync(paths: &Paths, on: bool) -> Result<(), ErrorCode> {
    update_state(paths, |state| {
        state.lighting_sync = Some(on);
    })
}

/// The saved stick rotation, or none if the file is missing or unreadable.
pub fn read_stick_rotation(paths: &Paths) -> i32 {
    read_state(paths)
        .map(|state| state.stick_rotation_deg)
        .ok()
        .filter(|deg| crate::validate::valid_stick_rotation(*deg))
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::paths::Paths;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn tmp_paths() -> Paths {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("venomap-store-{n}"));
        fs::create_dir_all(&root).unwrap();
        Paths::from_dirs(root.join("cfg"), root.join("run"), root.join("state"))
    }

    #[test]
    fn an_edited_copy_gains_new_models_and_keeps_its_own_bindings() {
        let paths = tmp_paths();
        let shipped = crate::pack::shipped_profile("world-of-warcraft").unwrap();
        // An edited copy saved before the Orbweaver was supported.
        let mut old = shipped.clone();
        old.device_models = DeviceModel::TARTARUS.to_vec();
        old.model_bindings.remove(&DeviceModel::Orbweaver);
        old.bindings.remove(&crate::types::KeyId::Kp01);
        old.shipped_revision = None;
        write_profile(&paths, &old).unwrap();

        let raw = crate::pack::shipped_json("world-of-warcraft").unwrap();
        let copy = copy_on_apply(&paths, raw, "world-of-warcraft").unwrap();
        assert_eq!(copy.device_models, DeviceModel::KEYPADS.to_vec());
        assert_eq!(copy.bindings, old.bindings);
        assert_eq!(copy.shipped_revision, None);
        for model in [DeviceModel::Orbweaver, DeviceModel::OrbweaverChroma] {
            assert_eq!(
                copy.bindings_for_model(model),
                shipped.bindings_for_model(model)
            );
        }

        // Once it has a layout of its own, the user's edits to it stay.
        let mut edited = copy;
        edited
            .layout_mut(Some(DeviceModel::OrbweaverChroma))
            .remove(&crate::types::KeyId::Kp24);
        write_profile(&paths, &edited).unwrap();
        assert_eq!(
            read_user_profile(&paths, "world-of-warcraft").unwrap(),
            edited
        );
    }

    #[test]
    fn each_model_keeps_its_own_active_profile() {
        let paths = tmp_paths();
        write_active_id(&paths, DeviceModel::V2, "deadlock").unwrap();
        write_active_id(&paths, DeviceModel::V2Pro, "minecraft").unwrap();
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap().as_deref(),
            Some("deadlock")
        );
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2Pro)
                .unwrap()
                .as_deref(),
            Some("minecraft")
        );
        assert_eq!(read_active_id(&paths, DeviceModel::Pro).unwrap(), None);
    }

    #[test]
    fn an_opentartarus_state_file_still_names_the_tartarus_profile() {
        let paths = tmp_paths();
        fs::create_dir_all(paths.state_file.parent().unwrap()).unwrap();
        fs::write(
            &paths.state_file,
            r#"{"active_profile_id":"dota-2","stick_rotation_deg":15}"#,
        )
        .unwrap();
        for model in DeviceModel::TARTARUS {
            assert_eq!(
                read_active_id(&paths, model).unwrap().as_deref(),
                Some("dota-2")
            );
        }
        assert_eq!(read_stick_rotation(&paths), 15);
    }

    #[test]
    fn the_stick_rotation_and_the_active_profile_share_the_state_file() {
        let paths = tmp_paths();
        assert_eq!(read_stick_rotation(&paths), 0, "nothing saved yet");
        assert_eq!(read_active_id(&paths, DeviceModel::V2).unwrap(), None);
        write_stick_rotation(&paths, 45).unwrap();
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap(),
            None,
            "a rotation alone is no profile"
        );
        write_active_id(&paths, DeviceModel::V2, "deadlock").unwrap();
        assert_eq!(
            read_stick_rotation(&paths),
            45,
            "kept when the profile changes"
        );
        write_stick_rotation(&paths, -90).unwrap();
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap().as_deref(),
            Some("deadlock")
        );
        assert_eq!(read_stick_rotation(&paths), -90);
        // A file from before the setting existed still reads.
        fs::write(&paths.state_file, r#"{"active_profile_id":"dota-2"}"#).unwrap();
        assert_eq!(read_stick_rotation(&paths), 0);
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap().as_deref(),
            Some("dota-2")
        );
        // A hand-edited value the app would not accept is ignored.
        fs::write(
            &paths.state_file,
            r#"{"active_profile_id":"x","stick_rotation_deg":7}"#,
        )
        .unwrap();
        assert_eq!(read_stick_rotation(&paths), 0);
    }

    const SHIPPED: &str = r#"{
      "id": "default",
      "name": "Default",
      "game": "default",
      "device_models": ["v2", "pro"],
      "bindings": {},
      "lighting": { "effect": "none", "brightness": 80 }
    }"#;

    #[test]
    fn listing_a_fresh_install_is_empty_not_an_error() {
        let paths = tmp_paths();
        assert!(!paths.profiles_dir.exists(), "fresh: no profiles dir yet");
        assert_eq!(list_user_profile_ids(&paths).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn listing_finds_json_profiles_sorted_and_ignores_other_files() {
        let paths = tmp_paths();
        copy_on_apply(&paths, SHIPPED, "zeta").unwrap();
        copy_on_apply(&paths, SHIPPED, "alpha").unwrap();
        fs::write(paths.profiles_dir.join("notes.txt"), b"not a profile").unwrap();
        fs::write(paths.profiles_dir.join("stray.json.bak"), b"{}").unwrap();
        assert_eq!(
            list_user_profile_ids(&paths).unwrap(),
            vec!["alpha".to_owned(), "zeta".to_owned()]
        );
    }

    #[test]
    fn deleting_removes_the_file_and_is_idempotent() {
        let paths = tmp_paths();
        copy_on_apply(&paths, SHIPPED, "mine").unwrap();
        assert!(paths.profiles_dir.join("mine.json").exists());
        delete_user_profile(&paths, "mine").unwrap();
        assert!(!paths.profiles_dir.join("mine.json").exists());
        // A second delete of a missing profile is the state we wanted.
        delete_user_profile(&paths, "mine").unwrap();
        assert_eq!(list_user_profile_ids(&paths).unwrap(), Vec::<String>::new());
    }

    #[test]
    fn deleting_one_profile_leaves_the_others() {
        let paths = tmp_paths();
        copy_on_apply(&paths, SHIPPED, "keep").unwrap();
        copy_on_apply(&paths, SHIPPED, "drop").unwrap();
        delete_user_profile(&paths, "drop").unwrap();
        assert_eq!(
            list_user_profile_ids(&paths).unwrap(),
            vec!["keep".to_owned()]
        );
    }

    #[test]
    fn copy_on_apply_creates_a_marked_user_file_and_keeps_a_hand_edited_one() {
        let paths = tmp_paths();
        let p = copy_on_apply(&paths, SHIPPED, "default").unwrap();
        assert_eq!(p.id, "default");
        assert_eq!(
            p.shipped_revision.as_deref(),
            Some(content_revision(SHIPPED.as_bytes()).as_str()),
            "a fresh copy is marked with the revision it came from"
        );
        let stored = read_user_profile(&paths, "default").unwrap();
        assert_eq!(stored.name, "Default");
        assert_eq!(stored.bindings, p.bindings);

        // A file edited outside the app carries no mark, so it is left alone.
        let mutated = SHIPPED.replace("Default", "Hacked");
        fs::write(paths.profiles_dir.join("default.json"), mutated.as_bytes()).unwrap();
        let again = copy_on_apply(&paths, SHIPPED, "default").unwrap();
        assert_eq!(again.name, "Hacked");
        assert!(SHIPPED.contains("Default"), "the shipped text is untouched");
    }

    #[test]
    fn an_untouched_copy_follows_a_pack_update() {
        let paths = tmp_paths();
        copy_on_apply(&paths, SHIPPED, "default").unwrap();
        let newer = SHIPPED.replace(
            r#""bindings": {}"#,
            r#""bindings": { "kp01": { "type": "key", "key": "q", "modifiers": [] } }"#,
        );
        let refreshed = copy_on_apply(&paths, &newer, "default").unwrap();
        assert_eq!(
            refreshed.bindings.len(),
            1,
            "the new layout replaced the old copy"
        );
        assert_eq!(
            refreshed.shipped_revision.as_deref(),
            Some(content_revision(newer.as_bytes()).as_str()),
            "and is marked with the new revision"
        );
        // Applying the same pack content again is a no-op, not a rewrite.
        let same = copy_on_apply(&paths, &newer, "default").unwrap();
        assert_eq!(same.shipped_revision, refreshed.shipped_revision);
    }

    #[test]
    fn an_edited_copy_survives_a_pack_update() {
        let paths = tmp_paths();
        let mut mine = copy_on_apply(&paths, SHIPPED, "default").unwrap();
        // What the daemon does on any edit: drop the mark, then write.
        mine.name = "Mine".into();
        mine.shipped_revision = None;
        write_profile(&paths, &mine).unwrap();

        let newer = SHIPPED.replace("Default", "Renamed Upstream");
        let after = copy_on_apply(&paths, &newer, "default").unwrap();
        assert_eq!(
            after.name, "Mine",
            "a pack update must not discard user edits"
        );
        assert_eq!(after.shipped_revision, None);
    }

    #[test]
    fn revert_restores_shipped_content_and_marks_it_untouched_again() {
        let paths = tmp_paths();
        let mut mine = copy_on_apply(&paths, SHIPPED, "default").unwrap();
        mine.name = "Mine".into();
        mine.shipped_revision = None;
        write_profile(&paths, &mine).unwrap();

        let reverted = revert_to_shipped(&paths, SHIPPED, "default").unwrap();
        assert_eq!(reverted.name, "Default");
        assert_eq!(
            reverted.shipped_revision.as_deref(),
            Some(content_revision(SHIPPED.as_bytes()).as_str()),
            "a reverted copy follows pack updates again"
        );
    }

    #[test]
    fn a_content_revision_is_stable_and_changes_with_the_content() {
        let once = content_revision(SHIPPED.as_bytes());
        assert_eq!(
            once,
            content_revision(SHIPPED.as_bytes()),
            "same bytes, same value"
        );
        assert_ne!(
            once,
            content_revision(SHIPPED.replace("80", "70").as_bytes())
        );
        assert_eq!(once.len(), 16, "a fixed-width hex string");
    }

    #[test]
    fn revert_overwrites_a_hand_edited_user_file() {
        let paths = tmp_paths();
        copy_on_apply(&paths, SHIPPED, "default").unwrap();
        fs::write(
            paths.profiles_dir.join("default.json"),
            SHIPPED.replace("Default", "Edited"),
        )
        .unwrap();
        let p = revert_to_shipped(&paths, SHIPPED, "default").unwrap();
        assert_eq!(p.name, "Default");
        assert_eq!(
            read_user_profile(&paths, "default").unwrap().name,
            "Default"
        );
    }

    #[test]
    fn devices_saving_at_the_same_time_keep_each_other_s_settings() {
        let paths = tmp_paths();
        let models = [
            DeviceModel::V2,
            DeviceModel::V2Pro,
            DeviceModel::Pro,
            DeviceModel::NagaV3Pro,
        ];
        std::thread::scope(|scope| {
            for model in models {
                let paths = &paths;
                scope.spawn(move || {
                    for round in 0..50 {
                        write_active_id(paths, model, &format!("p{round}")).unwrap();
                        read_active_id(paths, model).expect("never a half-written file");
                    }
                });
            }
        });
        for model in models {
            assert_eq!(
                read_active_id(&paths, model).unwrap().as_deref(),
                Some("p49")
            );
        }
        let files = fs::read_dir(paths.state_file.parent().unwrap()).unwrap();
        assert!(files
            .flatten()
            .all(|file| !file.file_name().to_string_lossy().ends_with(".tmp")));
    }

    #[test]
    fn an_unreachable_state_file_is_an_error_and_a_damaged_one_is_set_aside() {
        let paths = tmp_paths();
        fs::create_dir_all(&paths.state_file).unwrap();
        assert_eq!(
            write_active_id(&paths, DeviceModel::V2, "dota-2"),
            Err(ErrorCode::Io)
        );
        fs::remove_dir(&paths.state_file).unwrap();
        fs::write(&paths.state_file, "{ half").unwrap();
        write_active_id(&paths, DeviceModel::V2, "dota-2").unwrap();
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap().as_deref(),
            Some("dota-2")
        );
        let aside = paths.state_file.with_extension(BAD_STATE_EXTENSION);
        assert_eq!(fs::read_to_string(aside).unwrap(), "{ half");
    }

    #[test]
    fn state_roundtrip() {
        let paths = tmp_paths();
        write_active_id(&paths, DeviceModel::V2, "default").unwrap();
        assert_eq!(
            read_active_id(&paths, DeviceModel::V2).unwrap().as_deref(),
            Some("default")
        );
    }
}
