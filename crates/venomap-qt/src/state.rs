use crate::client::{FixPermissionsOutcome, Outgoing};
use crate::keys::{
    capture_window_key, submit_record_key_params, submit_record_mouse_params, KeyCapture, KeyTarget,
};
use crate::theme;
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use tokio::sync::mpsc;
use venomap_core::constants::{
    HOLD_REPEAT_RATE_DEFAULT_MS, MACRO_MAX_DELAY_MS, MACRO_MAX_STEPS, RECORD_TIMEOUT_MS,
    STICK_ROTATION_MAX_DEG,
};
use venomap_core::constants::{MAX_DPI_STAGES, MIN_DPI};
use venomap_core::devices::{Caps, DeviceKind};
use venomap_core::error::ErrorCode;
use venomap_core::exchange;
use venomap_core::ipc::{EventMethod, Method, WireError};
use venomap_core::pack;
use venomap_core::paths::Paths;
use venomap_core::store;
use venomap_core::types::{
    Action, DeviceModel, Edge, KeyId, KeyToken, Lighting, LightingEffect, MacroKind, MacroStep,
    Modifier, MouseTarget, Performance, Profile, ScrollDir, SidePlate, StickMode, Zone,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Phase {
    Connecting,
    Running,
    FailedStart,
}

/// Which panel the centre column shows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Tab {
    #[default]
    Keys,
    /// DPI stages and polling rate, for a device that has them.
    Performance,
    Lighting,
}

/// One supported device as the daemon lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DeviceRow {
    pub model: DeviceModel,
    pub name: String,
    pub present: bool,
    /// The charge of a connected wireless device, when OpenRazer can read it.
    pub battery: Option<venomap_core::types::Battery>,
}

#[derive(Debug, Clone)]
pub struct ProfileRow {
    pub id: String,
    pub name: String,
    pub is_active: bool,
    pub can_revert: bool,
    /// True for a profile the user made. Shipped profiles can be reverted
    /// but never deleted; custom ones are the reverse.
    pub can_delete: bool,
    /// The profile's lighting colour, resolved once when the list refreshes so
    /// the sidebar never reads a file while drawing.
    pub color: Option<[u8; 3]>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Banner {
    Starting,
    CouldNotStart(String),
    NoDevice,
    Permission,
    Disconnect,
    GrabConflict { name: Option<String> },
    UnplugAfterFix,
    SignOut,
    Other(String),
}

/// What the window was showing when it sent a request. An answer can come
/// after the user has moved on, and must not be taken for the new view's.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct View {
    /// Counts the changes of shown device.
    device: u64,
    /// Counts the changes of profile, lighting zone or device.
    selection: u64,
}

#[derive(Debug, Clone)]
pub enum Message {
    /// The menu's Start at login switch was clicked.
    StartAtLoginToggle,
    /// Starting at login is now on or off, as the desktop's entry says.
    StartAtLoginSet(bool),
    /// The menu's Sync lighting switch was clicked.
    LightingSyncToggle,
    /// The desktop's palette, at start and each time the colour scheme
    /// changes.
    SystemPalette(theme::SystemColors),
    ChooseTheme(theme::Appearance),
    DaemonStarting,
    DaemonFailed(String),
    DaemonConnected,
    DaemonStopping,
    IpcResponse {
        method: Option<Method>,
        /// The view the request was sent from, if it is known.
        view: Option<View>,
        ok: bool,
        result: Option<Value>,
        error: Option<WireError>,
    },
    IpcEvent {
        method: EventMethod,
        params: Value,
    },
    SelectProfile(String),
    SelectKey(KeyId),
    Record,
    StopRecord,
    /// The wheel was turned in the window while recording.
    RecordScroll(ScrollDir),
    ClearBinding,
    ComboChanged(String),
    /// The combo box gained or lost focus.
    ComboFocusChanged(bool),
    /// A key pressed in the window. `token` is the key it binds to, if any;
    /// `target` is the text box it was typed into, if one has focus.
    ComboKey {
        token: Option<KeyToken>,
        modifiers: Vec<Modifier>,
        escape: bool,
        target: KeyTarget,
    },
    HoldRepeat(bool),
    MousePick(MouseTarget),
    /// Binds the selected key to one key that the combo box cannot type,
    /// such as a bare Shift.
    KeyPick(KeyToken),
    AddMacroStep,
    DeleteMacroStep(usize),
    MacroDelay(usize, String),
    LightingEffect(EffectChoice),
    LightingBrightness(u8),
    LightingColor(usize, u8),
    /// Sets how the active profile reads the thumbstick.
    StickModePick(StickChoice),
    /// Moves the rotation slider; sent to the daemon on release.
    StickRotationChanged(i32),
    StickRotationReleased,
    /// Says which side plate is on the mouse.
    SidePlatePick(SidePlate),
    RevertProfile,
    FixPermissions,
    FixPermissionsDone(FixPermissionsOutcome),
    Quit,
    CloseRequested,
    SelectTab(Tab),
    ToggleMenu,
    HoverKey(Option<KeyId>),
    LightingPreset([u8; 3]),
    /// Opens the inline name box at the bottom of the profile list.
    StartNewProfile,
    StartBlankProfile,
    UndoBinding,
    ResolvePending(String),
    NewProfileNameChanged(String),
    /// Opens the rename box on the profile with this id.
    StartRenameProfile(String),
    RenameProfileNameChanged(String),
    SubmitRenameProfile,
    CancelRenameProfile,
    /// Creates the profile from the typed name, as a copy of the selected one.
    SubmitNewProfile,
    CancelNewProfile,
    /// A profile file the user picked to import onto the shown device.
    ImportFile(std::path::PathBuf),
    ImportNameChanged(String),
    /// Imports the picked file under the typed name.
    SubmitImport,
    CancelImport,
    /// Saves the profile with this id, as used on the shown device, to the
    /// file the user picked.
    ExportProfile {
        id: String,
        path: std::path::PathBuf,
    },
    DeleteProfile(String),
    /// Binds the selected key to step to the next profile.
    NextProfilePick,
    /// Binds the selected key to jump to one profile.
    SwitchProfilePick(ProfileChoice),
    /// Shows and edits another device.
    SelectDevice(DeviceModel),
    /// Picks the lighting zone the Lighting tab edits.
    ZonePick(Zone),
    /// A DPI stage's box changed.
    DpiText(usize, String),
    /// Makes a DPI stage the one the profile starts on.
    DpiActiveStage(usize),
    DpiAddStage,
    DpiRemoveStage(usize),
    PollRatePick(u16),
    /// Sends the DPI stages and polling rate as edited to the device.
    PerformanceApply,
    /// Drops the edits and goes back to what the profile holds.
    PerformanceDiscard,
    /// Binds the selected key to a DPI or scroll mode action.
    DeviceActionPick(Action),
    /// The clutch DPI box changed.
    ClutchTextChanged(String),
}

/// What the window has to do after a message, beyond showing the new state.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Task {
    None,
    /// Close the window process.
    Quit,
    /// Hide the window; the daemon keeps running in the tray.
    HideWindow,
    /// Bring the window back and to the front.
    ShowWindow,
    /// Ask for the system password and repair device permissions.
    FixPermissions,
    /// Turn starting at login on or off.
    SetStartAtLogin(bool),
    SaveTheme(theme::Appearance),
}

