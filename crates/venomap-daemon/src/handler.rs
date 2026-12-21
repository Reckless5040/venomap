use serde_json::{json, Value};
use venomap_core::constants::{RECORD_TIMEOUT_MAX_MS, RECORD_TIMEOUT_MS, USB_VID_RAZER};
use venomap_core::error::ErrorCode;
use venomap_core::exchange;
use venomap_core::ipc::Method;
use venomap_core::labels::profile_row_order;
use venomap_core::lighting::LightingClient;
use venomap_core::pack::{all_shipped_ids, is_shipped, shipped_json, shipped_profile};
use venomap_core::paths::Paths;
use venomap_core::record::{RecordOutcome, Recorder};
use venomap_core::remap::RemapEngine;
use venomap_core::store::{
    copy_on_apply, delete_user_profile, list_user_profile_ids, read_active_id, read_user_profile,
    revert_to_shipped, write_active_id, write_lighting_sync, write_profile, write_side_plate,
    write_stick_rotation,
};
use venomap_core::types::{
    Action, DeviceModel, GameId, KeyId, KeyToken, Lighting, Modifier, MouseButton, MouseTarget,
    Performance, Profile, ProfileSwitch, ScrollDir, SidePlate, StickMode, Zone,
};
use venomap_core::validate::{profile_id_for_name, valid_stick_rotation};

const PROFILE_SOURCE_USER: &str = "user";
const PROFILE_SOURCE_SHIPPED: &str = "shipped";
const USB_ID_HEX_WIDTH: usize = 4;

/// Everything the daemon knows about one device model. The daemon keeps one
/// per supported model, whether it is plugged in or not, and serves each
/// request with the state of the device the request names.
pub struct DaemonState<L: LightingClient> {
    /// The model this state serves.
    pub slot: DeviceModel,
    pub paths: Paths,
    pub engine: RemapEngine,
    pub recorder: Recorder,
    pub lighting: L,
    pub active_id: Option<String>,
    pub device_present: bool,
    pub model: Option<DeviceModel>,
    /// The USB product id the device is plugged in as, for a model that
    /// comes as more than one (wired and through a receiver).
    pub usb_pid: Option<u16>,
    pub openrazer_available: bool,
    pub evdev_ok: bool,
    pub uinput_ok: bool,
    pub grab_conflict: Option<String>,
    /// The thumbstick rotation, kept here so a fresh engine gets it too.
    pub stick_rotation_deg: i32,
    /// The side plate on the mouse, on a mouse that takes one: the last one
    /// it reported, or that the window said.
    pub side_plate: Option<SidePlate>,
    /// The device's charge, on a device with a battery, while it is
    /// connected and OpenRazer can read it.
    pub battery: Option<venomap_core::types::Battery>,
    /// Where DPI keys have left the device since its profile was applied.
    pub dpi: DpiState,
}

/// The DPI the device runs at, as DPI keys move it. Not saved: applying a
/// profile starts again from its active stage.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DpiState {
    pub stages: Vec<u16>,
    pub stage: usize,
    /// The clutch DPIs of the clutch keys held now, latest last.
    pub clutch: Vec<u16>,
    /// The DPI set since the window was last told, as `(dpi, stage)`.
    pub changed: Option<(u16, usize)>,
}

impl DpiState {
    /// The DPI the device should run at now.
    pub fn current(&self) -> Option<u16> {
        self.clutch
            .last()
            .copied()
            .or_else(|| self.stages.get(self.stage).copied())
    }
}

impl<L: LightingClient> DaemonState<L> {
    /// The model whose layout an edit lands in: the connected one, or the
    /// slot's own while it is unplugged.
    fn layout_model(&self) -> Option<DeviceModel> {
        self.model.or(Some(self.slot))
    }

    fn serves(&self, profile: &Profile) -> bool {
        profile.device_models.contains(&self.slot)
    }

    fn default_profile(&self) -> &'static str {
        self.slot.spec().default_profile
    }
}

pub fn handle_request<L: LightingClient>(
    state: &mut DaemonState<L>,
    method: Method,
    params: Value,
    now_ms: u64,
) -> Result<Value, ErrorCode> {
    match method {
        Method::GetStatus => Ok(get_status(state)),
        Method::ListProfiles => list_profiles(state),
        Method::ApplyProfile => apply_profile(state, &params),
        Method::SetBinding => set_binding(state, &params),
        Method::ClearBinding => clear_binding(state, &params),
        Method::StartRecord => start_record(state, &params, now_ms),
        Method::StopRecord => Ok(stop_record(state)),
        Method::SubmitRecord => submit_record(state, &params),
        Method::SetLighting => set_lighting(state, &params),
        Method::RevertProfile => revert_profile(state, &params),
        Method::CreateProfile => create_profile(state, &params),
        Method::DeleteProfile => delete_profile(state, &params),
        Method::RenameProfile => rename_profile(state, &params),
        Method::ShowWindow => Ok(json!({})),
        Method::QuitDaemon => Ok(json!({ "stopping": true })),
        Method::SetStickMode => set_stick_mode(state, &params),
        Method::SetStickRotation => set_stick_rotation(state, &params),
        Method::SetSidePlate => set_side_plate(state, &params),
        Method::SetPerformance => set_performance(state, &params),
        Method::SetZoneLighting => set_zone_lighting(state, &params),
        Method::SetLightingSync => set_lighting_sync(state, &params),
        Method::ExportProfile => export_profile(state, &params),
        Method::ImportProfile => import_profile(state, &params),
        // The server answers this one; a state alone cannot.
        Method::ListDevices => Err(ErrorCode::NotFound),
    }
}

fn usb_id_hex(id: u16) -> String {
    format!("{id:0width$x}", width = USB_ID_HEX_WIDTH)
}

fn get_status<L: LightingClient>(state: &DaemonState<L>) -> Value {
    let (model, vid, pid) = if state.device_present {
        let model = match state.model {
            Some(m) => json!(m),
            None => Value::Null,
        };
        let (vid, pid) = match state.model {
            Some(model) => (
                json!(usb_id_hex(USB_VID_RAZER)),
                json!(usb_id_hex(state.usb_pid.unwrap_or(model.usb_pid()))),
            ),
            None => (Value::Null, Value::Null),
        };
        (model, vid, pid)
    } else {
        (Value::Null, Value::Null, Value::Null)
    };
    let record = match state.recorder.session() {
        Some(session) => json!({
            "active": true,
            "key_id": session.key_id,
            "deadline_ms": session.deadline_ms,
        }),
        None => json!({
            "active": false,
            "key_id": null,
            "deadline_ms": null,
        }),
    };
    json!({
        "device": {
            "present": state.device_present,
            "model": model,
            "vid": vid,
            "pid": pid,
            "slot": state.slot,
            "side_plate": state.side_plate,
        },
        "openrazer": {
            "available": state.openrazer_available,
            "sync": state.lighting.lighting_sync(),
        },
        "active_profile_id": state.active_id,
        "record": record,
        "permissions": {
            "uinput": state.uinput_ok,
            "evdev": state.evdev_ok,
        },
        "grab_conflict": state.grab_conflict,
        "stick": { "rotation_deg": state.stick_rotation_deg },
        "dpi": {
            "value": state.dpi.current(),
            "stage": (!state.dpi.stages.is_empty()).then_some(state.dpi.stage),
        },
    })
}

fn user_profile_exists(paths: &Paths, id: &str) -> bool {
    paths.profiles_dir.join(format!("{id}.json")).exists()
}

/// A user's profile file, or none when it cannot be read. The file may be
/// damaged, or written by a newer build. It is logged and left where it is:
/// one such file must not take every other profile out of the list.
fn readable_user_profile(paths: &Paths, id: &str) -> Option<Profile> {
    match read_user_profile(paths, id) {
        Ok(profile) => Some(profile),
        Err(code) => {
            crate::log::write(&code.log_line(Some(id)));
            None
        }
    }
}

/// The id of every custom profile file, readable or not.
fn custom_profile_ids(paths: &Paths) -> Result<Vec<String>, ErrorCode> {
    Ok(list_user_profile_ids(paths)?
        .into_iter()
        .filter(|id| !is_shipped(id))
        .collect())
}

/// Every custom profile that can be read, with the id its file is found by.
fn readable_custom_profiles(paths: &Paths) -> Result<Vec<(String, Profile)>, ErrorCode> {
    Ok(custom_profile_ids(paths)?
        .into_iter()
        .filter_map(|id| readable_user_profile(paths, &id).map(|profile| (id, profile)))
        .collect())
}

/// Shipped profiles first, in pack order, then every custom profile found in
/// the user's directory. A shipped profile can be reverted but not deleted; a
/// custom one is the reverse. A shipped profile whose user copy cannot be
/// read is listed from the pack, and "Revert to shipped" repairs the copy.
fn list_profiles<L: LightingClient>(state: &DaemonState<L>) -> Result<Value, ErrorCode> {
    let mut profiles = Vec::new();
    for id in all_shipped_ids() {
        let user_exists = user_profile_exists(&state.paths, id);
        let user_copy = if user_exists {
            readable_user_profile(&state.paths, id)
        } else {
            None
        };
        let profile = match user_copy {
            Some(profile) => profile,
            None => shipped_profile(id)?,
        };
        if !state.serves(&profile) {
            continue;
        }
        profiles.push(profile_row(
            state,
            &profile,
            if user_exists {
                PROFILE_SOURCE_USER
            } else {
                PROFILE_SOURCE_SHIPPED
            },
        ));
    }
    for (_, profile) in readable_custom_profiles(&state.paths)? {
        if state.serves(&profile) {
            profiles.push(profile_row(state, &profile, PROFILE_SOURCE_USER));
        }
    }
    Ok(json!({ "profiles": profiles }))
}

fn profile_row<L: LightingClient>(
    state: &DaemonState<L>,
    profile: &Profile,
    source: &str,
) -> Value {
    let shipped = is_shipped(&profile.id);
    json!({
        "id": profile.id,
        "name": profile.name,
        "game": profile.game,
        "source": source,
        "is_active": state.active_id.as_deref() == Some(profile.id.as_str()),
        "can_revert": shipped,
        "can_delete": !shipped,
    })
}