impl Task {
    pub fn none() -> Self {
        Task::None
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CloseAction {
    HideToTray,
    ExitUi,
}

pub fn close_action(wayland: bool) -> CloseAction {
    if wayland {
        CloseAction::ExitUi
    } else {
        CloseAction::HideToTray
    }
}

pub fn session_is_wayland() -> bool {
    std::env::var_os("WAYLAND_DISPLAY").is_some()
}

/// A profile file picked for import, and the name it will be imported as.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportDraft {
    pub file: String,
    pub name: String,
}

pub struct BindingEdit {
    pub profile: String,
    pub key: KeyId,
    pub before: Option<Action>,
    pub after: Option<Action>,
}

pub struct App {
    pub blank_profile: bool,
    pub undo: Option<BindingEdit>,
    pub edit_number: u64,
    /// Navigation to resume after the user resolves a performance draft.
    pub pending: Option<Message>,
    pub saving_before_switch: bool,
    pub ipc_tx: Option<mpsc::UnboundedSender<Outgoing>>,
    pub phase: Phase,
    pub profiles: Vec<ProfileRow>,
    pub active_profile_id: Option<String>,
    pub selected_profile_id: Option<String>,
    pub device_present: bool,
    pub ever_present: bool,
    pub model: Option<DeviceModel>,
    /// The device this window shows and edits. Every request names it, and
    /// events about other devices are left alone. Learnt from the first
    /// status the daemon sends: the first connected device.
    pub device: Option<DeviceModel>,
    /// Every supported device and whether it is connected, for the picker.
    pub devices: Vec<DeviceRow>,
    /// Set once the user picks a device. Until then the window follows the
    /// connected device when the one it shows is unplugged.
    pub device_picked: bool,
    /// The zone the Lighting tab edits, on a device lit in zones.
    pub zone: Option<Zone>,
    /// The selected profile's DPI stages and polling rate, as edited. Edits
    /// stay in the window until Apply sends them.
    pub performance: Option<Performance>,
    /// The DPI stages and polling rate the profile holds, which Discard goes
    /// back to.
    pub performance_saved: Option<Performance>,
    /// The profile the edited stages belong to, so a reload of the same
    /// profile keeps unapplied edits and another profile drops them.
    pub performance_profile: Option<String>,
    /// The DPI boxes as typed, so a half-typed number is not thrown away.
    pub dpi_texts: Vec<String>,
    /// The device's DPI and stage now, as the daemon last reported them.
    pub dpi_now: Option<(u16, usize)>,
    /// The clutch DPI box as typed.
    pub clutch_text: String,
    pub openrazer: bool,
    /// Whether OpenRazer copies lighting set on one device to all of them;
    /// `None` while there is no OpenRazer to ask.
    pub lighting_sync: Option<bool>,
    pub evdev_ok: bool,
    pub uinput_ok: bool,
    pub grab_conflict: Option<String>,
    pub bindings: BTreeMap<KeyId, Action>,
    pub lighting: Lighting,
    /// The active profile's in-game setup step, shown while no key is
    /// selected. Most profiles have none.
    pub setup_note: Option<String>,
    pub selected_key: Option<KeyId>,
    pub combo_text: String,
    pub combo_focused: bool,
    pub recording: bool,
    /// Which view is on screen now, to tell late answers by.
    pub view: View,
    pub after_fix_permissions: bool,
    pub last_error: Option<String>,
    pub hidden: bool,
    pub tab: Tab,
    pub menu_open: bool,
    /// Keep the desktop palette current even when a fixed theme is selected.
    pub colors: theme::Colors,
    pub appearance: theme::Appearance,
    pub desktop: theme::SystemColors,
    /// Whether Venomap starts at login for this user.
    pub start_at_login: bool,
    pub hovered_key: Option<KeyId>,
    pub lighting_saved: bool,
    /// Lighting changes sent and not yet answered. While any are, a profile
    /// reloaded from disk may hold an older colour than the one being
    /// dragged, so the window keeps its own; reading it back made the
    /// sliders jump.
    pub lighting_in_flight: u32,
    /// The same, for DPI stages and polling rate: a reply to "160" must not
    /// overwrite "1600" typed since.
    pub performance_in_flight: u32,
    /// `Some` while the inline name box at the bottom of the profile list is
    /// open; the text is what has been typed so far.
    pub new_profile_name: Option<String>,
    /// A picked profile file that fits the shown device, waiting for the
    /// user to name it. `None` when no import is under way.
    pub import_draft: Option<ImportDraft>,
    /// Where the profile being exported is to be saved, until the daemon
    /// sends it.
    pub pending_export: Option<std::path::PathBuf>,
    /// The profile being renamed and the name typed so far. `None` when no
    /// rename box is open.
    pub renaming_profile: Option<(String, String)>,
    /// How the active profile reads the thumbstick.
    pub stick_mode: StickMode,
    /// How far the stick is turned, the same for every profile.
    pub stick_rotation_deg: i32,
    /// The side plate on the shown mouse, on one that takes plates: as the
    /// daemon last heard from the mouse, or as picked here.
    pub side_plate: Option<SidePlate>,
}

impl Default for App {
    fn default() -> Self {
        Self {
            blank_profile: false,
            undo: None,
            edit_number: 0,
            pending: None,
            saving_before_switch: false,
            ipc_tx: None,
            phase: Phase::Connecting,
            profiles: Vec::new(),
            active_profile_id: None,
            selected_profile_id: None,
            device_present: false,
            ever_present: false,
            model: None,
            device: None,
            devices: Vec::new(),
            device_picked: false,
            zone: None,
            performance: None,
            performance_saved: None,
            performance_profile: None,
            dpi_texts: Vec::new(),
            dpi_now: None,
            clutch_text: String::new(),
            openrazer: false,
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            bindings: BTreeMap::new(),
            lighting: Lighting {
                effect: LightingEffect::None,
                brightness: theme::DEFAULT_BRIGHTNESS,
                color: None,
            },
            setup_note: None,
            selected_key: None,
            combo_text: String::new(),
            combo_focused: false,
            recording: false,
            view: View::default(),
            after_fix_permissions: false,
            last_error: None,
            hidden: false,
            tab: Tab::default(),
            menu_open: false,
            colors: theme::Colors::default(),
            appearance: theme::Appearance::default(),
            desktop: theme::SystemColors::DESIGN,
            start_at_login: false,
            lighting_sync: None,
            hovered_key: None,
            lighting_saved: false,
            lighting_in_flight: 0,
            performance_in_flight: 0,
            new_profile_name: None,
            import_draft: None,
            pending_export: None,
            renaming_profile: None,
            stick_mode: StickMode::default(),
            stick_rotation_deg: 0,
            side_plate: None,
        }
    }
}

impl App {
    pub fn update(&mut self, message: Message) -> Task {
        if matches!(message, Message::SelectDevice(model) if self.device == Some(model)) {
            self.device_picked = true;
            return Task::none();
        }
        // A navigation request can replace the draft, even when Performance is hidden.
        if matches!(message, Message::SubmitNewProfile)
            && self
                .new_profile_name
                .as_deref()
                .is_none_or(|name| name.trim().is_empty())
        {
            return Task::none();
        }
        if self.performance_unapplied()
            && matches!(
                &message,
                Message::SelectProfile(_)
                    | Message::SelectDevice(_)
                    | Message::SubmitNewProfile
                    | Message::SubmitImport
                    | Message::RevertProfile
                    | Message::DeleteProfile(_)
                    | Message::CloseRequested
                    | Message::Quit
            )
        {
            if self.pending.is_some() {
                return Task::none();
            }
            self.cancel_recording();
            self.menu_open = false;
            self.pending = Some(message);
            return Task::none();
        }
        match message {
            Message::ResolvePending(choice) => {
                if self.saving_before_switch {
                    return Task::none();
                }
                let Some(next) = self.pending.take() else {
                    return Task::none();
                };
                match choice.as_str() {
                    "discard" => {
                        let _ = self.update(Message::PerformanceDiscard);
                        self.update(next)
                    }
                    "apply"
                        if self.phase == Phase::Running
                            && self.ipc_tx.as_ref().is_some_and(|tx| !tx.is_closed())
                            && self.profile_id().is_some() =>
                    {
                        self.pending = Some(next);
                        self.saving_before_switch = true;
                        self.send_performance();
                        Task::none()
                    }
                    _ => Task::none(),
                }
            }
            Message::UndoBinding => {
                if let Some(edit) = self.undo.take() {
                    if self.profile_id().as_ref() == Some(&edit.profile)
                        && self.bindings.get(&edit.key) == edit.after.as_ref()
                    {
                        self.write_binding(edit.key, edit.before);
                    }
                }
                Task::none()
            }
            Message::DaemonStarting => {
                self.saving_before_switch = false;
                self.pending = None;
                self.phase = Phase::Connecting;
                Task::none()
            }
            Message::DaemonFailed(message) => {
                self.saving_before_switch = false;
                self.pending = None;
                self.phase = Phase::FailedStart;
                self.last_error = Some(message);
                Task::none()
            }
            Message::DaemonConnected => {
                self.phase = Phase::Running;
                self.forget_in_flight();
                self.send(Method::GetStatus, json!({}));
                self.send(Method::ListProfiles, json!({}));
                self.send(Method::ListDevices, json!({}));
                Task::none()
            }
            Message::DaemonStopping => Task::Quit,
            Message::IpcResponse {
                method,
                view,
                ok,
                result,
                error,
            } => {
                let view = view.unwrap_or(self.view);
                if view.device != self.view.device && !method.is_some_and(concerns_every_device) {
                    return Task::none();
                }
                let same_selection = view.selection == self.view.selection;
                match method {
                    _ if !same_selection => {}
                    Some(Method::SetLighting | Method::SetZoneLighting) => {
                        self.lighting_in_flight = self.lighting_in_flight.saturating_sub(1);
                    }
                    Some(Method::SetPerformance) => {
                        self.performance_in_flight = self.performance_in_flight.saturating_sub(1);
                    }
                    _ => {}
                }
                if same_selection
                    && method == Some(Method::SetPerformance)
                    && self.saving_before_switch
                    && self.performance_in_flight == 0
                {
                    self.saving_before_switch = false;
                    let next = self.pending.take();
                    if ok {
                        self.performance_saved = self.performance.clone();
                        self.reset_dpi_texts();
                        if let Some(next) = next {
                            return self.update(next);
                        }
                    }
                }
                if !ok {
                    if matches!(method, Some(Method::SetBinding | Method::ClearBinding)) {
                        self.undo = None;
                    }
                    if matches!(method, Some(Method::SetLighting | Method::SetZoneLighting)) {
                        self.lighting_saved = false;
                    }
                    if method == Some(Method::ExportProfile) {
                        self.pending_export = None;
                    }
                    if let Some(err) = error {
                        self.apply_error(err.code, Some(err.message));
                    }
                    return Task::none();
                }
                if let Some(result) = result {
                    if same_selection || !method.is_some_and(answers_with_profile) {
                        self.handle_result(method, result);
                    } else {
                        // Another profile or zone was picked since. Showing
                        // this one would undo that; ask what is live now.
                        self.send(Method::ListProfiles, json!({}));
                        self.send(Method::GetStatus, json!({}));
                    }
                }
                Task::none()
            }
            Message::IpcEvent { method, params } => self.handle_event(method, params),
            Message::SelectProfile(id) => {
                self.cancel_recording();
                self.forget_in_flight();
                self.lighting_saved = false;
                self.combo_focused = false;
                self.selected_profile_id = Some(id.clone());
                self.send(Method::ApplyProfile, json!({ "id": id }));
                Task::none()
            }
            Message::SelectKey(id) => {
                self.selected_key = Some(id);
                self.combo_focused = false;
                self.clutch_text = match self.selected_action() {
                    Some(Action::DpiClutch { dpi }) => dpi.to_string(),
                    _ => String::new(),
                };
                Task::none()
            }
            Message::SelectDevice(model) => {
                self.device_picked = true;
                self.switch_device(model);
                Task::none()
            }
            Message::ZonePick(zone) => {
                self.forget_in_flight();
                self.zone = Some(zone);
                if let Some(id) = self.profile_id() {
                    self.load_profile(&id);
                }
                Task::none()
            }
            Message::DpiText(stage, typed) => {
                let max = self.dpi_max();
                if let Some(slot) = self.dpi_texts.get_mut(stage) {
                    *slot = typed.clone();
                }
                if let (Some(performance), Ok(dpi)) =
                    (self.performance.as_mut(), typed.trim().parse::<u16>())
                {
                    if (MIN_DPI..=max).contains(&dpi) && stage < performance.dpi_stages.len() {
                        performance.dpi_stages[stage] = dpi;
                    }
                }
                Task::none()
            }
            Message::DpiActiveStage(stage) => {
                if let Some(performance) = self.performance.as_mut() {
                    if stage < performance.dpi_stages.len() {
                        performance.active_stage = stage;
                    }
                }
                Task::none()
            }
            Message::DpiAddStage => {
                let max = self.dpi_max();
                if let Some(performance) = self.performance.as_mut() {
                    if performance.dpi_stages.len() < MAX_DPI_STAGES {
                        let last = performance.dpi_stages.last().copied().unwrap_or(800);
                        let next = last.saturating_add(800).min(max);
                        performance.dpi_stages.push(next);
                        self.dpi_texts.push(next.to_string());
                    }
                }
                Task::none()
            }
            Message::DpiRemoveStage(stage) => {
                if let Some(performance) = self.performance.as_mut() {
                    if performance.dpi_stages.len() > 1 && stage < performance.dpi_stages.len() {
                        performance.dpi_stages.remove(stage);
                        if stage < self.dpi_texts.len() {
                            self.dpi_texts.remove(stage);
                        }
                        let last = performance.dpi_stages.len() - 1;
                        if performance.active_stage > stage || performance.active_stage > last {
                            performance.active_stage = performance.active_stage.saturating_sub(1);
                        }
                    }
                }
                Task::none()
            }
            Message::PollRatePick(hz) => {
                if let Some(performance) = self.performance.as_mut() {
                    performance.poll_hz = hz;
                }
                Task::none()
            }
            Message::PerformanceApply => {
                if self.performance_unapplied() {
                    self.send_performance();
                    self.performance_saved = self.performance.clone();
                    self.reset_dpi_texts();
                }
                Task::none()
            }
            Message::PerformanceDiscard => {
                self.performance = self.performance_saved.clone();
                self.reset_dpi_texts();
                Task::none()
            }
            Message::DeviceActionPick(action) => {
                self.apply_action(action);
                Task::none()
            }
            Message::ClutchTextChanged(typed) => {
                self.clutch_text = typed.clone();
                if let Ok(dpi) = typed.trim().parse::<u16>() {
                    if (MIN_DPI..=self.dpi_max()).contains(&dpi) {
                        self.apply_action(Action::DpiClutch { dpi });
                    }
                }
                Task::none()
            }
            Message::Record => {
                if let Some(key_id) = self.selected_key {
                    let mut params = json!({ "key_id": key_id, "timeout_ms": RECORD_TIMEOUT_MS });
                    if let Some(id) = self.profile_id() {
                        params["profile_id"] = json!(id);
                    }
                    self.send(Method::StartRecord, params);
                    self.recording = true;
                }
                Task::none()
            }
            Message::StopRecord => {
                self.send(Method::StopRecord, json!({}));
                self.recording = false;
                Task::none()
            }
            Message::RecordScroll(scroll) => {
                // One flick turns the wheel many notches; the first is it.
                if self.recording {
                    let target = MouseTarget::Scroll { scroll };
                    self.send(Method::SubmitRecord, submit_record_mouse_params(&target));
                    self.recording = false;
                }
                Task::none()
            }
            Message::ClearBinding => {
                if let Some(key) = self.selected_key {
                    self.edit_binding(key, None);
                }
                Task::none()
            }
            Message::ComboChanged(text) => {
                self.combo_text = text;
                Task::none()
            }
            Message::ComboFocusChanged(focused) => {
                self.combo_focused = focused;
                Task::none()
            }
            Message::ComboKey {
                token,
                modifiers,
                escape,
                target,
            } => {
                // Escape in a profile name box closes it. Any other key there
                // is typing, not a binding, and must never reach the combo
                // capture below.
                match target {
                    KeyTarget::NewProfile => {
                        if escape {
                            self.new_profile_name = None;
                        }
                        return Task::none();
                    }
                    KeyTarget::RenameProfile => {
                        if escape {
                            self.renaming_profile = None;
                        }
                        return Task::none();
                    }
                    KeyTarget::Combo | KeyTarget::Window => {}
                }
                if !self.recording {
                    self.combo_focused = target == KeyTarget::Combo;
                }
                self.apply_captured_key(token, modifiers, self.combo_focused);
                Task::none()
            }
            Message::HoldRepeat(enabled) => {
                if let Some(action) = self.selected_action() {
                    let next = if enabled {
                        match action {
                            Action::HoldRepeat { .. } => action,
                            Action::Key { .. } => Action::HoldRepeat {
                                inner: Box::new(action),
                                rate_ms: HOLD_REPEAT_RATE_DEFAULT_MS,
                            },
                            _ => action,
                        }
                    } else if let Action::HoldRepeat { inner, .. } = action {
                        *inner
                    } else {
                        action
                    };
                    self.apply_action(next);
                }
                Task::none()
            }
            Message::MousePick(target) => {
                if self.recording {
                    self.send(Method::SubmitRecord, submit_record_mouse_params(&target));
                    self.recording = false;
                } else {
                    self.apply_action(Action::Mouse { target });
                }
                Task::none()
            }
            Message::KeyPick(key) => {
                if self.recording {
                    self.send(Method::SubmitRecord, submit_record_key_params(key, &[]));
                    self.recording = false;
                } else {
                    self.apply_action(Action::Key {
                        key,
                        modifiers: vec![],
                    });
                }
                Task::none()
            }
            Message::AddMacroStep => {
                let mut steps = match self.selected_action() {
                    Some(Action::Macro { steps }) => steps,
                    _ => Vec::new(),
                };
                if steps.len() < MACRO_MAX_STEPS {
                    steps.push(MacroStep {
                        kind: MacroKind::Key {
                            key: KeyToken::A,
                            modifiers: vec![],
                        },
                        edge: Edge::Tap,
                        delay_ms: 0,
                    });
                    self.apply_action(Action::Macro { steps });
                }
                Task::none()
            }
            Message::DeleteMacroStep(index) => {
                if let Some(Action::Macro { mut steps }) = self.selected_action() {
                    if index < steps.len() {
                        steps.remove(index);
                    }
                    if steps.is_empty() {
                        return self.update(Message::ClearBinding);
                    } else {
                        self.apply_action(Action::Macro { steps });
                    }
                }
                Task::none()
            }
            Message::MacroDelay(index, text) => {
                if let Some(Action::Macro { mut steps }) = self.selected_action() {
                    if let Some(step) = steps.get_mut(index) {
                        let parsed = text.parse::<u32>().unwrap_or(step.delay_ms);
                        step.delay_ms = parsed.min(MACRO_MAX_DELAY_MS);
                    }
                    self.apply_action(Action::Macro { steps });
                }
                Task::none()
            }
            Message::LightingEffect(choice) => {
                let effect = choice.0;
                self.lighting.effect = effect;
                if uses_color(effect) && self.lighting.color.is_none() {
                    self.lighting.color = Some(theme::DEFAULT_LIGHT_COLOR);
                }
                self.send_lighting();
                self.lighting_saved = true;
                Task::none()
            }
            Message::LightingBrightness(value) => {
                self.lighting.brightness = value.min(theme::BRIGHTNESS_MAX);
                self.send_lighting();
                self.lighting_saved = true;
                Task::none()
            }
            Message::LightingColor(channel, value) => {
                let mut rgb = self.lighting.color.unwrap_or(theme::DEFAULT_LIGHT_COLOR);
                if channel < 3 {
                    rgb[channel] = value;
                }
                self.lighting.color = Some(rgb);
                self.send_lighting();
                self.lighting_saved = true;
                Task::none()
            }
            Message::StickModePick(StickChoice(mode)) => {
                self.stick_mode = mode;
                if let Some(id) = self.profile_id() {
                    self.send(
                        Method::SetStickMode,
                        json!({ "profile_id": id, "mode": mode }),
                    );
                }
                Task::none()
            }
            Message::StickRotationChanged(degrees) => {
                self.stick_rotation_deg =
                    degrees.clamp(-STICK_ROTATION_MAX_DEG, STICK_ROTATION_MAX_DEG);
                Task::none()
            }
            Message::SidePlatePick(plate) => {
                self.side_plate = Some(plate);
                self.send(Method::SetSidePlate, json!({ "plate": plate }));
                Task::none()
            }
            Message::StickRotationReleased => {
                self.send(
                    Method::SetStickRotation,
                    json!({ "degrees": self.stick_rotation_deg }),
                );
                Task::none()
            }
            Message::RevertProfile => {
                self.undo = None;
                if let Some(id) = self.profile_id() {
                    self.send(Method::RevertProfile, json!({ "id": id }));
                }
                Task::none()
            }
            Message::FixPermissions => {
                self.menu_open = false;
                Task::FixPermissions
            }
            Message::FixPermissionsDone(outcome) => {
                match outcome {
                    FixPermissionsOutcome::Success => {
                        self.after_fix_permissions = true;
                        self.send(Method::GetStatus, json!({}));
                    }
                    FixPermissionsOutcome::Cancelled | FixPermissionsOutcome::Failed => {}
                }
                Task::none()
            }
            Message::StartAtLoginToggle => Task::SetStartAtLogin(!self.start_at_login),
            Message::SystemPalette(system) => {
                self.desktop = system;
                self.colors = self.appearance.colors(system);
                Task::none()
            }
            Message::ChooseTheme(mode) => {
                self.appearance = mode;
                self.colors = mode.colors(self.desktop);
                Task::SaveTheme(mode)
            }
            Message::StartAtLoginSet(on) => {
                self.start_at_login = on;
                Task::none()
            }
            Message::LightingSyncToggle => {
                // The switch moves when the daemon says it took.
                if let Some(on) = self.lighting_sync {
                    self.send(Method::SetLightingSync, json!({ "enabled": !on }));
                }
                Task::none()
            }
            Message::Quit => {
                self.menu_open = false;
                self.send(Method::QuitDaemon, json!({}));
                Task::Quit
            }
            Message::CloseRequested => {
                self.hidden = true;
                match close_action(session_is_wayland()) {
                    CloseAction::HideToTray => Task::HideWindow,
                    CloseAction::ExitUi => Task::Quit,
                }
            }
            Message::SelectTab(tab) => {
                self.tab = tab;
                self.menu_open = false;
                Task::none()
            }
            Message::ToggleMenu => {
                self.menu_open = !self.menu_open;
                Task::none()
            }
            Message::HoverKey(id) => {
                self.hovered_key = id;
                Task::none()
            }
            Message::LightingPreset(rgb) => {
                self.lighting.color = Some(rgb);
                self.send_lighting();
                self.lighting_saved = true;
                Task::none()
            }
            Message::StartNewProfile | Message::StartBlankProfile => {
                self.blank_profile = matches!(message, Message::StartBlankProfile);
                self.menu_open = false;
                self.new_profile_name = Some(String::new());
                Task::none()
            }
            Message::NewProfileNameChanged(text) => {
                if self.new_profile_name.is_some() {
                    self.new_profile_name = Some(text);
                }
                Task::none()
            }
            Message::SubmitNewProfile => {
                // Leave the box open until the user enters a name.
                let Some(name) = self.new_profile_name.as_deref() else {
                    return Task::none();
                };
                let name = name.trim();
                if name.is_empty() {
                    return Task::none();
                }
                let mut params = json!({ "name": name });
                if let Some(source) = self.profile_id() {
                    params["copy_from"] = json!(source);
                }
                if self.blank_profile {
                    params["blank"] = json!(true);
                }
                self.send(Method::CreateProfile, params);
                self.new_profile_name = None;
                Task::none()
            }
            Message::CancelNewProfile => {
                self.new_profile_name = None;
                Task::none()
            }
            Message::ImportFile(path) => {
                self.menu_open = false;
                self.new_profile_name = None;
                self.import_draft = None;
                let Some(device) = self.shown_model() else {
                    return Task::none();
                };
                // Checked here as well as by the daemon, so a file for
                // another device is refused before the user names it.
                match std::fs::read_to_string(&path) {
                    Err(_) => self.last_error = Some(String::from(theme::IMPORT_UNREADABLE)),
                    Ok(file) => match exchange::parse_import(&file, device) {
                        Err(err) => self.last_error = Some(err.message()),
                        Ok(profile) => {
                            self.last_error = None;
                            self.import_draft = Some(ImportDraft {
                                file,
                                name: profile.name,
                            });
                        }
                    },
                }
                Task::none()
            }
            Message::ImportNameChanged(text) => {
                if let Some(draft) = &mut self.import_draft {
                    draft.name = text;
                }
                Task::none()
            }
            Message::SubmitImport => {
                // Like a new profile, a blank name keeps the box open.
                let Some(draft) = &self.import_draft else {
                    return Task::none();
                };
                let name = draft.name.trim();
                if name.is_empty() {
                    return Task::none();
                }
                let params = json!({ "file": draft.file, "name": name });
                self.import_draft = None;
                self.send(Method::ImportProfile, params);
                Task::none()
            }
            Message::CancelImport => {
                self.import_draft = None;
                Task::none()
            }
            Message::ExportProfile { id, path } => {
                self.pending_export = Some(path);
                self.send(Method::ExportProfile, json!({ "id": id }));
                Task::none()
            }
            Message::StartRenameProfile(id) => {
                self.menu_open = false;
                let current = self
                    .profiles
                    .iter()
                    .find(|row| row.id == id)
                    .map(|row| row.name.clone())
                    .unwrap_or_default();
                self.renaming_profile = Some((id, current));
                Task::none()
            }
            Message::RenameProfileNameChanged(text) => {
                if let Some((_, name)) = self.renaming_profile.as_mut() {
                    *name = text;
                }
                Task::none()
            }
            Message::SubmitRenameProfile => {
                // A blank name is a no-op, not an error: the box stays open
                // so the user can type one, the same as creating a profile.
                let Some((id, name)) = self.renaming_profile.as_ref() else {
                    return Task::none();
                };
                let name = name.trim();
                if name.is_empty() {
                    return Task::none();
                }
                self.send(Method::RenameProfile, json!({ "id": id, "name": name }));
                self.renaming_profile = None;
                Task::none()
            }
            Message::CancelRenameProfile => {
                self.renaming_profile = None;
                Task::none()
            }
            Message::DeleteProfile(id) => {
                self.send(Method::DeleteProfile, json!({ "id": id }));
                Task::none()
            }
            Message::NextProfilePick => {
                self.apply_action(Action::NextProfile);
                Task::none()
            }
            Message::SwitchProfilePick(choice) => {
                self.apply_action(Action::SwitchProfile { profile: choice.id });
                Task::none()
            }
        }
    }

    pub fn banner(&self) -> Option<Banner> {
        if self.hidden {
            return None;
        }
        match self.phase {
            Phase::Connecting => Some(Banner::Starting),
            Phase::FailedStart => Some(Banner::CouldNotStart(
                self.last_error.clone().unwrap_or_else(|| {
                    theme::could_not_start_message(theme::START_REASON_TRAY_DID_NOT_START)
                }),
            )),
            Phase::Running => {
                if let Some(stored) = &self.grab_conflict {
                    Some(Banner::GrabConflict {
                        name: grab_conflict_name(stored),
                    })
                } else if !self.evdev_ok || !self.uinput_ok {
                    if self.after_fix_permissions && !self.evdev_ok {
                        Some(Banner::SignOut)
                    } else if self.after_fix_permissions {
                        Some(Banner::UnplugAfterFix)
                    } else {
                        Some(Banner::Permission)
                    }
                } else if !self.device_present {
                    if self.after_fix_permissions {
                        Some(Banner::UnplugAfterFix)
                    } else if self.ever_present {
                        Some(Banner::Disconnect)
                    } else {
                        Some(Banner::NoDevice)
                    }
                } else {
                    self.last_error
                        .as_ref()
                        .map(|msg| Banner::Other(msg.clone()))
                }
            }
        }
    }

    /// The name of the active profile, read from the profile rows rather than
    /// from the id, so the status bar shows what the sidebar shows.
    pub fn active_profile_name(&self) -> Option<&str> {
        let id = self.active_profile_id.as_deref()?;
        self.profiles
            .iter()
            .find(|row| row.id == id)
            .map(|row| row.name.as_str())
    }

    /// The status bar text. A lighting write wins over the profile name,
    /// because it is the more recent thing the user did.
    pub fn status_line(&self) -> String {
        if self.lighting_saved {
            return String::from(theme::STATUS_LIGHTING_SAVED);
        }
        match self.active_profile_name() {
            Some(name) => format!("{name}{}", theme::STATUS_APPLIED_SUFFIX),
            None => String::from(theme::STATUS_READY),
        }
    }

    /// The header pill text. A present device with an unknown model reads as
    /// absent, because we cannot name the pad we are drawing.
    pub fn device_pill_text(&self) -> &'static str {
        if !self.device_present {
            return theme::DEVICE_NOT_CONNECTED;
        }
        match self.model {
            Some(DeviceModel::V2) => theme::DEVICE_CONNECTED_V2,
            Some(DeviceModel::Pro) => theme::DEVICE_CONNECTED_PRO,
            Some(DeviceModel::V2Pro) => theme::DEVICE_CONNECTED_V2_PRO,
            Some(DeviceModel::NagaLeftHanded) => theme::DEVICE_CONNECTED_NAGA_LEFT_HANDED,
            Some(DeviceModel::ProClickV2) => theme::DEVICE_CONNECTED_PRO_CLICK_V2,
            Some(DeviceModel::NagaV3Pro) => theme::DEVICE_CONNECTED_NAGA_V3_PRO,
            None => theme::DEVICE_NOT_CONNECTED,
        }
    }

    pub fn selected_action(&self) -> Option<Action> {
        self.selected_key
            .and_then(|id| self.bindings.get(&id).cloned())
    }

    /// Every profile the switch-profile picker can jump to, in list order.
    pub fn profile_choices(&self) -> Vec<ProfileChoice> {
        self.profiles
            .iter()
            .map(|row| ProfileChoice {
                id: row.id.clone(),
                name: row.name.clone(),
            })
            .collect()
    }

    /// The picker's current value: the profile the selected key jumps to,
    /// when it is a switch key and that profile still exists.
    pub fn switch_target_choice(&self) -> Option<ProfileChoice> {
        let Some(Action::SwitchProfile { profile }) = self.selected_action() else {
            return None;
        };
        self.profile_choices()
            .into_iter()
            .find(|choice| choice.id == profile)
    }

    pub fn profile_id(&self) -> Option<String> {
        self.active_profile_id
            .clone()
            .or_else(|| self.selected_profile_id.clone())
    }

    pub fn keypad_faded(&self) -> bool {
        self.ever_present && !self.device_present
    }