fn require_string(params: &Value, key: &str) -> Result<String, ErrorCode> {
    params
        .get(key)
        .and_then(Value::as_str)
        .map(str::to_owned)
        .ok_or(ErrorCode::InvalidProfile)
}

fn parse_key_id(value: &Value) -> Result<KeyId, ErrorCode> {
    serde_json::from_value(value.clone()).map_err(|_| ErrorCode::UnknownKey)
}

fn param_key_id(params: &Value) -> Result<KeyId, ErrorCode> {
    parse_key_id(params.get("key_id").unwrap_or(&Value::Null))
}

fn apply_lighting_soft<L: LightingClient>(
    state: &mut DaemonState<L>,
    lighting: &Lighting,
) -> Result<(), ErrorCode> {
    match state.lighting.apply(lighting) {
        Ok(()) => Ok(()),
        Err(ErrorCode::Lighting) => {
            state.openrazer_available = state.lighting.available();
            crate::log::log_lighting_error();
            Ok(())
        }
        Err(e) => Err(e),
    }
}

/// Logs a device setting the device did not take, and carries on: like
/// lighting, DPI and polling rate must never stop a profile from applying.
fn setting_soft<L: LightingClient>(state: &mut DaemonState<L>, result: Result<(), ErrorCode>) {
    if result.is_err() {
        state.openrazer_available = state.lighting.available();
        crate::log::log_lighting_error();
    }
}

/// Lights the device as the profile says: zone by zone on a device lit in
/// zones, or as a whole.
fn apply_profile_lighting<L: LightingClient>(
    state: &mut DaemonState<L>,
    profile: &Profile,
) -> Result<(), ErrorCode> {
    let caps = state.slot.spec().caps;
    if caps.zones.is_empty() {
        return apply_lighting_soft(state, &profile.lighting);
    }
    for zone in caps.lighting_order() {
        let result = state.lighting.apply_zone(zone, profile.zone_lighting(zone));
        setting_soft(state, result);
    }
    Ok(())
}

/// Sets the polling rate and the active stage's DPI, on a device that has
/// them and a profile that names them, and starts DPI keys from there.
fn apply_profile_performance<L: LightingClient>(state: &mut DaemonState<L>, profile: &Profile) {
    let caps = state.slot.spec().caps;
    let (Some(dpi_max), Some(performance)) = (caps.dpi_max, profile.performance.as_ref()) else {
        state.dpi = DpiState::default();
        return;
    };
    state.dpi = DpiState {
        stages: performance
            .dpi_stages
            .iter()
            .map(|dpi| (*dpi).min(dpi_max))
            .collect(),
        stage: performance.active_stage,
        clutch: Vec::new(),
        changed: None,
    };
    if caps.poll_rates.contains(&performance.poll_hz) {
        let result = state.lighting.set_poll_rate(performance.poll_hz);
        setting_soft(state, result);
    }
    if let Some(dpi) = state.dpi.current() {
        let result = state.lighting.set_dpi(dpi);
        setting_soft(state, result);
        state.dpi.changed = Some((dpi, state.dpi.stage));
    }
}

/// Puts the active profile's lighting, polling rate and DPI back on the
/// connected device. OpenRazer can take half a minute to start serving a
/// device that was just plugged in or switched to its cable, and what was
/// sent before then is lost; the daemon calls this when OpenRazer says it
/// has a new device. The DPI stage the user is on is kept.
pub fn reapply_device_settings<L: LightingClient>(
    state: &mut DaemonState<L>,
) -> Result<(), ErrorCode> {
    if !state.device_present {
        return Ok(());
    }
    let Some(id) = state.active_id.clone() else {
        return Ok(());
    };
    let profile = load_user_copy(state, &id)?;
    if !state.serves(&profile) {
        return Ok(());
    }
    apply_profile_lighting(state, &profile)?;
    let caps = state.slot.spec().caps;
    if let Some(performance) = profile.performance.as_ref() {
        if caps.poll_rates.contains(&performance.poll_hz) {
            let result = state.lighting.set_poll_rate(performance.poll_hz);
            setting_soft(state, result);
        }
    }
    if let Some(dpi) = state.dpi.current() {
        let result = state.lighting.set_dpi(dpi);
        setting_soft(state, result);
    }
    Ok(())
}

/// Carries out the DPI keys pressed since the last call. Public because the
/// device loop calls it: the remap engine only records the requests.
pub fn apply_dpi_requests<L: LightingClient>(
    state: &mut DaemonState<L>,
    requests: &[venomap_core::remap::DpiRequest],
) {
    use venomap_core::remap::DpiRequest;
    if requests.is_empty() || state.dpi.stages.is_empty() {
        return;
    }
    let before = state.dpi.current();
    let last = state.dpi.stages.len() - 1;
    for request in requests {
        let dpi = &mut state.dpi;
        match request {
            DpiRequest::Up => dpi.stage = (dpi.stage + 1).min(last),
            DpiRequest::Down => dpi.stage = dpi.stage.saturating_sub(1),
            DpiRequest::Cycle => dpi.stage = if dpi.stage >= last { 0 } else { dpi.stage + 1 },
            DpiRequest::ClutchOn(value) => dpi.clutch.push(*value),
            DpiRequest::ClutchOff => {
                dpi.clutch.pop();
            }
        }
    }
    let after = state.dpi.current();
    if after != before {
        if let Some(dpi) = after {
            let result = state.lighting.set_dpi(dpi);
            setting_soft(state, result);
            state.dpi.changed = Some((dpi, state.dpi.stage));
        }
    }
}

/// Carries out the scroll mode keys pressed since the last call, on a device
/// whose wheel has modes.
pub fn apply_scroll_mode_toggles<L: LightingClient>(state: &mut DaemonState<L>, toggles: u32) {
    if !state.slot.spec().caps.scroll_mode {
        return;
    }
    for _ in 0..toggles {
        let result = state.lighting.toggle_scroll_mode();
        setting_soft(state, result);
    }
}

fn apply_if_active<L: LightingClient>(
    state: &mut DaemonState<L>,
    profile: &Profile,
    apply_lights: bool,
) -> Result<(), ErrorCode> {
    if state.active_id.as_deref() != Some(profile.id.as_str()) {
        return Ok(());
    }
    state.engine.apply_profile(profile);
    if apply_lights {
        apply_profile_lighting(state, profile)?;
    }
    Ok(())
}

/// The editable copy of a profile. A shipped id is copied into the user's
/// directory on first use; a custom id lives there already, and only there,
/// so a custom id with no file is not found.
fn load_user_copy<L: LightingClient>(
    state: &DaemonState<L>,
    id: &str,
) -> Result<Profile, ErrorCode> {
    match shipped_json(id) {
        Some(raw) => copy_on_apply(&state.paths, raw, id),
        None if user_profile_exists(&state.paths, id) => read_user_profile(&state.paths, id),
        None => Err(ErrorCode::NotFound),
    }
}

/// Saves a profile the user has just changed. Clearing the revision mark is
/// what tells `copy_on_apply` never to replace this file with a newer shipped
/// layout: the moment a profile is edited it stops being a copy of the pack.
fn persist_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    profile: &mut Profile,
    apply_lights: bool,
) -> Result<(), ErrorCode> {
    profile.validate()?;
    profile.shipped_revision = None;
    write_profile(&state.paths, profile)?;
    apply_if_active(state, profile, apply_lights)
}

fn apply_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let id = require_string(params, "id")?;
    activate(state, &id)
}

/// Makes `id` the live profile: loads its editable copy, pushes it into the
/// remap engine, records it as active, and applies its lighting. Shared by
/// apply, create, and the fallback after deleting the active profile.
fn activate<L: LightingClient>(state: &mut DaemonState<L>, id: &str) -> Result<Value, ErrorCode> {
    let profile = load_user_copy(state, id)?;
    profile.validate()?;
    if !state.serves(&profile) {
        return Err(ErrorCode::InvalidProfile);
    }
    // Saving comes first: it is the last step that can fail, and a failed
    // change must leave the old profile live in every way.
    write_active_id(&state.paths, state.slot, id)?;
    state.engine.apply_profile(&profile);
    state.active_id = Some(id.to_owned());
    state.recorder.on_profile_applied(id);
    let lit = apply_profile_lighting(state, &profile);
    setting_soft(state, lit);
    apply_profile_performance(state, &profile);
    Ok(json!({ "id": id }))
}

/// Makes `id` live, or the device's default profile if `id` is gone or no
/// longer usable, so a device is never left without a layout. Returns the id
/// now live.
pub fn activate_or_default<L: LightingClient>(
    state: &mut DaemonState<L>,
    id: &str,
) -> Result<String, ErrorCode> {
    let default = state.default_profile();
    match activate(state, id) {
        Ok(_) => Ok(id.to_owned()),
        Err(code @ (ErrorCode::NotFound | ErrorCode::InvalidProfile)) if id != default => {
            crate::log::write(&code.log_line(Some(id)));
            activate(state, default)?;
            Ok(default.to_owned())
        }
        Err(code) => Err(code),
    }
}

/// Profile `id` was deleted through another device. Returns the profile this
/// one fell back to, or `None` if it was not using it.
pub fn leave_deleted_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    id: &str,
) -> Result<Option<String>, ErrorCode> {
    if state.active_id.as_deref() != Some(id) {
        return Ok(None);
    }
    let default = state.default_profile();
    activate(state, default)?;
    Ok(Some(default.to_owned()))
}

/// Makes the profile that was live when the daemon last ran live again. A
/// profile of the user's own counts as much as a shipped one. With nothing
/// saved yet, nothing is applied.
pub fn restore_active_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
) -> Result<(), ErrorCode> {
    match read_active_id(&state.paths, state.slot)? {
        Some(id) => activate_or_default(state, &id).map(|_| ()),
        None => Ok(()),
    }
}