    pub fn lighting_footer_message(&self) -> Option<&'static str> {
        if self.phase != Phase::Running {
            return None;
        }
        if self.openrazer {
            None
        } else {
            Some(ErrorCode::Lighting.user_message())
        }
    }

    fn send(&self, method: Method, params: Value) {
        if let Some(tx) = &self.ipc_tx {
            let params = with_device(params, self.device);
            let _ = tx.send(Outgoing {
                method,
                params,
                view: self.view,
            });
        }
    }

    fn apply_captured_key(
        &mut self,
        token: Option<KeyToken>,
        mods: Vec<Modifier>,
        combo_focused: bool,
    ) {
        match capture_window_key(self.recording, combo_focused, token, mods) {
            KeyCapture::SubmitRecord { key, modifiers } => {
                self.send(
                    Method::SubmitRecord,
                    submit_record_key_params(key, &modifiers),
                );
                self.recording = false;
                self.combo_text.clear();
            }
            KeyCapture::SetBinding { key, modifiers } => {
                self.combo_text.clear();
                self.apply_action(Action::Key { key, modifiers });
            }
            KeyCapture::Ignore => {}
        }
    }

    fn apply_action(&mut self, action: Action) {
        if let Some(key) = self.selected_key {
            self.edit_binding(key, Some(action));
        }
    }

    fn remember_binding(&mut self, key: KeyId, after: Option<Action>) {
        let before = self.bindings.get(&key).cloned();
        if before != after {
            self.edit_number += 1;
            self.undo = self.profile_id().map(|profile| BindingEdit {
                profile,
                key,
                before,
                after,
            });
        }
    }

    fn edit_binding(&mut self, key: KeyId, action: Option<Action>) {
        self.remember_binding(key, action.clone());
        self.write_binding(key, action);
    }

    fn write_binding(&mut self, key: KeyId, action: Option<Action>) {
        let Some(profile_id) = self.profile_id() else {
            return;
        };
        let mut params = json!({"profile_id": profile_id, "key_id": key});
        if let Some(action) = action {
            params["action"] = json!(action);
            self.bindings.insert(key, action);
            self.send(Method::SetBinding, params);
        } else {
            self.bindings.remove(&key);
            self.send(Method::ClearBinding, params);
        }
    }

    /// Ends a recording before the window leaves the profile or device it is
    /// for, so the next key pressed there is not taken as the answer.
    fn cancel_recording(&mut self) {
        if self.recording {
            self.send(Method::StopRecord, json!({}));
            self.recording = false;
        }
    }

    /// Takes a recorded binding into the keys on screen, if they are the
    /// keys of the profile it was recorded for.
    fn take_recorded(&mut self, result: &Value) {
        self.recording = false;
        let profile_id = result.get("profile_id").and_then(Value::as_str);
        if profile_id.is_some() && profile_id != self.profile_id().as_deref() {
            return;
        }
        let key_id = result
            .get("key_id")
            .and_then(|v| serde_json::from_value::<KeyId>(v.clone()).ok());
        let action = result
            .get("action")
            .and_then(|v| serde_json::from_value::<Action>(v.clone()).ok());
        if let (Some(key_id), Some(action)) = (key_id, action) {
            self.remember_binding(key_id, Some(action.clone()));
            self.bindings.insert(key_id, action);
        }
    }

    /// Stops waiting on answers to earlier edits: the window is now showing
    /// something else (another profile, zone or device), or the daemon
    /// restarted and will not answer them.
    fn forget_in_flight(&mut self) {
        self.undo = None;
        self.pending = None;
        self.saving_before_switch = false;
        self.view.selection += 1;
        self.lighting_in_flight = 0;
        self.performance_in_flight = 0;
    }

    fn send_lighting(&mut self) {
        if self.ipc_tx.is_some() && self.profile_id().is_some() {
            self.lighting_in_flight += 1;
        }
        if let Some(profile_id) = self.profile_id() {
            match self.zone {
                Some(zone) => self.send(
                    Method::SetZoneLighting,
                    json!({
                        "profile_id": profile_id,
                        "zone": zone,
                        "lighting": self.lighting,
                    }),
                ),
                None => self.send(
                    Method::SetLighting,
                    json!({
                        "profile_id": profile_id,
                        "lighting": self.lighting,
                    }),
                ),
            }
        }
    }

    fn handle_result(&mut self, method: Option<Method>, result: Value) {
        match method {
            Some(Method::GetStatus) | None => {
                if result.get("device").is_some() {
                    self.apply_status(&result);
                }
                if result.get("profiles").is_some() {
                    self.apply_profiles(&result);
                }
            }
            Some(Method::ListProfiles) => self.apply_profiles(&result),
            Some(Method::ListDevices) => self.apply_devices(&result),
            Some(Method::ApplyProfile)
            | Some(Method::RevertProfile)
            | Some(Method::CreateProfile)
            | Some(Method::ImportProfile)
            | Some(Method::SetBinding)
            | Some(Method::SetStickMode)
            | Some(Method::ClearBinding)
            | Some(Method::SetLighting)
            | Some(Method::SetZoneLighting)
            | Some(Method::SetPerformance) => {
                if let Some(id) = result.get("id").and_then(Value::as_str) {
                    self.active_profile_id = Some(id.to_string());
                    self.selected_profile_id = Some(id.to_string());
                    self.load_profile(id);
                }
                self.send(Method::ListProfiles, json!({}));
                self.send(Method::GetStatus, json!({}));
            }
            Some(Method::DeleteProfile) => {
                // The daemon reports what is active now: unchanged if the
                // deleted profile was not the live one, the fallback if it was.
                if let Some(id) = result.get("active_id").and_then(Value::as_str) {
                    self.active_profile_id = Some(id.to_string());
                    self.selected_profile_id = Some(id.to_string());
                    self.load_profile(id);
                }
                self.selected_key = None;
                self.send(Method::ListProfiles, json!({}));
                self.send(Method::GetStatus, json!({}));
            }
            Some(Method::SetLightingSync) => {
                if let Some(on) = result.get("sync").and_then(Value::as_bool) {
                    self.lighting_sync = Some(on);
                }
            }
            Some(Method::ExportProfile) => {
                let file = result.get("file").and_then(Value::as_str);
                if let (Some(path), Some(file)) = (self.pending_export.take(), file) {
                    if std::fs::write(&path, file).is_err() {
                        self.last_error = Some(String::from(theme::EXPORT_UNWRITABLE));
                    }
                }
            }
            Some(Method::StartRecord) => {
                self.recording = true;
            }
            Some(Method::StopRecord) => {
                self.recording = false;
            }
            Some(Method::SubmitRecord) => self.take_recorded(&result),
            _ => {}
        }
    }

    fn handle_event(&mut self, method: EventMethod, params: Value) -> Task {
        // Any device coming or going changes the picker, whichever it is.
        if method == EventMethod::DeviceChanged {
            self.send(Method::ListDevices, json!({}));
        }
        if !event_is_for(&params, self.device) {
            return Task::none();
        }
        match method {
            EventMethod::DeviceChanged => {
                self.apply_device(&params);
                Task::none()
            }
            EventMethod::Recorded => {
                self.take_recorded(&params);
                Task::none()
            }
            EventMethod::RecordCancelled => {
                self.recording = false;
                Task::none()
            }
            EventMethod::Error => {
                if let Ok(code) = serde_json::from_value::<ErrorCode>(
                    params.get("code").cloned().unwrap_or(Value::Null),
                ) {
                    let message = params
                        .get("message")
                        .and_then(Value::as_str)
                        .map(str::to_owned);
                    self.apply_error(code, message);
                }
                Task::none()
            }
            EventMethod::ProfileApplied => {
                if let Some(id) = params.get("id").and_then(Value::as_str) {
                    // The daemon can switch profile without a click: on a
                    // profile key, or when the device comes back. The
                    // highlighted row follows it.
                    self.active_profile_id = Some(id.to_string());
                    self.selected_profile_id = Some(id.to_string());
                    self.load_profile(id);
                }
                self.send(Method::ListProfiles, json!({}));
                Task::none()
            }
            EventMethod::ProfilesChanged => {
                self.send(Method::ListProfiles, json!({}));
                Task::none()
            }
            EventMethod::FocusWindow => self.show_window(),
            EventMethod::DaemonStopping => Task::Quit,
            EventMethod::DpiChanged => {
                let dpi = params.get("dpi").and_then(Value::as_u64);
                let stage = params.get("stage").and_then(Value::as_u64);
                if let (Some(dpi), Some(stage)) = (dpi, stage) {
                    self.dpi_now = Some((dpi as u16, stage as usize));
                }
                Task::none()
            }
        }
    }

    fn show_window(&mut self) -> Task {
        self.hidden = false;
        Task::ShowWindow
    }

    fn apply_status(&mut self, result: &Value) {
        if let Some(device) = result.get("device") {
            self.apply_device(device);
        }
        self.openrazer = result
            .get("openrazer")
            .and_then(|v| v.get("available"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.lighting_sync = result
            .get("openrazer")
            .and_then(|v| v.get("sync"))
            .and_then(Value::as_bool);
        if let Some(id) = result.get("active_profile_id").and_then(Value::as_str) {
            self.active_profile_id = Some(id.to_string());
            self.selected_profile_id = Some(id.to_string());
            self.load_profile(id);
        }
        if let Some(degrees) = result
            .get("stick")
            .and_then(|v| v.get("rotation_deg"))
            .and_then(Value::as_i64)
        {
            self.stick_rotation_deg = degrees as i32;
        }
        let dpi = result.get("dpi");
        let value = dpi.and_then(|v| v.get("value")).and_then(Value::as_u64);
        let stage = dpi.and_then(|v| v.get("stage")).and_then(Value::as_u64);
        self.dpi_now = match (value, stage) {
            (Some(value), Some(stage)) => Some((value as u16, stage as usize)),
            _ => None,
        };
        self.recording = result
            .get("record")
            .and_then(|v| v.get("active"))
            .and_then(Value::as_bool)
            .unwrap_or(false);
        self.uinput_ok = result
            .get("permissions")
            .and_then(|v| v.get("uinput"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.evdev_ok = result
            .get("permissions")
            .and_then(|v| v.get("evdev"))
            .and_then(Value::as_bool)
            .unwrap_or(true);
        self.grab_conflict = match result.get("grab_conflict") {
            Some(Value::String(name)) => Some(name.clone()),
            _ => None,
        };
        if self.device_present && self.evdev_ok && self.uinput_ok {
            self.after_fix_permissions = false;
        }
    }

    fn apply_device(&mut self, device: &Value) {
        if self.device.is_none() {
            self.device = device
                .get("slot")
                .and_then(|v| serde_json::from_value::<DeviceModel>(v.clone()).ok());
        }
        self.device_present = device
            .get("present")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        if self.device_present {
            self.ever_present = true;
        }
        if let Some(plate) = device.get("side_plate") {
            self.side_plate = serde_json::from_value(plate.clone()).ok();
        }
        let model = device
            .get("model")
            .and_then(|v| serde_json::from_value::<DeviceModel>(v.clone()).ok());
        let changed = model != self.model;
        self.model = model;
        // A profile can carry its own layout for one model, so the keys to
        // show change with the pad.
        if changed {
            if let Some(id) = self.active_profile_id.clone() {
                self.load_profile(&id);
            }
        }
    }

    fn apply_profiles(&mut self, result: &Value) {
        #[derive(Deserialize)]
        struct Row {
            id: String,
            name: String,
            is_active: bool,
            can_revert: bool,
            // Older daemons do not send this; a missing flag means "not
            // deletable", which is the safe reading.
            #[serde(default)]
            can_delete: bool,
        }
        let rows: Vec<Row> = result
            .get("profiles")
            .and_then(|v| serde_json::from_value(v.clone()).ok())
            .unwrap_or_default();
        let mut ids: Vec<String> = rows.iter().map(|r| r.id.clone()).collect();
        ids = venomap_core::labels::profile_row_order(&ids);
        let mut by_id: BTreeMap<String, Row> =
            rows.into_iter().map(|r| (r.id.clone(), r)).collect();
        self.profiles = ids
            .into_iter()
            .filter_map(|id| by_id.remove(&id))
            .map(|r| ProfileRow {
                color: read_profile(&r.id).and_then(|profile| profile.lighting.color),
                id: r.id,
                name: r.name,
                is_active: r.is_active,
                can_revert: r.can_revert,
                can_delete: r.can_delete,
            })
            .collect();
    }

    fn load_profile(&mut self, id: &str) {
        if self
            .performance_profile
            .as_deref()
            .is_some_and(|old| old != id)
        {
            self.pending = None;
            self.saving_before_switch = false;
            self.undo = None;
        }
        if let Some(profile) = read_profile(id) {
            self.bindings = profile.layout(self.shown_model()).clone();
            let zones = self.caps().map(|caps| caps.zones).unwrap_or(&[]);
            if self.zone.is_none_or(|zone| !zones.contains(&zone)) {
                self.zone = zones.first().copied();
            }
            // Edits still on their way to the daemon are newer than the
            // file, so they stay as the window has them.
            if self.lighting_in_flight == 0 {
                self.lighting = match self.zone {
                    Some(zone) => profile.zone_lighting(zone).clone(),
                    None => profile.lighting.clone(),
                };
            }
            if self.performance_in_flight == 0 {
                let saved = match self.caps().and_then(|caps| caps.dpi_max) {
                    Some(_) => Some(profile.performance.clone().unwrap_or_default()),
                    None => None,
                };
                self.take_saved_performance(id, saved);
            }
            self.setup_note = profile.setup_note;
            self.stick_mode = profile.stick_mode;
        }
    }

    /// The model whose keys the window shows: the connected one, or the
    /// shown device's own while it is unplugged.
    pub fn shown_model(&self) -> Option<DeviceModel> {
        self.model.or(self.device)
    }

    pub fn caps(&self) -> Option<Caps> {
        self.shown_model().map(|model| model.spec().caps)
    }

    pub fn shows_mouse(&self) -> bool {
        self.shown_model()
            .is_some_and(|model| model.spec().kind == DeviceKind::Mouse)
    }

    pub fn dpi_max(&self) -> u16 {
        self.caps()
            .and_then(|caps| caps.dpi_max)
            .unwrap_or(venomap_core::constants::MAX_DPI)
    }

    /// Whether the shown device has keys to remap. A mouse set up only for
    /// lighting and performance (the Pro Click V2) has none, and so no Keys
    /// tab and no key inspector.
    pub fn shows_keys(&self) -> bool {
        self.shown_model()
            .is_none_or(|model| model.spec().has_keys())
    }

    /// The tab on screen: the chosen one if the shown device has it, else
    /// its first.
    pub fn shown_tab(&self) -> Tab {
        let tabs = self.tabs();
        if tabs.iter().any(|(tab, _)| *tab == self.tab) {
            self.tab
        } else {
            tabs.first().map_or(Tab::Keys, |(tab, _)| *tab)
        }
    }

    /// The tabs the shown device has, in strip order.
    pub fn tabs(&self) -> Vec<(Tab, &'static str)> {
        let mut tabs = Vec::new();
        if self.shows_keys() {
            tabs.push((Tab::Keys, theme::TAB_KEYS));
        }
        if self.caps().is_some_and(|caps| caps.dpi_max.is_some()) {
            tabs.push((Tab::Performance, theme::TAB_PERFORMANCE));
        }
        tabs.push((Tab::Lighting, theme::TAB_LIGHTING));
        tabs
    }

    /// Takes the DPI stages and polling rate profile `id` holds on disk.
    /// Unapplied edits to that same profile survive (a lighting change
    /// rewrites the file); another profile's are dropped.
    fn take_saved_performance(&mut self, id: &str, saved: Option<Performance>) {
        let editing =
            self.performance_profile.as_deref() == Some(id) && self.performance_unapplied();
        self.performance_saved = saved;
        self.performance_profile = Some(id.to_owned());
        if !editing {
            self.performance = self.performance_saved.clone();
            self.reset_dpi_texts();
        }
    }

    /// Whether the DPI stages or polling rate were edited and not applied.
    pub fn performance_unapplied(&self) -> bool {
        self.performance != self.performance_saved
    }

    /// The DPI boxes as the stages are, dropping anything half-typed.
    fn reset_dpi_texts(&mut self) {
        self.dpi_texts = self
            .performance
            .as_ref()
            .map(|p| p.dpi_stages.iter().map(u16::to_string).collect())
            .unwrap_or_default();
    }

    fn send_performance(&mut self) {
        if self.ipc_tx.is_some() && self.profile_id().is_some() && self.performance.is_some() {
            self.performance_in_flight += 1;
        }
        if let (Some(profile_id), Some(performance)) = (self.profile_id(), &self.performance) {
            self.send(
                Method::SetPerformance,
                json!({ "profile_id": profile_id, "performance": performance }),
            );
        }
    }

    fn apply_devices(&mut self, result: &Value) {
        let rows = result
            .get("devices")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        self.devices = rows
            .iter()
            .filter_map(|row| {
                Some(DeviceRow {
                    model: serde_json::from_value(row.get("model")?.clone()).ok()?,
                    name: row.get("name")?.as_str()?.to_owned(),
                    present: row.get("present")?.as_bool()?,
                    battery: row
                        .get("battery")
                        .and_then(|battery| serde_json::from_value(battery.clone()).ok()),
                })
            })
            .collect();
        // Until the user picks one, follow a connected device when the
        // shown one is gone.
        if self.device_picked || self.performance_unapplied() {
            return;
        }
        let shown_present = self
            .devices
            .iter()
            .any(|row| Some(row.model) == self.device && row.present);
        if !shown_present {
            if let Some(row) = self.devices.iter().find(|row| row.present) {
                let model = row.model;
                self.switch_device(model);
            }
        }
    }

    /// Shows another device: forgets the shown one's profile state and asks
    /// the daemon for the new one's.
    fn switch_device(&mut self, model: DeviceModel) {
        if self.device == Some(model) {
            return;
        }
        self.cancel_recording();
        self.forget_in_flight();
        self.view.device += 1;
        self.device = Some(model);
        // The device list already says whether the new device is plugged
        // in. Taking that now, rather than "not connected" until the status
        // reply, keeps a connected device from flashing as disconnected.
        let present = self
            .devices
            .iter()
            .any(|row| row.model == model && row.present);
        self.model = present.then_some(model);
        self.device_present = present;
        self.side_plate = None;
        self.lighting_saved = false;
        self.setup_note = None;
        self.profiles.clear();
        self.active_profile_id = None;
        self.selected_profile_id = None;
        self.bindings.clear();
        self.selected_key = None;
        self.hovered_key = None;
        self.performance = None;
        self.performance_saved = None;
        self.performance_profile = None;
        self.dpi_texts.clear();
        self.dpi_now = None;
        self.zone = None;
        self.grab_conflict = None;
        self.tab = self.shown_tab();
        self.send(Method::GetStatus, json!({}));
        self.send(Method::ListProfiles, json!({}));
    }

    fn apply_error(&mut self, code: ErrorCode, message: Option<String>) {
        let display = message
            .filter(|m| !m.is_empty())
            .unwrap_or_else(|| code.user_message().to_string());
        match code {
            ErrorCode::Permission => {
                self.evdev_ok = false;
            }
            ErrorCode::Disconnect => {
                self.device_present = false;
            }
            ErrorCode::Lighting => {
                self.openrazer = false;
            }
            ErrorCode::GrabConflict => {
                self.grab_conflict = Some(display);
            }
            ErrorCode::AlreadyRunning => {}
            ErrorCode::InvalidProfile
            | ErrorCode::UnknownKey
            | ErrorCode::RecordBusy
            | ErrorCode::NotFound
            | ErrorCode::Io
            | ErrorCode::WrongDevice => {
                self.last_error = Some(display);
            }
        }
    }
}

/// Whether a request's answer is about no device in particular, so it counts
/// whichever device is shown when it comes.
fn concerns_every_device(method: Method) -> bool {
    matches!(
        method,
        Method::ListDevices | Method::SetLightingSync | Method::ExportProfile
    )
}

/// Whether a request's answer names the profile to show from then on.
fn answers_with_profile(method: Method) -> bool {
    matches!(
        method,
        Method::ApplyProfile
            | Method::RevertProfile
            | Method::CreateProfile
            | Method::ImportProfile
            | Method::DeleteProfile
            | Method::SetBinding
            | Method::SetStickMode
            | Method::ClearBinding
            | Method::SetLighting
            | Method::SetZoneLighting
            | Method::SetPerformance
    )
}

fn grab_conflict_name(raw: &str) -> Option<String> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed == ErrorCode::GrabConflict.user_message() {
        return None;
    }
    if trimmed.contains('/') {
        return None;
    }
    Some(trimmed.to_string())
}

pub fn uses_color(effect: LightingEffect) -> bool {
    matches!(
        effect,
        LightingEffect::Static
            | LightingEffect::Breath
            | LightingEffect::Reactive
            | LightingEffect::Starlight
    )
}

pub fn effect_name(effect: LightingEffect) -> &'static str {
    match effect {
        LightingEffect::Static => "static",
        LightingEffect::Wave => "wave",
        LightingEffect::Spectrum => "spectrum",
        LightingEffect::Breath => "breath",
        LightingEffect::Reactive => "reactive",
        LightingEffect::Starlight => "starlight",
        LightingEffect::None => "none",
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EffectChoice(pub LightingEffect);

impl std::fmt::Display for EffectChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(effect_name(self.0))
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StickChoice(pub StickMode);

impl std::fmt::Display for StickChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self.0 {
            StickMode::Keys8 => theme::STICK_MODE_KEYS8,
            StickMode::Keys4 => theme::STICK_MODE_KEYS4,
            StickMode::AnalogLeft => theme::STICK_MODE_ANALOG_LEFT,
            StickMode::AnalogRight => theme::STICK_MODE_ANALOG_RIGHT,
        })
    }
}

impl App {
    /// Whether the inspector shows the thumbstick settings: a stick key is
    /// selected on a pad that has a stick.
    pub fn shows_stick_settings(&self) -> bool {
        match (self.selected_key, self.model) {
            (Some(key), Some(model)) => key.is_stick() && model.has_key(key),
            _ => false,
        }
    }
}

pub const LIGHTING_EFFECTS: [EffectChoice; 7] = [
    EffectChoice(LightingEffect::Static),
    EffectChoice(LightingEffect::Wave),
    EffectChoice(LightingEffect::Spectrum),
    EffectChoice(LightingEffect::Breath),
    EffectChoice(LightingEffect::Reactive),
    EffectChoice(LightingEffect::Starlight),
    EffectChoice(LightingEffect::None),
];

/// A profile as the switch-profile picker offers it: shown by name, keyed by
/// id. `pick_list` needs `Display` for the row and equality for the selection.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ProfileChoice {
    pub id: String,
    pub name: String,
}

impl std::fmt::Display for ProfileChoice {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.name)
    }
}

fn read_profile(id: &str) -> Option<Profile> {
    let paths = Paths::from_env();
    store::read_user_profile(&paths, id)
        .or_else(|_| pack::shipped_profile(id))
        .ok()
}

/// A request's params with the shown device added, so the daemon serves it
/// from that device's state. Params that already name one keep it.
pub fn with_device(params: Value, device: Option<DeviceModel>) -> Value {
    match (params, device) {
        (Value::Object(mut map), Some(device)) => {
            map.entry("device").or_insert_with(|| json!(device));
            Value::Object(map)
        }
        (Value::Null, Some(device)) => json!({ "device": device }),
        (params, _) => params,
    }
}