fn set_binding<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let key_id = param_key_id(params)?;
    let action: Action =
        serde_json::from_value(params.get("action").cloned().unwrap_or(Value::Null))
            .map_err(|_| ErrorCode::InvalidProfile)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile
        .layout_mut(state.layout_model())
        .insert(key_id, action);
    persist_profile(state, &mut profile, false)?;
    Ok(json!({ "id": profile_id }))
}

fn clear_binding<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let key_id = param_key_id(params)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile.layout_mut(state.layout_model()).remove(&key_id);
    persist_profile(state, &mut profile, false)?;
    Ok(json!({ "id": profile_id }))
}

fn set_stick_mode<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let mode: StickMode =
        serde_json::from_value(params.get("mode").cloned().unwrap_or(Value::Null))
            .map_err(|_| ErrorCode::InvalidProfile)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile.stick_mode = mode;
    persist_profile(state, &mut profile, false)?;
    Ok(json!({ "id": profile_id }))
}

fn set_stick_rotation<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let degrees = params
        .get("degrees")
        .and_then(Value::as_i64)
        .and_then(|d| i32::try_from(d).ok())
        .filter(|d| valid_stick_rotation(*d))
        .ok_or(ErrorCode::InvalidProfile)?;
    write_stick_rotation(&state.paths, degrees)?;
    state.stick_rotation_deg = degrees;
    state.engine.set_stick_rotation(degrees);
    Ok(json!({ "degrees": degrees }))
}

/// The window says which side plate is on: the mouse only reports a plate
/// when one is swapped, so after a fresh start the daemon may not know.
fn set_side_plate<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    if state.slot.spec().side_plate_interface.is_none() {
        return Err(ErrorCode::InvalidProfile);
    }
    let plate: SidePlate = params
        .get("plate")
        .and_then(|value| serde_json::from_value(value.clone()).ok())
        .ok_or(ErrorCode::InvalidProfile)?;
    write_side_plate(&state.paths, state.slot, plate)?;
    state.side_plate = Some(plate);
    Ok(json!({ "side_plate": plate }))
}

fn start_record<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
    now_ms: u64,
) -> Result<Value, ErrorCode> {
    let key_id = param_key_id(params)?;
    let timeout_ms = params.get("timeout_ms").and_then(Value::as_u64);
    let timeout = timeout_ms
        .unwrap_or(RECORD_TIMEOUT_MS)
        .min(RECORD_TIMEOUT_MAX_MS);
    // The profile the window shows, so a change of profile on the way here
    // cannot turn the recording onto another one.
    let profile_id = match params.get("profile_id").and_then(Value::as_str) {
        Some(id) => id.to_owned(),
        None => state.active_id.clone().ok_or(ErrorCode::NotFound)?,
    };
    state
        .recorder
        .start(profile_id, key_id, timeout_ms, now_ms)?;
    Ok(json!({
        "key_id": key_id,
        "timeout_ms": timeout,
    }))
}

fn stop_record<L: LightingClient>(state: &mut DaemonState<L>) -> Value {
    let cancelled = state.recorder.stop();
    json!({ "cancelled": cancelled })
}

fn submit_record<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    if !state.recorder.is_active() {
        return Err(ErrorCode::NotFound);
    }
    let outcome = if let Some(key) = params.get("key") {
        let key: KeyToken =
            serde_json::from_value(key.clone()).map_err(|_| ErrorCode::InvalidProfile)?;
        let modifiers: Vec<Modifier> = match params.get("modifiers") {
            Some(v) => serde_json::from_value(v.clone()).map_err(|_| ErrorCode::InvalidProfile)?,
            None => Vec::new(),
        };
        state.recorder.submit_key(key, modifiers)?
    } else if let Some(button) = params.get("button") {
        let button: MouseButton =
            serde_json::from_value(button.clone()).map_err(|_| ErrorCode::InvalidProfile)?;
        state
            .recorder
            .submit_mouse(MouseTarget::Button { button })?
    } else if let Some(scroll) = params.get("scroll") {
        let scroll: ScrollDir =
            serde_json::from_value(scroll.clone()).map_err(|_| ErrorCode::InvalidProfile)?;
        state
            .recorder
            .submit_mouse(MouseTarget::Scroll { scroll })?
    } else {
        return Err(ErrorCode::InvalidProfile);
    };
    match outcome {
        RecordOutcome::Recorded {
            profile_id,
            key_id,
            action,
        } => {
            let mut profile = load_user_copy(state, &profile_id)?;
            profile
                .layout_mut(state.layout_model())
                .insert(key_id, action.clone());
            persist_profile(state, &mut profile, false)?;
            Ok(json!({
                "profile_id": profile_id,
                "key_id": key_id,
                "action": action,
            }))
        }
        RecordOutcome::Cancelled { .. } => Ok(json!({})),
    }
}

fn set_lighting<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let lighting: Lighting =
        serde_json::from_value(params.get("lighting").cloned().unwrap_or(Value::Null))
            .map_err(|_| ErrorCode::InvalidProfile)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile.lighting = lighting;
    persist_profile(state, &mut profile, true)?;
    Ok(json!({ "id": profile_id }))
}

fn set_performance<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let performance: Performance =
        serde_json::from_value(params.get("performance").cloned().unwrap_or(Value::Null))
            .map_err(|_| ErrorCode::InvalidProfile)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile.performance = Some(performance);
    persist_profile(state, &mut profile, false)?;
    if state.active_id.as_deref() == Some(profile_id.as_str()) {
        apply_profile_performance(state, &profile);
    }
    Ok(json!({ "id": profile_id }))
}

fn set_zone_lighting<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let profile_id = require_string(params, "profile_id")?;
    let zone: Zone = serde_json::from_value(params.get("zone").cloned().unwrap_or(Value::Null))
        .map_err(|_| ErrorCode::InvalidProfile)?;
    let lighting: Lighting =
        serde_json::from_value(params.get("lighting").cloned().unwrap_or(Value::Null))
            .map_err(|_| ErrorCode::InvalidProfile)?;
    let mut profile = load_user_copy(state, &profile_id)?;
    profile.zones.insert(zone, lighting);
    persist_profile(state, &mut profile, true)?;
    Ok(json!({ "id": profile_id }))
}

fn set_lighting_sync<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let on = params
        .get("enabled")
        .and_then(Value::as_bool)
        .ok_or(ErrorCode::InvalidProfile)?;
    state.lighting.set_lighting_sync(on)?;
    write_lighting_sync(&state.paths, on)?;
    Ok(json!({ "sync": on }))
}

fn revert_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let id = require_string(params, "id")?;
    let raw = shipped_json(&id).ok_or(ErrorCode::NotFound)?;
    let profile = revert_to_shipped(&state.paths, raw, &id)?;
    profile.validate()?;
    apply_if_active(state, &profile, true)?;
    if state.active_id.as_deref() == Some(id.as_str()) {
        apply_profile_performance(state, &profile);
    }
    Ok(json!({ "id": id }))
}

/// Creates and activates a custom profile. Blank layouts keep the source
/// device settings but omit its bindings and game-specific instructions.
fn create_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let name = require_string(params, "name")?;
    let source_id = params
        .get("copy_from")
        .and_then(Value::as_str)
        .map(str::to_owned)
        .or_else(|| state.active_id.clone())
        .unwrap_or_else(|| state.default_profile().to_owned());

    let id = profile_id_for_name(&name, &taken_profile_ids(&state.paths)?);

    let mut profile = load_user_copy(state, &source_id)?;
    if params.get("blank") == Some(&Value::Bool(true)) {
        profile.bindings.clear();
        profile.model_bindings.clear();
        profile.setup_note = None;
        profile.stick_mode = Default::default();
    }
    profile.id = id.clone();
    profile.name = name.trim().to_owned();
    profile.game = GameId::Custom;
    // A custom profile is the user's own from here on. It must not follow
    // the layout it was copied from when the pack changes.
    profile.shipped_revision = None;
    profile.validate()?;
    write_profile(&state.paths, &profile)?;
    activate(state, &id)
}

/// A profile as a file for this slot's device. A shipped profile is read as
/// shipped unless the user has a copy: exporting copies nothing.
fn export_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let id = require_string(params, "id")?;
    let profile = match readable_user_profile(&state.paths, &id) {
        Some(profile) => profile,
        None if is_shipped(&id) => shipped_profile(&id)?,
        None => return Err(ErrorCode::NotFound),
    };
    if !state.serves(&profile) {
        return Err(ErrorCode::WrongDevice);
    }
    let file = exchange::export_profile(&profile, state.slot)?;
    Ok(json!({ "file": file, "file_name": exchange::file_name(&id) }))
}

/// Adds the profile in an exported file as a new profile of the user's own
/// and makes it live. The file must be for this slot's device. A blank name
/// keeps the name it was exported with; the id is always a new one, so an
/// import never replaces a profile already here.
fn import_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let file = require_string(params, "file")?;
    let profile = exchange::parse_import(&file, state.slot).map_err(|err| err.code())?;
    let name = params
        .get("name")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .unwrap_or(&profile.name)
        .to_owned();
    let id = profile_id_for_name(&name, &taken_profile_ids(&state.paths)?);
    let profile = exchange::into_imported(profile, id.clone(), &name);
    profile.validate()?;
    write_profile(&state.paths, &profile)?;
    activate(state, &id)
}

/// Gives a profile a name of the user's own. Shipped profiles are allowed:
/// a shipped name lives in the user's copy of it, so renaming one copies it
/// first and counts as an edit, which means the copy stops following the
/// pack and "Revert to shipped" puts the old name back with the rest of it.
/// The id never changes, so the active profile and every saved binding stay
/// where they are.
fn rename_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let id = require_string(params, "id")?;
    let name = require_string(params, "name")?;
    let mut profile = load_user_copy(state, &id)?;
    profile.name = name.trim().to_owned();
    persist_profile(state, &mut profile, false)?;
    Ok(json!({ "id": id, "name": profile.name }))
}