/// Whether an event concerns the shown device. Events about no device in
/// particular, and every event before a device is known, are for everyone.
pub fn event_is_for(params: &Value, device: Option<DeviceModel>) -> bool {
    let about = params
        .get("device")
        .and_then(|v| serde_json::from_value::<DeviceModel>(v.clone()).ok());
    match (about, device) {
        (Some(about), Some(shown)) => about == shown,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::client;
    use crate::keys::{qt_key_token, KeyTarget};
    use std::path::Path;
    use venomap_core::ipc::EventMethod;

    fn import_test_dir() -> std::path::PathBuf {
        let n = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let dir = std::env::temp_dir().join(format!("venomap-ui-import-{n}"));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn exported(id: &str, device: DeviceModel) -> String {
        exchange::export_profile(&pack::shipped_profile(id).unwrap(), device).unwrap()
    }

    #[test]
    fn an_import_for_the_shown_device_asks_for_a_name_then_sends_it() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2);
        let path = import_test_dir().join("dota.json");
        std::fs::write(&path, exported("dota-2", DeviceModel::V2)).unwrap();
        let _ = app.update(Message::ImportFile(path));
        assert_eq!(app.import_draft.as_ref().unwrap().name, "Dota 2");
        assert_eq!(
            crate::view_model::view(&app)["sidebar"]["importName"],
            "Dota 2"
        );
        let _ = app.update(Message::ImportNameChanged(String::from("   ")));
        let _ = app.update(Message::SubmitImport);
        assert!(
            app.import_draft.is_some(),
            "a blank name keeps the box open"
        );
        assert!(rx.try_recv().is_err());
        let _ = app.update(Message::ImportNameChanged(String::from("Mine")));
        let _ = app.update(Message::SubmitImport);
        assert!(app.import_draft.is_none());
        let sent = rx.try_recv().unwrap();
        assert_eq!(sent.method, Method::ImportProfile);
        assert_eq!(sent.params["name"], "Mine");
        assert_eq!(sent.params["device"], "v2");
    }

    #[test]
    fn an_import_for_another_device_is_refused_before_naming() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::NagaV3Pro);
        let path = import_test_dir().join("dota.json");
        std::fs::write(&path, exported("dota-2", DeviceModel::V2)).unwrap();
        let _ = app.update(Message::ImportFile(path));
        assert!(app.import_draft.is_none());
        assert_eq!(
            app.last_error.as_deref(),
            Some("That profile is for the Tartarus V2.")
        );
        assert!(rx.try_recv().is_err(), "nothing sent");
    }

    #[test]
    fn an_export_writes_what_the_daemon_sends_where_the_user_picked() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let path = import_test_dir().join("out.json");
        let _ = app.update(Message::ExportProfile {
            id: String::from("dota-2"),
            path: path.clone(),
        });
        let sent = rx.try_recv().unwrap();
        assert_eq!(sent.method, Method::ExportProfile);
        assert_eq!(sent.params["id"], "dota-2");
        app.handle_result(Some(Method::ExportProfile), json!({ "file": "{}" }));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{}");
        assert!(app.pending_export.is_none());
    }

    fn running_app() -> App {
        App {
            phase: Phase::Running,
            device_present: true,
            ever_present: true,
            ..App::default()
        }
    }

    #[test]
    fn a_reply_to_an_earlier_colour_does_not_pull_the_slider_back() {
        // Dragging sends a change per step. The reply to the first step
        // used to reload the profile from disk, which still held that first
        // colour, so the slider jumped back while the user was on a later
        // one.
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.active_profile_id = Some("default".into());
        app.selected_profile_id = Some("default".into());
        let _ = app.update(Message::LightingColor(0, 10));
        let _ = app.update(Message::LightingColor(0, 200));
        assert_eq!(app.lighting_in_flight, 2);
        let reply = |app: &mut App| {
            let _ = app.update(Message::IpcResponse {
                method: Some(Method::SetLighting),
                view: None,
                ok: true,
                result: Some(json!({ "id": "default" })),
                error: None,
            });
        };
        reply(&mut app);
        assert_eq!(
            app.lighting.color.map(|c| c[0]),
            Some(200),
            "kept, not reloaded"
        );
        assert_eq!(app.lighting_in_flight, 1);
        reply(&mut app);
        assert_eq!(app.lighting_in_flight, 0, "every change answered");
    }

    fn answer(app: &mut App, to: &Outgoing, result: Value) {
        let _ = app.update(Message::IpcResponse {
            method: Some(to.method),
            view: Some(to.view),
            ok: true,
            result: Some(result),
            error: None,
        });
    }

    fn drain(rx: &mut mpsc::UnboundedReceiver<Outgoing>) -> Vec<Outgoing> {
        std::iter::from_fn(|| rx.try_recv().ok()).collect()
    }

    #[test]
    fn a_late_answer_for_the_last_device_leaves_the_new_one_alone() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2);
        app.active_profile_id = Some("dota-2".into());
        let _ = app.update(Message::LightingBrightness(10));
        app.send(Method::GetStatus, json!({}));
        app.send(Method::ListDevices, json!({}));
        let old = drain(&mut rx);
        let _ = app.update(Message::SelectDevice(DeviceModel::Pro));
        app.active_profile_id = Some("default".into());
        let _ = app.update(Message::LightingBrightness(20));
        drain(&mut rx);

        answer(&mut app, &old[0], json!({ "id": "dota-2" }));
        assert_eq!(app.lighting_in_flight, 1, "the new device's own edit");
        assert_eq!(app.active_profile_id.as_deref(), Some("default"));
        let status = json!({
            "device": { "present": true, "model": "v2", "slot": "v2" },
            "active_profile_id": "dota-2",
        });
        answer(&mut app, &old[1], status);
        assert_eq!(app.active_profile_id.as_deref(), Some("default"));
        assert_ne!(app.model, Some(DeviceModel::V2));
        assert!(drain(&mut rx).is_empty());
        let rows = json!({ "devices": [{ "model": "pro", "name": "Pro", "present": true }] });
        answer(&mut app, &old[2], rows);
        assert_eq!(app.devices.len(), 1, "the device list is for any view");
    }

    #[test]
    fn a_late_answer_for_the_last_profile_does_not_bring_it_back() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2);
        app.active_profile_id = Some("default".into());
        let _ = app.update(Message::LightingBrightness(10));
        let old = drain(&mut rx);
        let _ = app.update(Message::SelectProfile("dota-2".into()));
        let apply = drain(&mut rx);
        answer(&mut app, &apply[0], json!({ "id": "dota-2" }));
        let _ = app.update(Message::LightingBrightness(20));
        answer(&mut app, &old[0], json!({ "id": "default" }));
        assert_eq!(app.active_profile_id.as_deref(), Some("dota-2"));
        assert_eq!(app.lighting_in_flight, 1);
    }

    #[test]
    fn the_first_answers_count_though_they_name_the_device() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = App {
            ipc_tx: Some(tx),
            ..App::default()
        };
        let _ = app.update(Message::DaemonConnected);
        let asked = drain(&mut rx);
        let status = json!({ "device": { "present": true, "model": "v2", "slot": "v2" } });
        answer(&mut app, &asked[0], status);
        let row = json!({
            "id": "default", "name": "Default", "is_active": true, "can_revert": true,
        });
        answer(&mut app, &asked[1], json!({ "profiles": [row] }));
        assert_eq!(app.device, Some(DeviceModel::V2));
        assert_eq!(app.profiles.len(), 1);
    }

    #[test]
    fn leaving_the_profile_or_device_cancels_the_recording_where_it_started() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2);
        app.active_profile_id = Some("default".into());
        app.selected_key = Some(KeyId::Kp01);
        let _ = app.update(Message::Record);
        let _ = app.update(Message::SelectProfile("dota-2".into()));
        assert!(!app.recording);
        let sent = drain(&mut rx);
        assert_eq!(sent[0].params["profile_id"], "default");
        let methods: Vec<Method> = sent.iter().map(|req| req.method).collect();
        assert_eq!(
            methods,
            [
                Method::StartRecord,
                Method::StopRecord,
                Method::ApplyProfile
            ]
        );

        let _ = app.update(Message::Record);
        let _ = app.update(Message::SelectDevice(DeviceModel::Pro));
        assert!(!app.recording);
        let sent = drain(&mut rx);
        assert_eq!(sent[1].method, Method::StopRecord);
        assert_eq!(sent[1].params["device"], "v2", "the old device stops");
    }

    #[test]
    fn the_first_notch_of_the_wheel_is_recorded_and_the_rest_do_nothing() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.active_profile_id = Some("default".into());
        app.selected_key = Some(KeyId::Kp01);
        let notch = || crate::view_model::intent("recordScroll", &json!("down")).unwrap();
        let _ = app.update(notch());
        assert!(drain(&mut rx).is_empty(), "not recording");
        let _ = app.update(Message::Record);
        let _ = app.update(notch());
        let _ = app.update(notch());
        let sent = drain(&mut rx);
        assert_eq!(sent.len(), 2);
        assert_eq!(sent[1].method, Method::SubmitRecord);
        assert_eq!(sent[1].params["scroll"], "down");
    }

    #[test]
    fn a_key_recorded_for_another_profile_is_not_shown_on_this_one() {
        let mut app = running_app();
        app.active_profile_id = Some("dota-2".into());
        let mut params = json!({
            "profile_id": "default",
            "key_id": "kp01",
            "action": { "type": "key", "key": "c", "modifiers": [] },
        });
        let _ = app.update(Message::IpcEvent {
            method: EventMethod::Recorded,
            params: params.clone(),
        });
        assert!(app.bindings.is_empty());
        params["profile_id"] = json!("dota-2");
        let _ = app.update(Message::IpcEvent {
            method: EventMethod::Recorded,
            params,
        });
        assert!(app.bindings.contains_key(&KeyId::Kp01));
    }

    /// A running app showing `default`, with its DPI stages as saved.
    fn app_with_dpi() -> (App, mpsc::UnboundedReceiver<Outgoing>) {
        let (tx, rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.active_profile_id = Some("default".into());
        app.take_saved_performance("default", Some(Performance::default()));
        (app, rx)
    }

    #[test]
    fn only_blank_profiles_request_an_empty_layout() {
        let (mut app, mut rx) = app_with_dpi();
        for (start, blank) in [
            (Message::StartBlankProfile, true),
            (Message::StartNewProfile, false),
        ] {
            let _ = app.update(start);
            let _ = app.update(Message::NewProfileNameChanged("Layout".into()));
            let _ = app.update(Message::SubmitNewProfile);
            let request = rx.try_recv().unwrap();
            assert_eq!(request.params["copy_from"], "default");
            assert_eq!(request.params["blank"] == true, blank);
        }
    }

    #[test]
    fn navigation_waits_for_the_performance_write() {
        let (mut app, mut rx) = app_with_dpi();
        let _ = app.update(Message::DpiText(0, "1700".into()));
        let _ = app.update(Message::SelectProfile("other".into()));
        assert!(rx.try_recv().is_err());
        let _ = app.update(Message::ResolvePending("cancel".into()));
        assert!(app.pending.is_none() && app.performance_unapplied());
        let _ = app.update(Message::SelectProfile("other".into()));
        let _ = app.update(Message::ResolvePending("apply".into()));
        let sent = rx.try_recv().unwrap();
        assert_eq!(sent.method, Method::SetPerformance);
        assert!(rx.try_recv().is_err());
        answer(&mut app, &sent, json!({"id":"default"}));
        assert_eq!(rx.try_recv().unwrap().method, Method::ApplyProfile);
        assert!(!app.performance_unapplied());
    }

    #[test]
    fn failed_apply_preserves_edits_until_explicit_discard() {
        let (mut app, mut rx) = app_with_dpi();
        let _ = app.update(Message::DpiText(0, "1700".into()));
        let _ = app.update(Message::SelectDevice(DeviceModel::Pro));
        let _ = app.update(Message::ResolvePending("apply".into()));
        let sent = rx.try_recv().unwrap();
        let _ = app.update(Message::IpcResponse {
            method: Some(sent.method),
            view: Some(sent.view),
            ok: false,
            result: None,
            error: None,
        });
        assert!(app.pending.is_none() && app.performance_unapplied());
        assert_ne!(app.device, Some(DeviceModel::Pro));
        let _ = app.update(Message::SelectDevice(DeviceModel::Pro));
        let _ = app.update(Message::ResolvePending("discard".into()));
        assert_eq!(app.device, Some(DeviceModel::Pro));
        assert!(!app.performance_unapplied());
    }

    #[test]
    fn undo_targets_the_edited_key_and_checks_the_current_profile() {
        let (mut app, mut rx) = app_with_dpi();
        let _ = app.update(Message::SelectKey(KeyId::Kp07));
        app.apply_action(Action::NextProfile);
        let _ = app.update(Message::ClearBinding);
        let _ = app.update(Message::SelectKey(KeyId::Kp09));
        let _ = app.update(Message::UndoBinding);
        assert_eq!(app.bindings.get(&KeyId::Kp07), Some(&Action::NextProfile));
        assert_eq!(drain(&mut rx).last().unwrap().method, Method::SetBinding);
        app.apply_action(Action::NextProfile);
        app.active_profile_id = Some("other".into());
        let _ = app.update(Message::UndoBinding);
        assert_eq!(drain(&mut rx).len(), 1);
    }

    #[test]
    fn dpi_edits_reach_the_mouse_only_when_applied() {
        let (mut app, mut rx) = app_with_dpi();
        assert!(!app.performance_unapplied());
        let _ = app.update(Message::DpiText(0, String::from("160")));
        let _ = app.update(Message::DpiText(0, String::from("1600")));
        let _ = app.update(Message::DpiAddStage);
        let _ = app.update(Message::DpiActiveStage(1));
        let _ = app.update(Message::PollRatePick(500));
        assert!(rx.try_recv().is_err(), "editing sends nothing");
        assert!(app.performance_unapplied());
        assert_eq!(
            crate::view_model::view(&app)["performance"]["unapplied"],
            true
        );

        let _ = app.update(Message::PerformanceApply);
        let sent = rx.try_recv().unwrap();
        assert_eq!(sent.method, Method::SetPerformance);
        let performance = &sent.params["performance"];
        assert_eq!(performance["dpi_stages"][0], 1600);
        assert_eq!(performance["active_stage"], 1);
        assert_eq!(performance["poll_hz"], 500);
        assert!(!app.performance_unapplied());
        let _ = app.update(Message::PerformanceApply);
        assert!(rx.try_recv().is_err(), "nothing left to apply");
    }

    #[test]
    fn discard_goes_back_to_what_the_profile_holds() {
        let (mut app, mut rx) = app_with_dpi();
        let saved = app.performance.clone();
        let _ = app.update(Message::DpiText(0, String::from("1600")));
        let _ = app.update(Message::DpiText(1, String::from("16")));
        let _ = app.update(Message::PerformanceDiscard);
        assert_eq!(app.performance, saved);
        assert!(!app.performance_unapplied());
        let stages = &saved.unwrap().dpi_stages;
        assert_eq!(
            app.dpi_texts,
            stages.iter().map(u16::to_string).collect::<Vec<_>>()
        );
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn a_reload_keeps_unapplied_edits_of_the_same_profile_only() {
        let (mut app, _rx) = app_with_dpi();
        let _ = app.update(Message::DpiText(0, String::from("1600")));
        app.take_saved_performance("default", Some(Performance::default()));
        assert_eq!(app.dpi_texts[0], "1600", "the same profile, rewritten");
        assert!(app.performance_unapplied());
        app.take_saved_performance("minecraft", Some(Performance::default()));
        assert!(!app.performance_unapplied(), "another profile drops them");
        assert_eq!(app.performance, Some(Performance::default()));
    }

    #[test]
    fn switching_zone_stops_waiting_on_the_old_zones_changes() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.active_profile_id = Some("default".into());
        let _ = app.update(Message::LightingColor(1, 50));
        assert_eq!(app.lighting_in_flight, 1);
        let _ = app.update(Message::ZonePick(Zone::Scroll));
        assert_eq!(app.lighting_in_flight, 0);
    }

    #[test]
    fn switching_to_a_connected_device_never_shows_it_disconnected() {
        let (tx, _rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2Pro);
        app.model = Some(DeviceModel::V2Pro);
        app.handle_result(
            Some(Method::ListDevices),
            json!({ "devices": [
                { "model": "v2pro", "name": "Tartarus V2 Pro", "present": true },
                { "model": "naga-left-handed", "name": "Naga Left-Handed", "present": true },
            ]}),
        );
        let _ = app.update(Message::SelectDevice(DeviceModel::NagaLeftHanded));
        // Before the daemon's status reply arrives.
        assert!(app.device_present);
        assert_eq!(app.model, Some(DeviceModel::NagaLeftHanded));
        assert!(!app.keypad_faded());
        assert!(!app.device_pill_text().contains("No device"));
    }

    #[test]
    fn every_request_names_the_shown_device_and_other_devices_events_are_skipped() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::NagaLeftHanded);
        app.send(Method::ListProfiles, json!({}));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.params["device"], "naga-left-handed");
        assert_eq!(
            with_device(json!({ "device": "v2" }), Some(DeviceModel::V2Pro))["device"],
            "v2",
            "a request that names a device keeps it"
        );
        assert!(event_is_for(
            &json!({ "device": "naga-left-handed" }),
            app.device
        ));
        assert!(!event_is_for(&json!({ "device": "v2pro" }), app.device));
        assert!(event_is_for(&json!({}), app.device));
    }

    #[test]
    fn the_window_reads_each_device_s_charge_from_the_list() {
        let mut app = running_app();
        let listed = json!({ "devices": [
            { "model": "naga-v3-pro", "name": "Naga V3 Pro", "present": true,
              "battery": { "percent": 74, "charging": false } },
            { "model": "v2pro", "name": "Tartarus V2 Pro", "present": true, "battery": null },
        ]});
        app.handle_result(Some(Method::ListDevices), listed);
        assert_eq!(
            app.devices[0].battery,
            Some(venomap_core::types::Battery {
                percent: 74,
                charging: false
            })
        );
        assert_eq!(app.devices[1].battery, None);
    }

    #[test]
    fn the_window_follows_a_connected_device_until_one_is_picked() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.device = Some(DeviceModel::V2Pro);
        let listed = json!({ "devices": [
            { "model": "v2pro", "name": "Tartarus V2 Pro", "present": false },
            { "model": "naga-left-handed", "name": "Naga Left-Handed", "present": true },
        ]});
        app.handle_result(Some(Method::ListDevices), listed.clone());
        assert_eq!(app.device, Some(DeviceModel::NagaLeftHanded));
        assert_eq!(rx.try_recv().unwrap().method, Method::GetStatus);
        assert_eq!(app.tabs().len(), 3, "the Naga has a Performance tab");

        let _ = app.update(Message::SelectDevice(DeviceModel::V2Pro));
        assert_eq!(app.device, Some(DeviceModel::V2Pro));
        assert!(app.profiles.is_empty() && app.bindings.is_empty());
        assert!(
            !app.device_present,
            "the V2 Pro is listed unplugged, so it shows unplugged"
        );
        app.handle_result(Some(Method::ListDevices), listed);
        assert_eq!(
            app.device,
            Some(DeviceModel::V2Pro),
            "a device the user picked stays shown while unplugged"
        );
        assert_eq!(app.tabs().len(), 2);
    }

    #[test]
    fn recording_numpad_one_submits_the_num1_token() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.recording = true;
        // Numpad 1: Qt's `1` with its keypad flag.
        let _ = app.update(Message::ComboKey {
            token: qt_key_token(0x31, 0x2000_0000),
            modifiers: vec![],
            escape: false,
            target: KeyTarget::Window,
        });
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SubmitRecord);
        assert_eq!(outgoing.params["key"], "num1");
        assert!(!app.recording);
    }

    #[test]
    fn recording_caps_lock_submits_the_capslock_token() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.recording = true;
        let _ = app.update(Message::ComboKey {
            token: qt_key_token(0x0100_0024, 0),
            modifiers: vec![],
            escape: false,
            target: KeyTarget::Window,
        });
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SubmitRecord);
        assert_eq!(outgoing.params["key"], "capslock");
        assert!(!app.recording);
    }

    #[test]
    fn grab_conflict_error_does_not_treat_spec_sentence_as_name() {
        let mut app = running_app();
        let sentence = ErrorCode::GrabConflict.user_message();
        let _ = app.update(Message::IpcEvent {
            method: EventMethod::Error,
            params: json!({
                "code": "grab_conflict",
                "message": sentence,
            }),
        });
        assert_eq!(app.banner(), Some(Banner::GrabConflict { name: None }));
    }

    #[test]
    fn grab_conflict_appends_only_a_process_name() {
        let mut app = running_app();
        let _ = app.update(Message::IpcEvent {
            method: EventMethod::Error,
            params: json!({
                "code": "grab_conflict",
                "message": "openrazer-daemon",
            }),
        });
        assert_eq!(
            app.banner(),
            Some(Banner::GrabConflict {
                name: Some("openrazer-daemon".into()),
            })
        );
    }

    #[test]
    fn grab_conflict_status_path_is_not_a_name() {
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::GetStatus),
            view: None,
            ok: true,
            result: Some(json!({
                "device": { "present": true, "model": "v2", "vid": "1532", "pid": "022b" },
                "openrazer": { "available": true },
                "active_profile_id": null,
                "record": { "active": false, "key_id": null, "deadline_ms": null },
                "permissions": { "uinput": true, "evdev": true },
                "grab_conflict": "/dev/input/event270",
            })),
            error: None,
        });
        assert_eq!(app.banner(), Some(Banner::GrabConflict { name: None }));
    }

    #[test]
    fn submit_record_error_shows_wire_message() {
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::SubmitRecord),
            view: None,
            ok: false,
            result: None,
            error: Some(WireError {
                code: ErrorCode::NotFound,
                message: "Not recording.".into(),
            }),
        });
        assert_eq!(app.last_error.as_deref(), Some("Not recording."));
        assert_eq!(app.banner(), Some(Banner::Other("Not recording.".into())));
    }

    #[test]
    fn present_but_unreadable_is_permission_not_no_device() {
        let mut app = running_app();
        app.device_present = false;
        app.ever_present = false;
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::GetStatus),
            view: None,
            ok: true,
            result: Some(json!({
                "device": { "present": true, "model": "v2", "vid": "1532", "pid": "022b" },
                "openrazer": { "available": true },
                "active_profile_id": null,
                "record": { "active": false, "key_id": null, "deadline_ms": null },
                "permissions": { "uinput": true, "evdev": false },
                "grab_conflict": null,
            })),
            error: None,
        });
        assert_eq!(app.banner(), Some(Banner::Permission));
    }

    #[test]
    fn missing_device_uses_no_device_copy() {
        let mut app = running_app();
        app.device_present = false;
        app.ever_present = false;
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::GetStatus),
            view: None,
            ok: true,
            result: Some(json!({
                "device": { "present": false, "model": null, "vid": null, "pid": null },
                "openrazer": { "available": false },
                "active_profile_id": null,
                "record": { "active": false, "key_id": null, "deadline_ms": null },
                "permissions": { "uinput": true, "evdev": true },
                "grab_conflict": null,
            })),
            error: None,
        });
        assert_eq!(app.banner(), Some(Banner::NoDevice));
    }

    fn profile_row(id: &str, name: &str) -> ProfileRow {
        ProfileRow {
            id: id.into(),
            name: name.into(),
            is_active: false,
            can_revert: true,
            can_delete: false,
            color: None,
        }
    }

    /// The other half of issue #4: a profile can be given a name of the
    /// user's own, shipped ones included.
    #[test]
    fn renaming_a_profile_sends_the_trimmed_name_and_closes_the_box() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.profiles = vec![profile_row("dota-2", "Dota 2")];

        let _ = app.update(Message::StartRenameProfile("dota-2".into()));
        assert_eq!(
            app.renaming_profile,
            Some(("dota-2".into(), "Dota 2".into())),
            "the box opens with the name it has now"
        );

        let _ = app.update(Message::RenameProfileNameChanged("  Dota, my way  ".into()));
        let _ = app.update(Message::SubmitRenameProfile);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::RenameProfile);
        assert_eq!(outgoing.params["id"], "dota-2");
        assert_eq!(outgoing.params["name"], "Dota, my way");
        assert_eq!(app.renaming_profile, None, "the box closes once it is sent");
    }

    #[test]
    fn a_blank_rename_sends_nothing_and_leaves_the_box_open() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.profiles = vec![profile_row("dota-2", "Dota 2")];

        let _ = app.update(Message::StartRenameProfile("dota-2".into()));
        let _ = app.update(Message::RenameProfileNameChanged("   ".into()));
        let _ = app.update(Message::SubmitRenameProfile);
        assert!(rx.try_recv().is_err(), "a blank name sends nothing");
        assert!(app.renaming_profile.is_some(), "the box stays open");

        let _ = app.update(Message::CancelRenameProfile);
        assert_eq!(app.renaming_profile, None);
    }

    #[test]
    fn a_profiles_changed_event_reads_the_list_again() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::IpcEvent {
            method: EventMethod::ProfilesChanged,
            params: json!({}),
        });
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::ListProfiles);
    }

    #[test]
    fn quit_sends_quit_daemon() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::Quit);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::QuitDaemon);
    }

    #[test]
    fn close_hides_and_does_not_quit_daemon() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.hidden = true;
        assert_eq!(app.banner(), None);
        assert!(rx.try_recv().is_err());
        assert_eq!(close_action(false), CloseAction::HideToTray);
        assert_eq!(close_action(true), CloseAction::ExitUi);
    }

    #[test]
    fn failed_start_shows_specific_reason_not_lighting_copy() {
        let mut app = App::default();
        let reason =
            client::connect_timeout_message(Path::new("/run/user/1000/venomap/daemon.sock"));
        let _ = app.update(Message::DaemonFailed(reason.clone()));
        assert_eq!(app.phase, Phase::FailedStart);
        assert_eq!(app.banner(), Some(Banner::CouldNotStart(reason)));
        assert!(app.lighting_footer_message().is_none());
        assert!(!app.openrazer);
    }

    #[test]
    fn running_without_lighting_backend_uses_lighting_copy() {
        let mut app = running_app();
        app.openrazer = false;
        assert_eq!(
            app.lighting_footer_message(),
            Some(ErrorCode::Lighting.user_message())
        );
    }

    fn app_with_profiles() -> App {
        let mut app = running_app();
        app.profiles = vec![
            ProfileRow {
                id: "default".into(),
                name: "Default".into(),
                is_active: false,
                can_revert: false,
                can_delete: false,
                color: None,
            },
            ProfileRow {
                id: "dota-2".into(),
                name: "Dota 2".into(),
                is_active: true,
                can_revert: true,
                can_delete: false,
                color: None,
            },
        ];
        app.active_profile_id = Some("dota-2".into());
        app
    }

    #[test]
    fn tab_starts_on_keys_and_switching_closes_the_menu() {
        let mut app = running_app();
        assert_eq!(app.tab, Tab::Keys);
        app.menu_open = true;
        let _ = app.update(Message::SelectTab(Tab::Lighting));
        assert_eq!(app.tab, Tab::Lighting);
        assert!(!app.menu_open, "switching tabs must dismiss the menu");
        let _ = app.update(Message::SelectTab(Tab::Keys));
        assert_eq!(app.tab, Tab::Keys);
    }

    #[test]
    fn a_device_with_no_keys_opens_on_performance_without_a_keys_tab() {
        let mut app = running_app();
        app.device = Some(DeviceModel::ProClickV2);
        app.model = None;
        let tabs: Vec<Tab> = app.tabs().into_iter().map(|(tab, _)| tab).collect();
        assert_eq!(tabs, vec![Tab::Performance, Tab::Lighting]);
        assert!(!app.shows_keys());
        assert_eq!(app.tab, Tab::Keys);
        assert_eq!(
            app.shown_tab(),
            Tab::Performance,
            "Keys falls back to the first tab"
        );
        let _ = app.update(Message::SelectTab(Tab::Lighting));
        assert_eq!(app.shown_tab(), Tab::Lighting);
        app.device = Some(DeviceModel::V2);
        assert!(app.shows_keys());
        assert_eq!(app.tabs()[0].0, Tab::Keys);
    }

    #[test]
    fn toggle_menu_flips_and_actions_dismiss_it() {
        let mut app = running_app();
        assert!(!app.menu_open);
        let _ = app.update(Message::ToggleMenu);
        assert!(app.menu_open);
        let _ = app.update(Message::ToggleMenu);
        assert!(!app.menu_open);

        app.menu_open = true;
        let _ = app.update(Message::FixPermissions);
        assert!(!app.menu_open, "Fix permissions must dismiss the menu");
    }

    #[test]
    fn the_desktop_palette_recolours_the_screens_and_the_drawing() {
        let mut app = running_app();
        let _ = app.update(crate::view_model::intent("chooseTheme", &json!("system")).unwrap());
        let breeze_light = json!({
            "window": "#eff0f1",
            "windowText": "#232629",
            "highlight": "#3daee9",
            "highlightedText": "#ffffff",
        });
        let message = crate::view_model::intent("systemPalette", &breeze_light).unwrap();
        assert_eq!(app.update(message), Task::none());
        let view = crate::view_model::view(&app);
        assert_eq!(view["theme"]["background"], "#ffeff0f1");
        assert_eq!(view["theme"]["accent"], "#ff3daee9");
        let scene = crate::view_model::scene(&app);
        assert_eq!(scene.colors.accent.rgb8(), [0x3d, 0xae, 0xe9]);
        assert!(
            crate::view_model::intent("systemPalette", &json!({ "window": "#eff0f1" })).is_none(),
            "a palette missing colours changes nothing"
        );
    }

    #[test]
    fn the_menu_switch_turns_starting_at_login_on_and_off() {
        let mut app = running_app();
        app.menu_open = true;
        assert_eq!(
            app.update(Message::StartAtLoginToggle),
            Task::SetStartAtLogin(true)
        );
        assert!(app.menu_open, "the menu stays open to show the switch move");
        let _ = app.update(Message::StartAtLoginSet(true));
        assert!(app.start_at_login);
        let entry = crate::view_model::view(&app)["menu"]
            .as_array()
            .unwrap()
            .iter()
            .find(|entry| entry["id"] == "startAtLogin")
            .cloned()
            .unwrap();
        assert_eq!(entry["toggle"], true);
        assert_eq!(
            app.update(Message::StartAtLoginToggle),
            Task::SetStartAtLogin(false)
        );
    }

    #[test]
    fn the_menu_switch_turns_lighting_sync_on_and_off() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.menu_open = true;
        let entry = |app: &App| {
            crate::view_model::view(app)["menu"]
                .as_array()
                .unwrap()
                .iter()
                .find(|entry| entry["id"] == "lightingSync")
                .cloned()
        };
        assert!(entry(&app).is_none(), "no switch without OpenRazer");
        app.apply_status(&json!({ "openrazer": { "available": true, "sync": true } }));
        assert_eq!(entry(&app).unwrap()["toggle"], true);
        let _ = app.update(Message::LightingSyncToggle);
        let sent = rx.try_recv().unwrap();
        assert_eq!(sent.method, Method::SetLightingSync);
        assert_eq!(sent.params["enabled"], false);
        app.handle_result(Some(Method::SetLightingSync), json!({ "sync": false }));
        assert_eq!(entry(&app).unwrap()["toggle"], false);
    }

    #[test]
    fn quit_still_quits_the_daemon_from_the_menu() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.menu_open = true;
        let _ = app.update(Message::Quit);
        assert!(!app.menu_open);
        assert_eq!(rx.try_recv().unwrap().method, Method::QuitDaemon);
    }

    #[test]
    fn hover_sets_and_clears_the_highlighted_key() {
        let mut app = running_app();
        assert_eq!(app.hovered_key, None);
        let _ = app.update(Message::HoverKey(Some(KeyId::Kp07)));
        assert_eq!(app.hovered_key, Some(KeyId::Kp07));
        let _ = app.update(Message::HoverKey(None));
        assert_eq!(app.hovered_key, None);
    }

    #[test]
    fn lighting_preset_sets_all_three_channels_in_one_write() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.lighting.effect = LightingEffect::Static;
        let _ = app.update(Message::LightingPreset([0x00, 0xb4, 0xff]));
        assert_eq!(app.lighting.color, Some([0x00, 0xb4, 0xff]));
        assert!(app.lighting_saved);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SetLighting);
        assert!(
            rx.try_recv().is_err(),
            "a preset must send exactly one write"
        );
    }

    #[test]
    fn every_lighting_change_marks_the_status_line() {
        let mut app = app_with_profiles();
        assert!(!app.lighting_saved);
        let _ = app.update(Message::LightingBrightness(50));
        assert!(app.lighting_saved);
        assert_eq!(app.status_line(), theme::STATUS_LIGHTING_SAVED);
    }

    #[test]
    fn picking_a_profile_replaces_the_lighting_status() {
        let mut app = app_with_profiles();
        app.lighting_saved = true;
        let _ = app.update(Message::SelectProfile("default".into()));
        assert!(!app.lighting_saved);
    }

    #[test]
    fn status_line_falls_back_from_profile_to_ready() {
        let mut app = app_with_profiles();
        assert_eq!(
            app.status_line(),
            format!("Dota 2{}", theme::STATUS_APPLIED_SUFFIX)
        );

        app.active_profile_id = None;
        assert_eq!(app.status_line(), theme::STATUS_READY);

        app.lighting_saved = true;
        assert_eq!(app.status_line(), theme::STATUS_LIGHTING_SAVED);
    }

    #[test]
    fn device_pill_names_the_connected_model() {
        let mut app = running_app();
        app.model = Some(DeviceModel::V2);
        assert_eq!(app.device_pill_text(), theme::DEVICE_CONNECTED_V2);
        app.model = Some(DeviceModel::Pro);
        assert_eq!(app.device_pill_text(), theme::DEVICE_CONNECTED_PRO);
        app.model = Some(DeviceModel::V2Pro);
        assert_eq!(app.device_pill_text(), theme::DEVICE_CONNECTED_V2_PRO);
        app.device_present = false;
        assert_eq!(app.device_pill_text(), theme::DEVICE_NOT_CONNECTED);
        app.device_present = true;
        app.model = None;
        assert_eq!(app.device_pill_text(), theme::DEVICE_NOT_CONNECTED);
    }

    #[test]
    fn active_profile_name_reads_the_row_not_the_id() {
        let app = app_with_profiles();
        assert_eq!(app.active_profile_name(), Some("Dota 2"));
        let empty = running_app();
        assert_eq!(empty.active_profile_name(), None);
    }

    #[test]
    fn the_shipped_pack_gives_each_game_its_own_swatch_colour() {
        // Pure: reads the compiled-in pack, never the filesystem, so a user
        // profile on the developer's machine cannot change the result.
        let default = pack::shipped_profile("default").unwrap();
        assert_eq!(
            default.lighting.color, None,
            "the shipped default profile has no colour"
        );
        let dota = pack::shipped_profile("dota-2").unwrap();
        assert_eq!(dota.lighting.color, Some([200, 40, 40]));

        let mut colours: Vec<[u8; 3]> = pack::SHIPPED_IDS
            .iter()
            .filter_map(|id| pack::shipped_profile(id).ok())
            .filter_map(|profile| profile.lighting.color)
            .collect();
        let total = colours.len();
        colours.sort_unstable();
        colours.dedup();
        assert_eq!(
            colours.len(),
            total,
            "two shipped profiles share a sidebar swatch colour"
        );
    }

    #[test]
    fn starting_a_new_profile_opens_an_empty_name_box_and_closes_the_menu() {
        let mut app = running_app();
        app.menu_open = true;
        assert_eq!(app.new_profile_name, None);
        let _ = app.update(Message::StartNewProfile);
        assert_eq!(app.new_profile_name.as_deref(), Some(""));
        assert!(!app.menu_open);
    }

    #[test]
    fn typing_only_lands_while_the_box_is_open() {
        let mut app = running_app();
        let _ = app.update(Message::NewProfileNameChanged("stray".into()));
        assert_eq!(app.new_profile_name, None, "no box, nothing to type into");
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::NewProfileNameChanged("My Raid".into()));
        assert_eq!(app.new_profile_name.as_deref(), Some("My Raid"));
    }

    #[test]
    fn submitting_sends_create_with_the_selected_profile_as_the_source() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::NewProfileNameChanged("  My Raid  ".into()));
        let _ = app.update(Message::SubmitNewProfile);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::CreateProfile);
        assert_eq!(outgoing.params["name"], "My Raid", "name is trimmed");
        assert_eq!(
            outgoing.params["copy_from"], "dota-2",
            "copies whatever is active"
        );
        assert_eq!(app.new_profile_name, None, "the box closes on submit");
    }

    #[test]
    fn a_blank_name_does_not_send_and_leaves_the_box_open() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::NewProfileNameChanged("   ".into()));
        let _ = app.update(Message::SubmitNewProfile);
        assert!(
            rx.try_recv().is_err(),
            "nothing to create from a blank name"
        );
        assert!(
            app.new_profile_name.is_some(),
            "box stays open to be filled in"
        );
    }

    #[test]
    fn cancel_and_escape_both_close_the_box_without_sending() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::CancelNewProfile);
        assert_eq!(app.new_profile_name, None);

        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::ComboKey {
            token: Some(KeyToken::Escape),
            modifiers: vec![],
            escape: true,
            target: KeyTarget::NewProfile,
        });
        assert_eq!(app.new_profile_name, None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typing_in_the_name_box_never_becomes_a_key_binding() {
        // The combo capture must ignore keys that land in the new-profile box.
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Kp01);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::ComboKey {
            token: Some(KeyToken::Q),
            modifiers: vec![],
            escape: false,
            target: KeyTarget::NewProfile,
        });
        assert!(
            rx.try_recv().is_err(),
            "a typed letter must not send SetBinding"
        );
        assert!(!app.bindings.contains_key(&KeyId::Kp01));
    }

    #[test]
    fn delete_sends_the_id_and_the_reply_moves_selection_to_the_survivor() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Kp05);
        let _ = app.update(Message::DeleteProfile("my-raid-layout".into()));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::DeleteProfile);
        assert_eq!(outgoing.params["id"], "my-raid-layout");

        let _ = app.update(Message::IpcResponse {
            method: Some(Method::DeleteProfile),
            view: None,
            ok: true,
            result: Some(json!({ "id": "my-raid-layout", "active_id": "default" })),
            error: None,
        });
        assert_eq!(app.active_profile_id.as_deref(), Some("default"));
        assert_eq!(app.selected_profile_id.as_deref(), Some("default"));
        assert_eq!(app.selected_key, None, "the deleted profile's key is gone");
    }

    #[test]
    fn a_create_reply_selects_the_new_profile() {
        let mut app = app_with_profiles();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::CreateProfile),
            view: None,
            ok: true,
            result: Some(json!({ "id": "my-raid-layout" })),
            error: None,
        });
        assert_eq!(app.active_profile_id.as_deref(), Some("my-raid-layout"));
        assert_eq!(app.selected_profile_id.as_deref(), Some("my-raid-layout"));
    }

    #[test]
    fn rows_carry_the_delete_flag_and_default_it_off() {
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::ListProfiles),
            view: None,
            ok: true,
            result: Some(json!({
                "profiles": [
                    { "id": "default", "name": "Default",
                      "is_active": true, "can_revert": true, "can_delete": false },
                    { "id": "mine", "name": "Mine",
                      "is_active": false, "can_revert": false, "can_delete": true },
                    { "id": "old-daemon", "name": "Old",
                      "is_active": false, "can_revert": false }
                ]
            })),
            error: None,
        });
        let by_id = |id: &str| app.profiles.iter().find(|r| r.id == id).unwrap();
        assert!(!by_id("default").can_delete);
        assert!(by_id("mine").can_delete);
        assert!(
            !by_id("old-daemon").can_delete,
            "a missing flag reads as not deletable"
        );
    }

    #[test]
    fn profile_rows_cache_whatever_the_profile_source_reports() {
        // The row's colour must be whatever `read_profile` resolves for that
        // id — the user's own copy when there is one, the shipped pack
        // otherwise. Asserting a hard-coded colour here would read the real
        // XDG config and fail on a machine where the user has edited that
        // profile, which is exactly what happened before this test was
        // rewritten.
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::ListProfiles),
            view: None,
            ok: true,
            result: Some(json!({
                "profiles": [
                    { "id": "dota-2", "name": "Dota 2",
                      "is_active": true, "can_revert": true },
                    { "id": "default", "name": "Default",
                      "is_active": false, "can_revert": false },
                ]
            })),
            error: None,
        });
        assert_eq!(app.profiles.len(), 2);
        for row in &app.profiles {
            let expected = read_profile(&row.id).and_then(|profile| profile.lighting.color);
            assert_eq!(row.color, expected, "row {} cached a stale colour", row.id);
        }
    }

    #[test]
    fn an_unknown_profile_id_gets_no_colour_and_does_not_panic() {
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::ListProfiles),
            view: None,
            ok: true,
            result: Some(json!({
                "profiles": [
                    { "id": "my-own-thing", "name": "My Own Thing",
                      "is_active": false, "can_revert": false }
                ]
            })),
            error: None,
        });
        assert_eq!(app.profiles.len(), 1);
        assert_eq!(app.profiles[0].color, None);
    }

    #[test]
    fn stick_settings_show_only_for_a_stick_key_on_a_pad_with_a_stick() {
        let mut app = running_app();
        app.selected_key = Some(KeyId::AnalogUp);
        assert!(!app.shows_stick_settings(), "no model known yet");
        app.model = Some(DeviceModel::V2Pro);
        assert!(app.shows_stick_settings());
        app.selected_key = Some(KeyId::StickClick);
        assert!(app.shows_stick_settings());
        app.selected_key = Some(KeyId::Kp01);
        assert!(!app.shows_stick_settings());
        app.selected_key = Some(KeyId::AnalogUp);
        app.model = Some(DeviceModel::Pro);
        assert_eq!(
            app.shows_stick_settings(),
            DeviceModel::Pro.has_key(KeyId::AnalogUp)
        );
    }

    #[test]
    fn fixed_themes_ignore_desktop_updates_until_system_is_selected() {
        use theme::{Appearance, SystemColors};
        let mut app = running_app();
        let desktop = SystemColors {
            highlight: SystemColors::LIGHT.highlight,
            ..SystemColors::DESIGN
        };
        let _ = app.update(Message::SystemPalette(desktop));
        assert_eq!(app.colors, theme::Colors::default());
        assert_eq!(
            app.update(Message::ChooseTheme(Appearance::Light)),
            Task::SaveTheme(Appearance::Light)
        );
        let _ = app.update(Message::SystemPalette(SystemColors::DESIGN));
        assert_eq!(app.colors.background, SystemColors::LIGHT.window);
        let _ = app.update(Message::ChooseTheme(Appearance::System));
        assert_eq!(app.colors, theme::Colors::default());
        let _ = app.update(Message::SystemPalette(desktop));
        assert_eq!(app.colors.accent, desktop.highlight);
        let _ = app.update(Message::ChooseTheme(Appearance::Default));
        assert_eq!(app.colors, theme::Colors::default());
    }

    #[test]
    fn thumbstick_controls_open_stick_settings_even_with_an_existing_binding() {
        let mut app = running_app();
        app.model = Some(DeviceModel::V2Pro);
        for key in [
            KeyId::AnalogUp,
            KeyId::AnalogDownLeft,
            KeyId::StickClick,
            KeyId::Kp01,
        ] {
            app.bindings.insert(key, Action::NextProfile);
            let _ = app.update(Message::SelectKey(key));
            let expected = if key == KeyId::Kp01 {
                "Switch profile"
            } else {
                "Thumbstick"
            };
            assert_eq!(
                crate::view_model::view(&app)["inspector"]["category"],
                expected
            );
        }
    }

    #[test]
    fn the_stick_mode_goes_to_the_profile_and_the_rotation_on_release() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.active_profile_id = Some("default".into());

        let _ = app.update(Message::StickModePick(StickChoice(StickMode::Keys4)));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SetStickMode);
        assert_eq!(outgoing.params["profile_id"], "default");
        assert_eq!(outgoing.params["mode"], "keys4");
        assert_eq!(app.stick_mode, StickMode::Keys4);

        let _ = app.update(Message::StickRotationChanged(-90));
        assert!(rx.try_recv().is_err(), "dragging sends nothing");
        let _ = app.update(Message::StickRotationChanged(500));
        assert_eq!(app.stick_rotation_deg, 180, "clamped to the slider's range");
        let _ = app.update(Message::StickRotationChanged(-90));
        let _ = app.update(Message::StickRotationReleased);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SetStickRotation);
        assert_eq!(outgoing.params["degrees"], -90);
    }

    #[test]
    fn status_carries_the_stick_rotation() {
        let mut app = running_app();
        let _ = app.update(Message::IpcResponse {
            method: Some(Method::GetStatus),
            view: None,
            ok: true,
            result: Some(json!({
                "device": { "present": true, "model": "v2pro" },
                "stick": { "rotation_deg": -90 },
            })),
            error: None,
        });
        assert_eq!(app.stick_rotation_deg, -90);
    }

    #[test]
    fn picking_a_profile_binds_a_jump_and_next_binds_a_cycle() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Mode);
        assert_eq!(app.switch_target_choice(), None, "nothing bound yet");

        let choice = ProfileChoice {
            id: "default".into(),
            name: "Default".into(),
        };
        let _ = app.update(Message::SwitchProfilePick(choice.clone()));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SetBinding);
        assert_eq!(outgoing.params["key_id"], "mode");
        assert_eq!(
            outgoing.params["action"],
            json!({ "type": "switch_profile", "profile": "default" })
        );
        assert_eq!(
            app.switch_target_choice(),
            Some(choice),
            "the picker shows what was picked"
        );

        let _ = app.update(Message::NextProfilePick);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.params["action"], json!({ "type": "next_profile" }));
        assert_eq!(app.bindings.get(&KeyId::Mode), Some(&Action::NextProfile));
        assert_eq!(
            app.switch_target_choice(),
            None,
            "a cycle names no one profile"
        );
    }

    #[test]
    fn the_picker_lists_every_profile_by_name_in_list_order() {
        let app = app_with_profiles();
        let names: Vec<String> = app
            .profile_choices()
            .iter()
            .map(ToString::to_string)
            .collect();
        assert_eq!(names, vec!["Default", "Dota 2"]);
    }

    #[test]
    fn a_held_key_chip_binds_the_bare_modifier_or_answers_a_recording() {
        let (tx, mut rx) = mpsc::unbounded_channel();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Kp16);
        let _ = app.update(Message::KeyPick(KeyToken::LeftShift));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SetBinding);
        assert_eq!(
            outgoing.params["action"],
            json!({ "type": "key", "key": "leftshift", "modifiers": [] })
        );

        app.recording = true;
        let _ = app.update(Message::KeyPick(KeyToken::LeftCtrl));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SubmitRecord);
        assert_eq!(outgoing.params["key"], "leftctrl");
        assert!(!app.recording, "the chip ends the recording");
    }
}