/// Deletes a custom profile. Shipped profiles are refused: they can be
/// reverted, never removed. Deleting the active profile falls back to the
/// shipped default so the pad is never left with nothing applied.
fn delete_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    params: &Value,
) -> Result<Value, ErrorCode> {
    let id = require_string(params, "id")?;
    if is_shipped(&id) {
        return Err(ErrorCode::InvalidProfile);
    }
    if !user_profile_exists(&state.paths, &id) {
        return Err(ErrorCode::NotFound);
    }
    delete_user_profile(&state.paths, &id)?;
    let was_active = state.active_id.as_deref() == Some(id.as_str());
    if was_active {
        activate(state, state.default_profile())?;
    }
    Ok(json!({ "id": id, "active_id": state.active_id }))
}

fn shipped_ids() -> Vec<String> {
    all_shipped_ids().map(str::to_owned).collect()
}

/// Every id a new profile must not collide with: the pack, and every custom
/// file. An unreadable file counts too, or the new profile would overwrite it.
fn taken_profile_ids(paths: &Paths) -> Result<Vec<String>, ErrorCode> {
    let mut ids = shipped_ids();
    ids.extend(custom_profile_ids(paths)?);
    Ok(ids)
}

/// Every profile id the daemon lists for this device, in list order:
/// shipped first in pack order, then custom. What `NextProfile` steps
/// through.
fn profile_ids_in_order<L: LightingClient>(
    state: &DaemonState<L>,
) -> Result<Vec<String>, ErrorCode> {
    let mut ids: Vec<String> = shipped_ids()
        .into_iter()
        .filter(|id| shipped_profile(id).is_ok_and(|profile| state.serves(&profile)))
        .collect();
    ids.extend(
        readable_custom_profiles(&state.paths)?
            .into_iter()
            .filter(|(_, profile)| state.serves(profile))
            .map(|(id, _)| id),
    );
    Ok(profile_row_order(&ids))
}

/// The profile after the active one in list order, wrapping at the end.
/// With nothing applied, the first profile.
fn next_profile_id<L: LightingClient>(state: &DaemonState<L>) -> Result<String, ErrorCode> {
    let ids = profile_ids_in_order(state)?;
    if ids.is_empty() {
        return Err(ErrorCode::NotFound);
    }
    let next = state
        .active_id
        .as_deref()
        .and_then(|active| ids.iter().position(|id| id == active))
        .map_or(0, |index| (index + 1) % ids.len());
    ids.get(next).cloned().ok_or(ErrorCode::NotFound)
}

/// Carries out a profile change a key on the pad asked for, and reports
/// which profile is live now. Public because the device loop calls it: the
/// remap engine only records the request.
pub fn switch_profile<L: LightingClient>(
    state: &mut DaemonState<L>,
    switch: &ProfileSwitch,
) -> Result<String, ErrorCode> {
    let id = match switch {
        ProfileSwitch::To(id) => id.clone(),
        ProfileSwitch::Next => next_profile_id(state)?,
    };
    activate(state, &id)?;
    Ok(id)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::time::{SystemTime, UNIX_EPOCH};
    use venomap_core::ipc::Method;
    use venomap_core::lighting::RecordingLighting;
    use venomap_core::pack::shipped_json;
    use venomap_core::pack::SHIPPED_IDS;
    use venomap_core::paths::Paths;
    use venomap_core::record::Recorder;
    use venomap_core::remap::RemapEngine;
    use venomap_core::types::DeviceModel;

    fn state() -> DaemonState<RecordingLighting> {
        let n = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("venomap-h-{n}"));
        let paths = Paths::from_dirs(root.join("c"), root.join("r"), root.join("s"));
        DaemonState {
            slot: DeviceModel::V2,
            paths,
            engine: RemapEngine::new(DeviceModel::V2),
            recorder: Recorder::default(),
            lighting: RecordingLighting {
                available: true,
                ..Default::default()
            },
            active_id: None,
            device_present: true,
            model: Some(DeviceModel::V2),
            usb_pid: None,
            openrazer_available: true,
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            stick_rotation_deg: 0,
            side_plate: None,
            battery: None,
            dpi: Default::default(),
        }
    }

    /// A daemon that starts again must come back on the profile the player
    /// left it on, and a profile of their own counts as much as a shipped one.
    fn naga_state() -> DaemonState<RecordingLighting> {
        let mut st = state();
        st.slot = DeviceModel::NagaLeftHanded;
        st.model = Some(DeviceModel::NagaLeftHanded);
        st.engine = RemapEngine::new(DeviceModel::NagaLeftHanded);
        st
    }

    #[test]
    fn the_naga_lists_only_its_own_profiles_and_starts_on_its_default() {
        let mut st = naga_state();
        let rows = handle_request(&mut st, Method::ListProfiles, json!({}), 0).unwrap();
        let ids: Vec<&str> = rows["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|row| row["id"].as_str().unwrap())
            .collect();
        assert_eq!(ids, vec!["naga-default", "naga-world-of-warcraft"]);
        assert_eq!(
            handle_request(&mut st, Method::ApplyProfile, json!({ "id": "dota-2" }), 0),
            Err(ErrorCode::InvalidProfile),
            "a Tartarus profile is not for the Naga"
        );
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-default" }),
            0,
        )
        .unwrap();
        assert_eq!(st.dpi.current(), Some(1800));
        assert_eq!(st.dpi.changed, Some((1800, 1)));
    }

    #[test]
    fn scroll_mode_keys_reach_only_a_wheel_that_has_modes() {
        let mut st = naga_state();
        apply_scroll_mode_toggles(&mut st, 2);
        assert_eq!(
            st.lighting.scroll_mode_toggles, 0,
            "the Left-Handed has none"
        );
        st.slot = DeviceModel::NagaV3Pro;
        apply_scroll_mode_toggles(&mut st, 2);
        assert_eq!(st.lighting.scroll_mode_toggles, 2);
    }

    #[test]
    fn dpi_keys_step_clamp_cycle_and_clutch() {
        use venomap_core::remap::DpiRequest::*;
        let mut st = naga_state();
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-default" }),
            0,
        )
        .unwrap();
        st.dpi.changed = None;
        apply_dpi_requests(&mut st, &[Up, Up]);
        assert_eq!(st.dpi.current(), Some(3200), "stops at the last stage");
        assert_eq!(st.dpi.changed, Some((3200, 2)));
        apply_dpi_requests(&mut st, &[Cycle]);
        assert_eq!(st.dpi.current(), Some(800), "cycle wraps");
        apply_dpi_requests(&mut st, &[Down]);
        assert_eq!(st.dpi.current(), Some(800), "stops at the first stage");
        apply_dpi_requests(&mut st, &[ClutchOn(400)]);
        assert_eq!(st.dpi.current(), Some(400));
        apply_dpi_requests(&mut st, &[Up]);
        assert_eq!(st.dpi.current(), Some(400), "the clutch wins while held");
        apply_dpi_requests(&mut st, &[ClutchOff]);
        assert_eq!(
            st.dpi.current(),
            Some(1800),
            "back to the stage moved under it"
        );
    }

    #[test]
    fn set_performance_saves_and_applies_to_the_live_profile() {
        let mut st = naga_state();
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-default" }),
            0,
        )
        .unwrap();
        let performance = json!({ "dpi_stages": [400, 25000], "active_stage": 1, "poll_hz": 500 });
        handle_request(
            &mut st,
            Method::SetPerformance,
            json!({ "profile_id": "naga-default", "performance": performance }),
            0,
        )
        .unwrap();
        assert_eq!(st.dpi.current(), Some(20000), "held to the mouse's maximum");
        let saved = read_user_profile(&st.paths, "naga-default").unwrap();
        assert_eq!(saved.performance.unwrap().dpi_stages, vec![400, 25000]);
        let bad = json!({ "dpi_stages": [], "active_stage": 0, "poll_hz": 500 });
        assert_eq!(
            handle_request(
                &mut st,
                Method::SetPerformance,
                json!({ "profile_id": "naga-default", "performance": bad }),
                0,
            ),
            Err(ErrorCode::InvalidProfile)
        );
    }

    #[test]
    fn a_zone_keeps_its_own_lighting_and_the_rest_follow_the_profile() {
        let mut st = naga_state();
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-default" }),
            0,
        )
        .unwrap();
        let green = json!({ "effect": "static", "brightness": 70, "color": [40, 140, 106] });
        handle_request(
            &mut st,
            Method::SetZoneLighting,
            json!({ "profile_id": "naga-default", "zone": "grid", "lighting": green }),
            0,
        )
        .unwrap();
        let saved = read_user_profile(&st.paths, "naga-default").unwrap();
        assert_eq!(saved.zone_lighting(Zone::Grid).color, Some([40, 140, 106]));
        assert_eq!(
            saved.zone_lighting(Zone::Logo).effect,
            venomap_core::types::LightingEffect::Spectrum
        );
    }

    #[test]
    fn the_v3_pro_grid_is_not_lit_last_so_it_cannot_repaint_the_logo() {
        let mut st = state();
        st.slot = DeviceModel::NagaV3Pro;
        st.model = Some(DeviceModel::NagaV3Pro);
        st.engine = RemapEngine::new(DeviceModel::NagaV3Pro);
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-v3-pro-default" }),
            0,
        )
        .unwrap();
        let blue = json!({ "effect": "static", "brightness": 70, "color": [0, 0, 255] });
        handle_request(
            &mut st,
            Method::SetZoneLighting,
            json!({ "profile_id": "naga-v3-pro-default", "zone": "grid", "lighting": blue }),
            0,
        )
        .unwrap();
        let last = st.lighting.last.clone().expect("zones were lit");
        assert_ne!(last.color, Some([0, 0, 255]), "the grid went last");
    }

    #[test]
    fn settings_go_back_on_when_openrazer_picks_the_device_up_late() {
        let mut st = state();
        st.slot = DeviceModel::NagaV3Pro;
        st.model = Some(DeviceModel::NagaV3Pro);
        st.engine = RemapEngine::new(DeviceModel::NagaV3Pro);
        handle_request(
            &mut st,
            Method::ApplyProfile,
            json!({ "id": "naga-v3-pro-default" }),
            0,
        )
        .unwrap();
        st.dpi.stage = 2;

        st.lighting.last = None;
        st.device_present = false;
        reapply_device_settings(&mut st).unwrap();
        assert_eq!(st.lighting.last, None, "nothing to light while unplugged");

        st.device_present = true;
        reapply_device_settings(&mut st).unwrap();
        assert!(st.lighting.last.is_some(), "the zones were lit again");
        assert_eq!(st.dpi.stage, 2, "the stage the user is on stays");
        assert_eq!(st.dpi.current(), Some(3200));
    }

    #[test]
    fn restore_makes_a_custom_profile_live_again_after_a_restart() {
        let mut first = state();
        let created = handle_request(
            &mut first,
            Method::CreateProfile,
            json!({"name": "Mine"}),
            0,
        )
        .unwrap();
        let id = created["id"].as_str().unwrap().to_owned();

        let mut restarted = state();
        restarted.paths = first.paths.clone();
        restore_active_profile(&mut restarted).unwrap();
        assert_eq!(restarted.active_id.as_deref(), Some(id.as_str()));
    }

    #[test]
    fn restore_with_nothing_saved_applies_nothing() {
        let mut st = state();
        restore_active_profile(&mut st).unwrap();
        assert_eq!(st.active_id, None);
    }

    #[test]
    fn apply_set_binding_and_status() {
        let mut st = state();
        let v = handle_request(&mut st, Method::ApplyProfile, json!({"id":"dota-2"}), 0).unwrap();
        assert_eq!(v["id"], "dota-2");
        assert_eq!(st.active_id.as_deref(), Some("dota-2"));
        handle_request(
            &mut st,
            Method::SetBinding,
            json!({"profile_id":"dota-2","key_id":"kp01","action":{"type":"key","key":"c","modifiers":["ctrl"]}}),
            1,
        )
        .unwrap();
        let s = handle_request(&mut st, Method::GetStatus, json!({}), 2).unwrap();
        assert_eq!(s["active_profile_id"], "dota-2");
        assert_eq!(s["device"]["model"], "v2");
    }

    #[test]
    fn record_submit_and_stop() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        handle_request(
            &mut st,
            Method::StartRecord,
            json!({"key_id":"kp01","timeout_ms":8000}),
            0,
        )
        .unwrap();
        handle_request(
            &mut st,
            Method::SubmitRecord,
            json!({"key":"c","modifiers":["ctrl"]}),
            1,
        )
        .unwrap();
        assert!(!st.recorder.is_active());
        handle_request(&mut st, Method::StartRecord, json!({"key_id":"kp02"}), 2).unwrap();
        let stop = handle_request(&mut st, Method::StopRecord, json!({}), 3).unwrap();
        assert_eq!(stop["cancelled"], true);
    }

    #[test]
    fn get_status_matches_spec_shape() {
        let mut st = state();
        let s = handle_request(&mut st, Method::GetStatus, json!({}), 0).unwrap();
        assert_eq!(s["device"]["present"], true);
        assert_eq!(s["device"]["model"], "v2");
        assert_eq!(s["device"]["vid"], "1532");
        assert_eq!(s["device"]["pid"], "022b");
        assert_eq!(s["openrazer"]["available"], true);
        assert_eq!(s["active_profile_id"], serde_json::Value::Null);
        assert_eq!(s["record"]["active"], false);
        assert_eq!(s["record"]["key_id"], serde_json::Value::Null);
        assert_eq!(s["record"]["deadline_ms"], serde_json::Value::Null);
        assert_eq!(s["permissions"]["uinput"], true);
        assert_eq!(s["permissions"]["evdev"], true);
        assert_eq!(s["grab_conflict"], serde_json::Value::Null);
        let _ = shipped_json("default");
        st.model = Some(DeviceModel::Pro);
        let pro = handle_request(&mut st, Method::GetStatus, json!({}), 1).unwrap();
        assert_eq!(pro["device"]["pid"], "0244");
        st.device_present = false;
        let gone = handle_request(&mut st, Method::GetStatus, json!({}), 2).unwrap();
        assert_eq!(gone["device"]["present"], false);
        assert_eq!(gone["device"]["model"], serde_json::Value::Null);
        assert_eq!(gone["device"]["vid"], serde_json::Value::Null);
        assert_eq!(gone["device"]["pid"], serde_json::Value::Null);
    }

    #[test]
    fn a_profile_exported_from_a_device_imports_on_it_under_a_new_name() {
        let mut st = state();
        let out =
            handle_request(&mut st, Method::ExportProfile, json!({"id": "dota-2"}), 0).unwrap();
        assert_eq!(out["file_name"], "dota-2.venomap.json");
        assert!(
            !user_profile_exists(&st.paths, "dota-2"),
            "exporting a shipped profile copies nothing"
        );
        let file = out["file"].as_str().unwrap().to_owned();
        let v = handle_request(
            &mut st,
            Method::ImportProfile,
            json!({"file": file, "name": "  My Dota  "}),
            1,
        )
        .unwrap();
        assert_eq!(v["id"], "my-dota");
        assert_eq!(st.active_id.as_deref(), Some("my-dota"));
        let saved = read_user_profile(&st.paths, "my-dota").unwrap();
        assert_eq!(saved.name, "My Dota");
        assert_eq!(saved.device_models, vec![DeviceModel::V2]);
        assert_eq!(saved.game, GameId::Custom);
        // Importing again never replaces the first one.
        let again = handle_request(
            &mut st,
            Method::ImportProfile,
            json!({"file": file, "name": ""}),
            2,
        )
        .unwrap();
        assert_ne!(again["id"], "dota-2");
        assert_ne!(again["id"], "my-dota");
        assert_eq!(
            read_user_profile(&st.paths, again["id"].as_str().unwrap())
                .unwrap()
                .name,
            "Dota 2",
            "a blank name keeps the exported one"
        );
    }

    #[test]
    fn a_profile_for_another_device_is_neither_imported_nor_exported() {
        let mut st = state();
        let file = handle_request(&mut st, Method::ExportProfile, json!({"id": "dota-2"}), 0)
            .unwrap()["file"]
            .as_str()
            .unwrap()
            .to_owned();
        st.slot = DeviceModel::NagaV3Pro;
        st.active_id = None;
        let before = custom_profile_ids(&st.paths).unwrap();
        let err = handle_request(
            &mut st,
            Method::ImportProfile,
            json!({"file": file, "name": "Nope"}),
            1,
        )
        .unwrap_err();
        assert_eq!(err, ErrorCode::WrongDevice);
        assert_eq!(
            custom_profile_ids(&st.paths).unwrap(),
            before,
            "nothing written"
        );
        assert_eq!(st.active_id, None, "nothing applied");
        assert_eq!(
            handle_request(&mut st, Method::ExportProfile, json!({"id": "dota-2"}), 2).unwrap_err(),
            ErrorCode::WrongDevice
        );
    }

    fn create(st: &mut DaemonState<RecordingLighting>, name: &str) -> String {
        let v = handle_request(st, Method::CreateProfile, json!({ "name": name }), 0).unwrap();
        v["id"].as_str().unwrap().to_owned()
    }

    fn row_ids(st: &mut DaemonState<RecordingLighting>) -> Vec<String> {
        let v = handle_request(st, Method::ListProfiles, json!({}), 0).unwrap();
        v["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect()
    }

    fn rename(
        st: &mut DaemonState<RecordingLighting>,
        id: &str,
        name: &str,
    ) -> Result<Value, ErrorCode> {
        handle_request(
            st,
            Method::RenameProfile,
            json!({ "id": id, "name": name }),
            0,
        )
    }

    fn row_names(st: &mut DaemonState<RecordingLighting>) -> Vec<String> {
        let v = handle_request(st, Method::ListProfiles, json!({}), 0).unwrap();
        v["profiles"]
            .as_array()
            .unwrap()
            .iter()
            .map(|r| r["name"].as_str().unwrap().to_owned())
            .collect()
    }

    /// What issue #4 asked for: a shipped profile can be given a name of the
    /// user's own, and keeps its id so nothing else moves.
    #[test]
    fn rename_gives_a_shipped_profile_the_users_own_name_and_keeps_its_id() {
        let mut st = state();
        let out = rename(&mut st, "dota-2", "  Dota, my way  ").unwrap();
        assert_eq!(out["id"], "dota-2", "the id never changes");
        assert_eq!(out["name"], "Dota, my way", "the name is trimmed");

        let saved = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(saved.name, "Dota, my way");
        assert_eq!(saved.id, "dota-2");
        assert!(
            saved.shipped_revision.is_none(),
            "a rename is an edit, so the copy stops following the pack"
        );
        assert!(row_names(&mut st).contains(&String::from("Dota, my way")));
        assert_eq!(row_ids(&mut st).len(), SHIPPED_IDS.len());
    }

    #[test]
    fn revert_puts_a_renamed_shipped_profile_back() {
        let mut st = state();
        rename(&mut st, "dota-2", "Dota, my way").unwrap();
        handle_request(&mut st, Method::RevertProfile, json!({ "id": "dota-2" }), 0).unwrap();
        let back = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(back.name, shipped_profile("dota-2").unwrap().name);
    }

    #[test]
    fn rename_works_on_a_custom_profile_and_leaves_its_bindings_alone() {
        let mut st = state();
        let id = create(&mut st, "My Raid Layout");
        let before = read_user_profile(&st.paths, &id).unwrap();
        rename(&mut st, &id, "Raid Night").unwrap();
        let after = read_user_profile(&st.paths, &id).unwrap();
        assert_eq!(after.name, "Raid Night");
        assert_eq!(after.bindings, before.bindings);
        assert_eq!(st.active_id.as_deref(), Some(id.as_str()));
    }

    #[test]
    fn rename_refuses_a_blank_name_and_an_unknown_profile() {
        let mut st = state();
        assert_eq!(
            rename(&mut st, "dota-2", "   ").unwrap_err(),
            ErrorCode::InvalidProfile
        );
        assert_eq!(
            rename(&mut st, "no-such-profile", "Fine").unwrap_err(),
            ErrorCode::NotFound
        );
        let untouched = shipped_profile("dota-2").unwrap();
        assert_eq!(untouched.name, "Dota 2");
    }

    #[test]
    fn create_copies_the_active_profile_under_a_new_name_and_activates_it() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "dota-2"}), 0).unwrap();
        let id = create(&mut st, "My Raid Layout");
        assert_eq!(id, "my-raid-layout");
        assert_eq!(st.active_id.as_deref(), Some("my-raid-layout"));

        let mine = read_user_profile(&st.paths, &id).unwrap();
        let dota = shipped_profile("dota-2").unwrap();
        assert_eq!(mine.name, "My Raid Layout");
        assert_eq!(mine.game, GameId::Custom);
        assert_eq!(
            mine.bindings, dota.bindings,
            "starts as a copy of the source"
        );
        assert_eq!(mine.lighting, dota.lighting);
    }

    #[test]
    fn blank_profile_clears_every_layout() {
        let mut st = state();
        handle_request(
            &mut st,
            Method::CreateProfile,
            json!({"name":"Empty", "blank":true, "copy_from":"diablo-4"}),
            0,
        )
        .unwrap();
        let profile = read_user_profile(&st.paths, "empty").unwrap();
        assert!(profile.bindings.is_empty() && profile.model_bindings.is_empty());
        assert!(profile.setup_note.is_none());
    }

    #[test]
    fn create_with_nothing_applied_copies_the_shipped_default() {
        let mut st = state();
        assert_eq!(st.active_id, None);
        let id = create(&mut st, "Blank Slate");
        let mine = read_user_profile(&st.paths, &id).unwrap();
        let default = shipped_profile("default").unwrap();
        assert_eq!(
            mine.bindings, default.bindings,
            "starts as a copy of the shipped default"
        );
        assert_eq!(mine.game, GameId::Custom);
    }

    #[test]
    fn create_honours_an_explicit_source() {
        let mut st = state();
        let v = handle_request(
            &mut st,
            Method::CreateProfile,
            json!({ "name": "Dota Tweaks", "copy_from": "dota-2" }),
            0,
        )
        .unwrap();
        let mine = read_user_profile(&st.paths, v["id"].as_str().unwrap()).unwrap();
        assert_eq!(mine.bindings, shipped_profile("dota-2").unwrap().bindings);
    }

    #[test]
    fn create_never_collides_with_a_shipped_id_or_an_earlier_custom_one() {
        let mut st = state();
        // "Default" would slug to "default", which the pack owns.
        assert_eq!(create(&mut st, "Default"), "default-2");
        assert_eq!(create(&mut st, "Default"), "default-3");
        assert_eq!(create(&mut st, "Fresh"), "fresh");
        assert_eq!(create(&mut st, "Fresh"), "fresh-2");
    }

    #[test]
    fn create_rejects_a_blank_name() {
        let mut st = state();
        let err = handle_request(&mut st, Method::CreateProfile, json!({ "name": "   " }), 0)
            .unwrap_err();
        assert_eq!(err, ErrorCode::InvalidProfile);
        let err = handle_request(&mut st, Method::CreateProfile, json!({}), 0).unwrap_err();
        assert_eq!(err, ErrorCode::InvalidProfile);
    }

    const UNREADABLE_PROFILE: &str = "{ not a profile";

    fn write_unreadable_profile(st: &DaemonState<RecordingLighting>, id: &str) {
        std::fs::create_dir_all(&st.paths.profiles_dir).unwrap();
        std::fs::write(
            st.paths.profiles_dir.join(format!("{id}.json")),
            UNREADABLE_PROFILE,
        )
        .unwrap();
    }

    #[test]
    fn one_unreadable_profile_file_does_not_hide_the_others() {
        let mut st = state();
        let mine = create(&mut st, "Mine");
        write_unreadable_profile(&st, "broken");
        write_unreadable_profile(&st, "dota-2");
        let ids = row_ids(&mut st);
        assert_eq!(ids.len(), SHIPPED_IDS.len() + 1);
        assert!(ids.contains(&mine));
        assert!(ids.contains(&"dota-2".to_owned()));
        assert!(!ids.contains(&"broken".to_owned()));
    }

    #[test]
    fn next_profile_steps_past_an_unreadable_file() {
        let mut st = state();
        write_unreadable_profile(&st, "broken");
        let last = SHIPPED_IDS[SHIPPED_IDS.len() - 1];
        handle_request(&mut st, Method::ApplyProfile, json!({"id": last}), 0).unwrap();
        let live = switch_profile(&mut st, &ProfileSwitch::Next).unwrap();
        assert_eq!(live, SHIPPED_IDS[0]);
    }

    /// The unreadable file may be a profile from a newer build. A new
    /// profile must not take its id, because that would overwrite it.
    #[test]
    fn a_new_profile_never_takes_the_id_of_an_unreadable_file() {
        let mut st = state();
        write_unreadable_profile(&st, "mine");
        let id = create(&mut st, "Mine");
        assert_ne!(id, "mine");
        let kept = std::fs::read_to_string(st.paths.profiles_dir.join("mine.json")).unwrap();
        assert_eq!(kept, UNREADABLE_PROFILE);
    }

    #[test]
    fn list_shows_custom_profiles_after_the_pack_with_the_right_flags() {
        let mut st = state();
        let id = create(&mut st, "Mine");
        let v = handle_request(&mut st, Method::ListProfiles, json!({}), 0).unwrap();
        let rows = v["profiles"].as_array().unwrap();
        assert_eq!(rows.len(), SHIPPED_IDS.len() + 1);
        let last = &rows[rows.len() - 1];
        assert_eq!(last["id"], id);
        assert_eq!(last["source"], "user");
        assert_eq!(last["can_revert"], false, "nothing shipped to revert to");
        assert_eq!(last["can_delete"], true);
        assert_eq!(last["is_active"], true);
        assert_eq!(
            rows[0]["can_delete"], false,
            "shipped rows cannot be deleted"
        );
    }

    #[test]
    fn the_window_can_say_which_side_plate_is_on_and_it_is_kept() {
        use venomap_core::store::read_side_plate;
        use venomap_core::types::SidePlate;
        let mut st = state();
        // A keypad takes no side plate.
        assert!(handle_request(&mut st, Method::SetSidePlate, json!({"plate": "six"}), 0).is_err());
        st.slot = DeviceModel::NagaV3Pro;
        let reply =
            handle_request(&mut st, Method::SetSidePlate, json!({"plate": "six"}), 1).unwrap();
        assert_eq!(reply["side_plate"], "six");
        assert_eq!(st.side_plate, Some(SidePlate::Six));
        assert_eq!(
            read_side_plate(&st.paths, DeviceModel::NagaV3Pro),
            Some(SidePlate::Six)
        );
        let status = handle_request(&mut st, Method::GetStatus, json!({}), 2).unwrap();
        assert_eq!(status["device"]["side_plate"], "six");
        assert!(
            handle_request(&mut st, Method::SetSidePlate, json!({"plate": "nine"}), 3).is_err(),
            "no such plate"
        );
    }

    #[test]
    fn a_custom_profile_can_be_applied_and_edited_like_any_other() {
        let mut st = state();
        let id = create(&mut st, "Mine");
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "default"}), 0).unwrap();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": id}), 1).unwrap();
        assert_eq!(st.active_id.as_deref(), Some(id.as_str()));
        handle_request(
            &mut st,
            Method::SetBinding,
            json!({
                "profile_id": id,
                "key_id": "kp01",
                "action": { "type": "key", "key": "q", "modifiers": [] }
            }),
            2,
        )
        .unwrap();
        let mine = read_user_profile(&st.paths, &id).unwrap();
        assert_eq!(
            mine.bindings.get(&KeyId::Kp01),
            Some(&Action::Key {
                key: KeyToken::Q,
                modifiers: vec![]
            }),
            "the edit lands on the custom copy"
        );
    }

    #[test]
    fn stick_mode_is_saved_per_profile_and_rotation_once_for_all() {
        use venomap_core::store::{read_active_id, read_stick_rotation};
        let mut st = state();
        st.model = Some(DeviceModel::V2Pro);
        st.engine = RemapEngine::new(DeviceModel::V2Pro);
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "deadlock"}), 0).unwrap();
        handle_request(
            &mut st,
            Method::SetStickMode,
            json!({"profile_id": "deadlock", "mode": "analog_right"}),
            1,
        )
        .unwrap();
        let saved = read_user_profile(&st.paths, "deadlock").unwrap();
        assert_eq!(saved.stick_mode, StickMode::AnalogRight);
        assert_eq!(
            st.engine.stick_mode(),
            StickMode::AnalogRight,
            "applied live"
        );
        assert!(st.engine.binds_stick());
        let other = load_user_copy(&st, "overwatch-2").unwrap();
        assert_eq!(
            other.stick_mode,
            StickMode::Keys8,
            "other profiles keep theirs"
        );

        handle_request(
            &mut st,
            Method::SetStickRotation,
            json!({"degrees": -90}),
            2,
        )
        .unwrap();
        assert_eq!(get_status(&st)["stick"]["rotation_deg"], -90);
        assert_eq!(read_stick_rotation(&st.paths), -90);
        assert_eq!(
            read_active_id(&st.paths, st.slot).unwrap().as_deref(),
            Some("deadlock"),
            "saving the rotation keeps the active profile"
        );
        for bad in [json!({"degrees": 10}), json!({"degrees": 195}), json!({})] {
            assert_eq!(
                handle_request(&mut st, Method::SetStickRotation, bad, 3).unwrap_err(),
                ErrorCode::InvalidProfile
            );
        }
        assert_eq!(
            read_stick_rotation(&st.paths),
            -90,
            "a refused value changes nothing"
        );
        assert_eq!(
            handle_request(
                &mut st,
                Method::SetStickMode,
                json!({"profile_id": "deadlock", "mode": "sideways"}),
                4,
            )
            .unwrap_err(),
            ErrorCode::InvalidProfile
        );
    }

    #[test]
    fn an_edit_on_the_v2_pro_changes_its_own_layout_and_leaves_the_shared_one() {
        let mut st = state();
        st.model = Some(DeviceModel::V2Pro);
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "deadlock"}), 0).unwrap();
        let bind = |st: &mut DaemonState<_>, key_id: &str, key: &str| {
            handle_request(
                st,
                Method::SetBinding,
                json!({
                    "profile_id": "deadlock",
                    "key_id": key_id,
                    "action": { "type": "key", "key": key, "modifiers": [] }
                }),
                1,
            )
            .unwrap();
        };
        bind(&mut st, "kp12", "h");
        let shipped = shipped_profile("deadlock").unwrap();
        let mine = read_user_profile(&st.paths, "deadlock").unwrap();
        let h = Action::Key {
            key: KeyToken::H,
            modifiers: vec![],
        };
        assert_eq!(
            mine.model_bindings[&DeviceModel::V2Pro].get(&KeyId::Kp12),
            Some(&h)
        );
        assert_eq!(
            mine.bindings, shipped.bindings,
            "the V2 layout is untouched"
        );

        handle_request(
            &mut st,
            Method::ClearBinding,
            json!({"profile_id": "deadlock", "key_id": "stick_click"}),
            2,
        )
        .unwrap();
        let mine = read_user_profile(&st.paths, "deadlock").unwrap();
        assert!(!mine.model_bindings[&DeviceModel::V2Pro].contains_key(&KeyId::StickClick));

        // On a V2 the same edit goes to the shared layout.
        st.model = Some(DeviceModel::V2);
        bind(&mut st, "kp12", "j");
        let mine = read_user_profile(&st.paths, "deadlock").unwrap();
        assert_eq!(
            mine.bindings.get(&KeyId::Kp12),
            Some(&Action::Key {
                key: KeyToken::J,
                modifiers: vec![]
            })
        );
        assert_eq!(
            mine.model_bindings[&DeviceModel::V2Pro].get(&KeyId::Kp12),
            Some(&h)
        );
    }

    #[test]
    fn delete_removes_a_custom_profile_and_falls_back_when_it_was_active() {
        let mut st = state();
        let id = create(&mut st, "Mine");
        assert_eq!(st.active_id.as_deref(), Some(id.as_str()));
        let v = handle_request(&mut st, Method::DeleteProfile, json!({"id": id}), 0).unwrap();
        assert_eq!(
            v["active_id"], "default",
            "the pad is never left with nothing"
        );
        assert_eq!(st.active_id.as_deref(), Some("default"));
        assert!(!row_ids(&mut st).contains(&id));
    }

    #[test]
    fn delete_of_an_inactive_custom_profile_leaves_the_active_one_alone() {
        let mut st = state();
        let doomed = create(&mut st, "Doomed");
        let keeper = create(&mut st, "Keeper");
        assert_eq!(st.active_id.as_deref(), Some(keeper.as_str()));
        handle_request(&mut st, Method::DeleteProfile, json!({"id": doomed}), 0).unwrap();
        assert_eq!(st.active_id.as_deref(), Some(keeper.as_str()));
    }

    #[test]
    fn delete_refuses_shipped_profiles_and_unknown_ids() {
        let mut st = state();
        for id in SHIPPED_IDS {
            let err =
                handle_request(&mut st, Method::DeleteProfile, json!({"id": id}), 0).unwrap_err();
            assert_eq!(err, ErrorCode::InvalidProfile, "{id} must not be deletable");
        }
        let err =
            handle_request(&mut st, Method::DeleteProfile, json!({"id": "nope"}), 0).unwrap_err();
        assert_eq!(err, ErrorCode::NotFound);
    }

    #[test]
    fn list_profiles_shipped_order_and_user_source() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "default"}), 0).unwrap();
        let v = handle_request(&mut st, Method::ListProfiles, json!({}), 1).unwrap();
        let rows = v["profiles"].as_array().unwrap();
        let ids: Vec<&str> = rows.iter().map(|r| r["id"].as_str().unwrap()).collect();
        assert_eq!(ids, SHIPPED_IDS.to_vec());
        assert_eq!(rows[0]["source"], "user");
        assert_eq!(rows[0]["is_active"], true);
        assert_eq!(rows[0]["can_revert"], true);
        assert_eq!(rows[1]["source"], "shipped");
        assert_eq!(rows[1]["can_revert"], true);
        assert_eq!(rows[1]["is_active"], false);
    }

    #[test]
    fn unknown_key_and_missing_profile() {
        use venomap_core::error::ErrorCode;
        let mut st = state();
        let err = handle_request(
            &mut st,
            Method::SetBinding,
            json!({"profile_id":"dota-2","key_id":"kp99","action":{"type":"key","key":"c","modifiers":[]}}),
            0,
        )
        .unwrap_err();
        assert_eq!(err, ErrorCode::UnknownKey);
        let err = handle_request(
            &mut st,
            Method::ClearBinding,
            json!({"profile_id":"no-such-profile","key_id":"kp01"}),
            1,
        )
        .unwrap_err();
        assert_eq!(err, ErrorCode::NotFound);
        let err =
            handle_request(&mut st, Method::ApplyProfile, json!({"id":"nope"}), 2).unwrap_err();
        assert_eq!(err, ErrorCode::NotFound);
    }

    #[test]
    fn lighting_error_does_not_fail_apply() {
        let mut st = state();
        st.lighting.available = false;
        let v = handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        assert_eq!(v["id"], "default");
        assert!(!st.openrazer_available);
    }

    #[test]
    fn lighting_sync_is_reported_and_set() {
        struct SyncLighting(Option<bool>);
        impl LightingClient for SyncLighting {
            fn apply(&mut self, _lighting: &Lighting) -> Result<(), ErrorCode> {
                Ok(())
            }
            fn available(&self) -> bool {
                true
            }
            fn lighting_sync(&self) -> Option<bool> {
                self.0
            }
            fn set_lighting_sync(&mut self, on: bool) -> Result<(), ErrorCode> {
                self.0 = Some(on);
                Ok(())
            }
        }
        let ready = state();
        let mut st = DaemonState {
            lighting: SyncLighting(Some(true)),
            slot: ready.slot,
            paths: ready.paths,
            engine: ready.engine,
            recorder: ready.recorder,
            active_id: ready.active_id,
            device_present: ready.device_present,
            model: ready.model,
            usb_pid: ready.usb_pid,
            openrazer_available: ready.openrazer_available,
            evdev_ok: ready.evdev_ok,
            uinput_ok: ready.uinput_ok,
            grab_conflict: ready.grab_conflict,
            stick_rotation_deg: ready.stick_rotation_deg,
            side_plate: ready.side_plate,
            battery: ready.battery,
            dpi: ready.dpi,
        };
        let status = handle_request(&mut st, Method::GetStatus, json!({}), 0).unwrap();
        assert_eq!(status["openrazer"]["sync"], true);
        let v = handle_request(
            &mut st,
            Method::SetLightingSync,
            json!({"enabled": false}),
            1,
        )
        .unwrap();
        assert_eq!(v["sync"], false);
        assert_eq!(st.lighting.0, Some(false));
        assert_eq!(
            venomap_core::store::read_lighting_sync(&st.paths),
            Some(false),
            "kept, to put back on the next start"
        );
        assert!(handle_request(&mut st, Method::SetLightingSync, json!({}), 2).is_err());
    }

    #[test]
    fn sync_is_unknown_without_openrazer() {
        let mut st = state();
        let status = handle_request(&mut st, Method::GetStatus, json!({}), 0).unwrap();
        assert!(status["openrazer"]["sync"].is_null());
        assert!(handle_request(
            &mut st,
            Method::SetLightingSync,
            json!({"enabled": false}),
            1
        )
        .is_err());
    }

    #[test]
    fn lighting_error_does_not_drop_device_or_latch_if_backend_still_up() {
        struct PeerFrontendLighting;
        impl LightingClient for PeerFrontendLighting {
            fn apply(&mut self, _lighting: &Lighting) -> Result<(), ErrorCode> {
                Err(ErrorCode::Lighting)
            }
            fn available(&self) -> bool {
                true
            }
        }
        let ready = state();
        let mut st = DaemonState {
            slot: DeviceModel::V2,
            lighting: PeerFrontendLighting,
            device_present: true,
            usb_pid: None,
            openrazer_available: true,
            paths: ready.paths,
            engine: ready.engine,
            recorder: ready.recorder,
            active_id: None,
            model: Some(DeviceModel::V2),
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            stick_rotation_deg: 0,
            side_plate: None,
            battery: None,
            dpi: Default::default(),
        };
        let v = handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        assert_eq!(v["id"], "default");
        assert!(st.device_present);
        assert!(st.openrazer_available);
        let status = handle_request(&mut st, Method::GetStatus, json!({}), 1).unwrap();
        assert_eq!(status["device"]["present"], true);
        assert_eq!(status["openrazer"]["available"], true);
    }

    #[test]
    fn stop_record_without_session_is_ok() {
        let mut st = state();
        let stop = handle_request(&mut st, Method::StopRecord, json!({}), 0).unwrap();
        assert_eq!(stop["cancelled"], false);
    }

    #[test]
    fn start_record_result_includes_timeout_ms() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        let started = handle_request(
            &mut st,
            Method::StartRecord,
            json!({"key_id":"kp01","timeout_ms":8000}),
            100,
        )
        .unwrap();
        assert_eq!(started["key_id"], "kp01");
        assert_eq!(started["timeout_ms"], 8000);
        let s = handle_request(&mut st, Method::GetStatus, json!({}), 101).unwrap();
        assert_eq!(s["record"]["active"], true);
        assert_eq!(s["record"]["key_id"], "kp01");
        assert_eq!(s["record"]["deadline_ms"], 8100);
    }

    #[test]
    fn revert_show_quit_and_set_lighting() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        handle_request(
            &mut st,
            Method::SetLighting,
            json!({"profile_id":"default","lighting":{"effect":"spectrum","brightness":60}}),
            1,
        )
        .unwrap();
        let reverted =
            handle_request(&mut st, Method::RevertProfile, json!({"id":"default"}), 2).unwrap();
        assert_eq!(reverted["id"], "default");
        let shown = handle_request(&mut st, Method::ShowWindow, json!({}), 3).unwrap();
        assert_eq!(shown, json!({}));
        let quit = handle_request(&mut st, Method::QuitDaemon, json!({}), 4).unwrap();
        assert_eq!(quit["stopping"], true);
    }

    #[test]
    fn revert_puts_the_shipped_dpi_and_polling_rate_back_on_the_mouse() {
        let mut st = naga_state();
        let apply = json!({ "id": "naga-default" });
        handle_request(&mut st, Method::ApplyProfile, apply, 0).unwrap();
        let shipped_hz = st.lighting.poll_hz;
        let performance = json!({ "dpi_stages": [400, 25000], "active_stage": 1, "poll_hz": 500 });
        handle_request(
            &mut st,
            Method::SetPerformance,
            json!({ "profile_id": "naga-default", "performance": performance }),
            0,
        )
        .unwrap();
        assert_eq!(st.lighting.poll_hz, Some(500));
        assert_ne!(shipped_hz, Some(500));
        st.dpi.changed = None;
        let revert = json!({ "id": "naga-default" });
        handle_request(&mut st, Method::RevertProfile, revert, 0).unwrap();
        assert_eq!(st.lighting.dpi, Some(1800));
        assert_eq!(st.lighting.poll_hz, shipped_hz);
        assert_eq!(st.dpi.changed, Some((1800, 1)), "the window is told");
    }

    fn kp01_output(st: &mut DaemonState<RecordingLighting>) -> Vec<u16> {
        use venomap_core::remap::{Clock, Emitted, RawEvent};
        struct Still;
        impl Clock for Still {
            fn now_ms(&self) -> u64 {
                0
            }
            fn sleep_ms(&mut self, _ms: u64) {}
        }
        let mut out: Vec<Emitted> = Vec::new();
        let down = RawEvent {
            vid: USB_VID_RAZER,
            pid: venomap_core::constants::USB_PID_TARTARUS_V2,
            ev_type: venomap_core::keymap::EV_KEY,
            code: 2,
            value: 1,
        };
        st.engine.handle(down, &mut out, &mut Still);
        out.iter().map(|e| e.code).collect()
    }

    #[test]
    fn a_profile_change_that_cannot_be_saved_changes_nothing() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        handle_request(
            &mut st,
            Method::SetBinding,
            json!({"profile_id":"dota-2","key_id":"kp01","action":{"type":"key","key":"c","modifiers":[]}}),
            0,
        )
        .unwrap();
        std::fs::remove_file(&st.paths.state_file).unwrap();
        std::fs::create_dir(&st.paths.state_file).unwrap();
        assert_eq!(
            handle_request(&mut st, Method::ApplyProfile, json!({"id":"dota-2"}), 0),
            Err(ErrorCode::Io)
        );
        assert_eq!(st.active_id.as_deref(), Some("default"));
        assert_eq!(kp01_output(&mut st), vec![2], "the old layout still plays");
    }

    #[test]
    fn a_device_whose_profile_file_is_gone_comes_back_on_its_default() {
        let mut st = state();
        handle_request(&mut st, Method::CreateProfile, json!({"name":"Mine"}), 0).unwrap();
        delete_user_profile(&st.paths, "mine").unwrap();
        assert_eq!(activate_or_default(&mut st, "mine").unwrap(), "default");
        assert_eq!(
            read_active_id(&st.paths, st.slot).unwrap().as_deref(),
            Some("default")
        );
    }

    #[test]
    fn a_recording_goes_to_the_profile_it_started_on_or_nowhere() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        let start = json!({"profile_id":"default","key_id":"kp01"});
        handle_request(&mut st, Method::StartRecord, start, 0).unwrap();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"dota-2"}), 0).unwrap();
        let before = read_user_profile(&st.paths, "dota-2").unwrap();
        let key = json!({"key":"c","modifiers":["ctrl"]});
        assert_eq!(
            handle_request(&mut st, Method::SubmitRecord, key.clone(), 1),
            Err(ErrorCode::NotFound)
        );
        let after = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(before.bindings, after.bindings);

        // The window asked while the device was already on another profile.
        let start = json!({"profile_id":"default","key_id":"kp01"});
        handle_request(&mut st, Method::StartRecord, start, 2).unwrap();
        let recorded = handle_request(&mut st, Method::SubmitRecord, key, 3).unwrap();
        assert_eq!(recorded["profile_id"], "default");
        let default = read_user_profile(&st.paths, "default").unwrap();
        assert!(default.bindings.contains_key(&KeyId::Kp01));
        let after = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(before.bindings, after.bindings);
    }

    #[test]
    fn submit_record_without_session_is_not_found() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        let err = handle_request(
            &mut st,
            Method::SubmitRecord,
            json!({"key":"a","modifiers":[]}),
            1,
        )
        .unwrap_err();
        assert_eq!(err, ErrorCode::NotFound);
    }

    #[test]
    fn submit_record_persists_user_binding() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id":"default"}), 0).unwrap();
        handle_request(
            &mut st,
            Method::StartRecord,
            json!({"key_id":"kp01","timeout_ms":8000}),
            0,
        )
        .unwrap();
        handle_request(
            &mut st,
            Method::SubmitRecord,
            json!({"key":"c","modifiers":["ctrl"]}),
            1,
        )
        .unwrap();
        let profile = read_user_profile(&st.paths, "default").unwrap();
        assert!(matches!(
            profile.bindings.get(&KeyId::Kp01),
            Some(Action::Key { key: KeyToken::C, modifiers }) if modifiers == &[Modifier::Ctrl]
        ));
    }

    #[test]
    fn next_profile_steps_in_list_order_and_wraps() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "default"}), 0).unwrap();
        let second = SHIPPED_IDS[1];
        assert_eq!(
            switch_profile(&mut st, &ProfileSwitch::Next).unwrap(),
            second
        );
        assert_eq!(st.active_id.as_deref(), Some(second));

        let last = SHIPPED_IDS[SHIPPED_IDS.len() - 1];
        handle_request(&mut st, Method::ApplyProfile, json!({"id": last}), 0).unwrap();
        switch_profile(&mut st, &ProfileSwitch::Next).unwrap();
        assert_eq!(
            st.active_id.as_deref(),
            Some("default"),
            "wraps to the first"
        );
    }

    #[test]
    fn next_profile_reaches_custom_profiles_after_the_shipped_ones() {
        let mut st = state();
        let last = SHIPPED_IDS[SHIPPED_IDS.len() - 1];
        handle_request(&mut st, Method::ApplyProfile, json!({"id": last}), 0).unwrap();
        handle_request(&mut st, Method::CreateProfile, json!({"name": "Mine"}), 0).unwrap();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": last}), 0).unwrap();
        switch_profile(&mut st, &ProfileSwitch::Next).unwrap();
        assert_eq!(st.active_id.as_deref(), Some("mine"));
        switch_profile(&mut st, &ProfileSwitch::Next).unwrap();
        assert_eq!(st.active_id.as_deref(), Some("default"));
    }

    #[test]
    fn switch_to_a_named_profile_activates_it_and_an_unknown_one_is_refused() {
        let mut st = state();
        assert_eq!(
            switch_profile(&mut st, &ProfileSwitch::To("dota-2".into())).unwrap(),
            "dota-2"
        );
        assert_eq!(st.active_id.as_deref(), Some("dota-2"));
        assert_eq!(
            switch_profile(&mut st, &ProfileSwitch::To("nope".into())).unwrap_err(),
            ErrorCode::NotFound
        );
        assert_eq!(
            st.active_id.as_deref(),
            Some("dota-2"),
            "a failed switch changes nothing"
        );
    }

    #[test]
    fn with_nothing_applied_next_starts_at_the_first_profile() {
        let mut st = state();
        switch_profile(&mut st, &ProfileSwitch::Next).unwrap();
        assert_eq!(st.active_id.as_deref(), Some(SHIPPED_IDS[0]));
    }

    #[test]
    fn applying_a_shipped_profile_marks_the_copy_and_editing_it_clears_the_mark() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "dota-2"}), 0).unwrap();
        let fresh = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(
            fresh.shipped_revision.as_deref(),
            Some(
                venomap_core::store::content_revision(shipped_json("dota-2").unwrap().as_bytes())
                    .as_str()
            ),
            "an untouched copy tracks the pack, so a better layout can reach it"
        );

        handle_request(
            &mut st,
            Method::SetBinding,
            json!({"profile_id":"dota-2","key_id":"kp01","action":{"type":"key","key":"c","modifiers":[]}}),
            1,
        )
        .unwrap();
        let edited = read_user_profile(&st.paths, "dota-2").unwrap();
        assert_eq!(
            edited.shipped_revision, None,
            "an edited profile must never be replaced by a pack update"
        );

        handle_request(&mut st, Method::RevertProfile, json!({"id": "dota-2"}), 2).unwrap();
        let reverted = read_user_profile(&st.paths, "dota-2").unwrap();
        assert!(
            reverted.shipped_revision.is_some(),
            "reverting puts the copy back under the pack's care"
        );
    }

    #[test]
    fn a_custom_profile_never_follows_the_pack() {
        let mut st = state();
        handle_request(&mut st, Method::ApplyProfile, json!({"id": "dota-2"}), 0).unwrap();
        let id = create(&mut st, "My Own");
        let mine = read_user_profile(&st.paths, &id).unwrap();
        assert_eq!(
            mine.shipped_revision, None,
            "a copy made by the user is theirs, not the pack's"
        );
    }
}
