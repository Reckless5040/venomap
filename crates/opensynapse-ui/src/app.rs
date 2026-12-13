use crate::client::{self, FixPermissionsOutcome, Outgoing};
use crate::keys::{
    capture_window_key, is_combo_id, is_new_profile_id, is_rename_profile_id, query_focused_id,
    submit_record_key_params, submit_record_mouse_params, KeyCapture, NEW_PROFILE_INPUT_ID,
    RENAME_PROFILE_INPUT_ID,
};
use crate::theme;
use iced::advanced::widget::Id;
use iced::futures::channel::mpsc;
use iced::keyboard::key::{Code, Named, Physical};
use iced::keyboard::{self, Key};
use iced::mouse;
use iced::widget::text_input;
use iced::window::{self, Mode};
use iced::{event, Event, Subscription, Task, Theme};
use opensynapse_core::constants::{
    HOLD_REPEAT_RATE_DEFAULT_MS, MACRO_MAX_DELAY_MS, MACRO_MAX_STEPS, RECORD_TIMEOUT_MS,
    STICK_ROTATION_MAX_DEG,
};
use opensynapse_core::constants::{MAX_DPI_STAGES, MIN_DPI};
use opensynapse_core::devices::{Caps, DeviceKind};
use opensynapse_core::error::ErrorCode;
use opensynapse_core::ipc::{EventMethod, Method, WireError};
use opensynapse_core::pack;
use opensynapse_core::paths::Paths;
use opensynapse_core::store;
use opensynapse_core::types::{
    Action, DeviceModel, Edge, KeyId, KeyToken, Lighting, LightingEffect, MacroKind, MacroStep,
    Modifier, MouseTarget, Performance, Profile, StickMode, Zone,
};
use serde::Deserialize;
use serde_json::{json, Value};
use std::collections::BTreeMap;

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

#[derive(Debug, Clone)]
pub enum Message {
    IpcReady(mpsc::UnboundedSender<Outgoing>),
    DaemonStarting,
    DaemonFailed(String),
    DaemonConnected,
    DaemonStopping,
    IpcResponse {
        method: Option<Method>,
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
    ClearBinding,
    ComboChanged(String),
    RefreshComboFocus,
    ComboFocusChanged(Option<Id>),
    ComboKey {
        key: Key,
        physical: Physical,
        modifiers: keyboard::Modifiers,
    },
    ComboKeyResolved {
        key: Key,
        physical: Physical,
        modifiers: keyboard::Modifiers,
        focused: Option<Id>,
    },
    HoldRepeat(bool),
    /// The one-time release check has answered. `None` means no news, which
    /// is also what being offline looks like.
    UpdateChecked(Option<String>),
    OpenReleases,
    DismissUpdate,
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
    RevertProfile,
    FixPermissions,
    FixPermissionsDone(FixPermissionsOutcome),
    Quit,
    CloseRequested(window::Id),
    WindowId(Option<window::Id>),
    SelectTab(Tab),
    ToggleMenu,
    HoverKey(Option<KeyId>),
    LightingPreset([u8; 3]),
    DragWindow,
    MinimizeWindow,
    ToggleMaximize,
    CloseWindow,
    /// Opens the inline name box at the bottom of the profile list.
    StartNewProfile,
    NewProfileNameChanged(String),
    /// Opens the rename box on the profile with this id.
    StartRenameProfile(String),
    RenameProfileNameChanged(String),
    SubmitRenameProfile,
    CancelRenameProfile,
    /// Creates the profile from the typed name, as a copy of the selected one.
    SubmitNewProfile,
    CancelNewProfile,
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
    /// Binds the selected key to a DPI action.
    DpiActionPick(Action),
    /// The clutch DPI box changed.
    ClutchTextChanged(String),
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

/// Whether the window may round its own corners.
///
/// Rounding a frameless window needs a transparent surface, so the corner
/// pixels can be left clear. Wayland grants that; X11 and XWayland drop the
/// connection instead and the process dies at startup. Measured on this
/// machine: identical build, `transparent: true` exits under XWayland,
/// `transparent: false` runs. So the corners are square on X11 rather than
/// the app being unusable there.
pub fn window_is_rounded() -> bool {
    static ROUNDED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ROUNDED.get_or_init(session_is_wayland)
}

/// The window pane's corner radius, and the matching radius the header and
/// status bar use on their outer corners. Zero where rounding is unavailable.
pub fn window_radius() -> f32 {
    if window_is_rounded() {
        theme::RADIUS_WINDOW
    } else {
        theme::BORDER_NONE
    }
}

pub struct App {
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
    /// The selected profile's DPI stages and polling rate.
    pub performance: Option<Performance>,
    /// The DPI boxes as typed, so a half-typed number is not thrown away.
    pub dpi_texts: Vec<String>,
    /// The device's DPI and stage now, as the daemon last reported them.
    pub dpi_now: Option<(u16, usize)>,
    /// The clutch DPI box as typed.
    pub clutch_text: String,
    pub openrazer: bool,
    pub evdev_ok: bool,
    pub uinput_ok: bool,
    pub grab_conflict: Option<String>,
    /// The tag of a newer release, once the start-up check has found one.
    /// Cleared when the user dismisses the notice, so it shows once.
    pub update_tag: Option<String>,
    pub bindings: BTreeMap<KeyId, Action>,
    pub lighting: Lighting,
    /// The active profile's in-game setup step, shown while no key is
    /// selected. Most profiles have none.
    pub setup_note: Option<String>,
    pub selected_key: Option<KeyId>,
    pub combo_text: String,
    pub combo_focused: bool,
    pub recording: bool,
    pub window_id: Option<window::Id>,
    pub after_fix_permissions: bool,
    pub last_error: Option<String>,
    pub hidden: bool,
    pub tab: Tab,
    pub menu_open: bool,
    pub hovered_key: Option<KeyId>,
    pub lighting_saved: bool,
    /// `Some` while the inline name box at the bottom of the profile list is
    /// open; the text is what has been typed so far.
    pub new_profile_name: Option<String>,
    /// The profile being renamed and the name typed so far. `None` when no
    /// rename box is open.
    pub renaming_profile: Option<(String, String)>,
    /// How the active profile reads the thumbstick.
    pub stick_mode: StickMode,
    /// How far the stick is turned, the same for every profile.
    pub stick_rotation_deg: i32,
}

impl Default for App {
    fn default() -> Self {
        Self {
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
            dpi_texts: Vec::new(),
            dpi_now: None,
            clutch_text: String::new(),
            openrazer: false,
            evdev_ok: true,
            uinput_ok: true,
            grab_conflict: None,
            update_tag: None,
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
            window_id: None,
            after_fix_permissions: false,
            last_error: None,
            hidden: false,
            tab: Tab::default(),
            menu_open: false,
            hovered_key: None,
            lighting_saved: false,
            new_profile_name: None,
            renaming_profile: None,
            stick_mode: StickMode::default(),
            stick_rotation_deg: 0,
        }
    }
}

impl App {
    pub fn theme(&self) -> Theme {
        theme::theme()
    }

    pub fn view(&self) -> iced::Element<'_, Message> {
        crate::view::view(self)
    }

    pub fn subscription(&self) -> Subscription<Message> {
        Subscription::batch([
            client::subscription(),
            window::close_requests().map(Message::CloseRequested),
            event::listen_with(|event, _status, _id| match event {
                Event::Keyboard(keyboard::Event::KeyPressed {
                    key,
                    physical_key,
                    modifiers,
                    ..
                }) => Some(Message::ComboKey {
                    key,
                    physical: physical_key,
                    modifiers,
                }),
                Event::Mouse(mouse::Event::ButtonPressed(_)) => Some(Message::RefreshComboFocus),
                _ => None,
            }),
        ])
    }

    pub fn update(&mut self, message: Message) -> Task<Message> {
        match message {
            Message::IpcReady(tx) => {
                self.ipc_tx = Some(tx);
                Task::none()
            }
            Message::DaemonStarting => {
                self.phase = Phase::Connecting;
                Task::none()
            }
            Message::DaemonFailed(message) => {
                self.phase = Phase::FailedStart;
                self.last_error = Some(message);
                Task::none()
            }
            Message::DaemonConnected => {
                self.phase = Phase::Running;
                self.send(Method::GetStatus, json!({}));
                self.send(Method::ListProfiles, json!({}));
                self.send(Method::ListDevices, json!({}));
                Task::none()
            }
            Message::DaemonStopping => iced::exit(),
            Message::IpcResponse {
                method,
                ok,
                result,
                error,
            } => {
                if !ok {
                    if let Some(err) = error {
                        self.apply_error(err.code, Some(err.message));
                    }
                    return Task::none();
                }
                if let Some(result) = result {
                    self.handle_result(method, result);
                }
                Task::none()
            }
            Message::IpcEvent { method, params } => self.handle_event(method, params),
            Message::SelectProfile(id) => {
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
                        self.send_performance();
                    }
                }
                Task::none()
            }
            Message::DpiActiveStage(stage) => {
                if let Some(performance) = self.performance.as_mut() {
                    if stage < performance.dpi_stages.len() {
                        performance.active_stage = stage;
                        self.send_performance();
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
                        self.send_performance();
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
                        self.send_performance();
                    }
                }
                Task::none()
            }
            Message::PollRatePick(hz) => {
                if let Some(performance) = self.performance.as_mut() {
                    performance.poll_hz = hz;
                    self.send_performance();
                }
                Task::none()
            }
            Message::DpiActionPick(action) => {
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
                    self.send(
                        Method::StartRecord,
                        json!({ "key_id": key_id, "timeout_ms": RECORD_TIMEOUT_MS }),
                    );
                    self.recording = true;
                }
                Task::none()
            }
            Message::StopRecord => {
                self.send(Method::StopRecord, json!({}));
                self.recording = false;
                Task::none()
            }
            Message::ClearBinding => {
                if let (Some(profile_id), Some(key_id)) = (self.profile_id(), self.selected_key) {
                    self.bindings.remove(&key_id);
                    self.send(
                        Method::ClearBinding,
                        json!({ "profile_id": profile_id, "key_id": key_id }),
                    );
                }
                Task::none()
            }
            Message::ComboChanged(text) => {
                self.combo_text = text;
                query_focused_id().map(Message::ComboFocusChanged)
            }
            Message::RefreshComboFocus => query_focused_id().map(Message::ComboFocusChanged),
            Message::ComboFocusChanged(id) => {
                self.combo_focused = is_combo_id(id.as_ref());
                Task::none()
            }
            Message::ComboKey {
                key,
                physical,
                modifiers,
            } => {
                if self.recording {
                    self.apply_captured_key(&key, physical, modifiers, self.combo_focused);
                    return Task::none();
                }
                query_focused_id().map(move |focused| Message::ComboKeyResolved {
                    key: key.clone(),
                    physical,
                    modifiers,
                    focused,
                })
            }
            Message::ComboKeyResolved {
                key,
                physical,
                modifiers,
                focused,
            } => {
                // Escape in the new-profile box closes it. Any other key there
                // is typing, not a binding, and must never reach the combo
                // capture below.
                if is_new_profile_id(focused.as_ref()) {
                    if matches!(key, Key::Named(Named::Escape)) {
                        self.new_profile_name = None;
                    }
                    return Task::none();
                }
                if is_rename_profile_id(focused.as_ref()) {
                    if matches!(key, Key::Named(Named::Escape)) {
                        self.renaming_profile = None;
                    }
                    return Task::none();
                }
                self.combo_focused = is_combo_id(focused.as_ref());
                self.apply_captured_key(&key, physical, modifiers, self.combo_focused);
                Task::none()
            }
            Message::UpdateChecked(tag) => {
                self.update_tag = tag;
                Task::none()
            }
            Message::OpenReleases => {
                crate::update::open_releases_page();
                self.update_tag = None;
                Task::none()
            }
            Message::DismissUpdate => {
                self.update_tag = None;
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
                        if let (Some(profile_id), Some(key_id)) =
                            (self.profile_id(), self.selected_key)
                        {
                            self.bindings.remove(&key_id);
                            self.send(
                                Method::ClearBinding,
                                json!({ "profile_id": profile_id, "key_id": key_id }),
                            );
                        }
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
            Message::StickRotationReleased => {
                self.send(
                    Method::SetStickRotation,
                    json!({ "degrees": self.stick_rotation_deg }),
                );
                Task::none()
            }
            Message::RevertProfile => {
                if let Some(id) = self.profile_id() {
                    self.send(Method::RevertProfile, json!({ "id": id }));
                }
                Task::none()
            }
            Message::FixPermissions => {
                self.menu_open = false;
                Task::perform(client::run_fix_permissions(), Message::FixPermissionsDone)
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
            Message::Quit => {
                self.menu_open = false;
                self.send(Method::QuitDaemon, json!({}));
                iced::exit()
            }
            Message::CloseRequested(id) => {
                self.window_id = Some(id);
                self.hidden = true;
                match close_action(session_is_wayland()) {
                    CloseAction::HideToTray => Task::batch([
                        window::change_mode(id, Mode::Hidden),
                        window::minimize(id, true),
                    ]),
                    CloseAction::ExitUi => iced::exit(),
                }
            }
            Message::WindowId(id) => {
                self.window_id = id;
                Task::none()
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
            // The window has no system title bar, so the header does the work
            // a title bar normally would. Each of these resolves the window id
            // at call time, because it is not known until the window opens.
            Message::DragWindow => self.with_window(window::drag),
            Message::MinimizeWindow => {
                self.menu_open = false;
                self.with_window(|id| window::minimize(id, true))
            }
            Message::ToggleMaximize => {
                self.menu_open = false;
                self.with_window(window::toggle_maximize)
            }
            Message::CloseWindow => {
                self.menu_open = false;
                // Route through CloseRequested so the header's close button and
                // the compositor's own close both take the same path: hide to
                // tray on X11, exit the UI on Wayland.
                self.with_window(|id| Task::done(Message::CloseRequested(id)))
            }
            Message::StartNewProfile => {
                self.menu_open = false;
                self.new_profile_name = Some(String::new());
                text_input::focus(text_input::Id::new(NEW_PROFILE_INPUT_ID))
            }
            Message::NewProfileNameChanged(text) => {
                if self.new_profile_name.is_some() {
                    self.new_profile_name = Some(text);
                }
                Task::none()
            }
            Message::SubmitNewProfile => {
                // A blank name is a no-op, not an error: the box stays open so
                // the user can type one. The daemon copies from `copy_from`,
                // which is whatever is selected, so the new profile starts as
                // that layout under the new name.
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
                self.send(Method::CreateProfile, params);
                self.new_profile_name = None;
                Task::none()
            }
            Message::CancelNewProfile => {
                self.new_profile_name = None;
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
                text_input::focus(text_input::Id::new(RENAME_PROFILE_INPUT_ID))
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

    /// Runs a window task against the current window, looking the id up when
    /// it has not been cached yet.
    fn with_window(
        &self,
        task: impl Fn(window::Id) -> Task<Message> + Send + 'static,
    ) -> Task<Message> {
        match self.window_id {
            Some(id) => task(id),
            None => window::get_latest().then(move |found| match found {
                Some(id) => task(id),
                None => Task::none(),
            }),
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
            let _ = tx.unbounded_send(Outgoing { method, params });
        }
    }

    fn apply_captured_key(
        &mut self,
        key: &Key,
        physical: Physical,
        modifiers: keyboard::Modifiers,
        combo_focused: bool,
    ) {
        let token = map_key_token(key, physical);
        let mods = map_modifiers(modifiers);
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
        if let (Some(profile_id), Some(key_id)) = (self.profile_id(), self.selected_key) {
            self.bindings.insert(key_id, action.clone());
            self.send(
                Method::SetBinding,
                json!({
                    "profile_id": profile_id,
                    "key_id": key_id,
                    "action": action,
                }),
            );
        }
    }

    fn send_lighting(&self) {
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
            Some(Method::StartRecord) => {
                self.recording = true;
            }
            Some(Method::StopRecord) => {
                self.recording = false;
            }
            Some(Method::SubmitRecord) => {
                self.recording = false;
                if let Ok(key_id) = serde_json::from_value::<KeyId>(
                    result.get("key_id").cloned().unwrap_or(Value::Null),
                ) {
                    if let Ok(action) = serde_json::from_value::<Action>(
                        result.get("action").cloned().unwrap_or(Value::Null),
                    ) {
                        self.bindings.insert(key_id, action);
                    }
                }
            }
            _ => {}
        }
    }

    fn handle_event(&mut self, method: EventMethod, params: Value) -> Task<Message> {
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
                self.recording = false;
                if let Ok(action) = serde_json::from_value::<Action>(
                    params.get("action").cloned().unwrap_or(Value::Null),
                ) {
                    if let Some(key_id) = params
                        .get("key_id")
                        .and_then(|v| serde_json::from_value::<KeyId>(v.clone()).ok())
                    {
                        self.bindings.insert(key_id, action);
                    }
                }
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
                    self.active_profile_id = Some(id.to_string());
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
            EventMethod::DaemonStopping => iced::exit(),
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

    fn show_window(&mut self) -> Task<Message> {
        self.hidden = false;
        if let Some(id) = self.window_id {
            return Task::batch([
                window::change_mode(id, Mode::Windowed),
                window::minimize(id, false),
                window::gain_focus(id),
            ]);
        }
        window::get_latest().then(|id| {
            if let Some(id) = id {
                Task::batch([
                    window::change_mode(id, Mode::Windowed),
                    window::minimize(id, false),
                    window::gain_focus(id),
                ])
            } else {
                Task::none()
            }
        })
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
        if let Some(id) = result.get("active_profile_id").and_then(Value::as_str) {
            self.active_profile_id = Some(id.to_string());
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
        ids = opensynapse_core::labels::profile_row_order(&ids);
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
        if let Some(profile) = read_profile(id) {
            self.bindings = profile.layout(self.shown_model()).clone();
            let zones = self.caps().map(|caps| caps.zones).unwrap_or(&[]);
            if self.zone.map_or(true, |zone| !zones.contains(&zone)) {
                self.zone = zones.first().copied();
            }
            self.lighting = match self.zone {
                Some(zone) => profile.zone_lighting(zone).clone(),
                None => profile.lighting.clone(),
            };
            self.performance = match self.caps().and_then(|caps| caps.dpi_max) {
                Some(_) => Some(profile.performance.clone().unwrap_or_default()),
                None => None,
            };
            self.dpi_texts = self
                .performance
                .as_ref()
                .map(|p| p.dpi_stages.iter().map(u16::to_string).collect())
                .unwrap_or_default();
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
            .unwrap_or(opensynapse_core::constants::MAX_DPI)
    }

    /// Whether the shown device has keys to remap. A mouse set up only for
    /// lighting and performance (the Pro Click V2) has none, and so no Keys
    /// tab and no key inspector.
    pub fn shows_keys(&self) -> bool {
        self.shown_model()
            .map_or(true, |model| model.spec().has_keys())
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

    fn send_performance(&self) {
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
                })
            })
            .collect();
        // Until the user picks one, follow a connected device when the
        // shown one is gone.
        if self.device_picked {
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
        self.device = Some(model);
        self.model = None;
        self.device_present = false;
        self.profiles.clear();
        self.active_profile_id = None;
        self.selected_profile_id = None;
        self.bindings.clear();
        self.selected_key = None;
        self.hovered_key = None;
        self.recording = false;
        self.performance = None;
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
            | ErrorCode::Io => {
                self.last_error = Some(display);
            }
        }
    }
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

fn map_modifiers(modifiers: keyboard::Modifiers) -> Vec<Modifier> {
    let mut out = Vec::new();
    if modifiers.control() {
        out.push(Modifier::Ctrl);
    }
    if modifiers.shift() {
        out.push(Modifier::Shift);
    }
    if modifiers.alt() {
        out.push(Modifier::Alt);
    }
    if modifiers.logo() {
        out.push(Modifier::Super);
    }
    out
}

/// The numpad keys carry no logical name of their own: the window reports
/// numpad `1` as `Character("1")` and numpad Enter as `Named::Enter`, so only
/// the physical key tells them apart from the main block. They are read first
/// for that reason, and the logical key is read after, because a letter must
/// follow the user's layout rather than its position.
fn map_numpad_token(physical: Physical) -> Option<KeyToken> {
    let Physical::Code(code) = physical else {
        return None;
    };
    match code {
        Code::Numpad0 => Some(KeyToken::NumPad0),
        Code::Numpad1 => Some(KeyToken::NumPad1),
        Code::Numpad2 => Some(KeyToken::NumPad2),
        Code::Numpad3 => Some(KeyToken::NumPad3),
        Code::Numpad4 => Some(KeyToken::NumPad4),
        Code::Numpad5 => Some(KeyToken::NumPad5),
        Code::Numpad6 => Some(KeyToken::NumPad6),
        Code::Numpad7 => Some(KeyToken::NumPad7),
        Code::Numpad8 => Some(KeyToken::NumPad8),
        Code::Numpad9 => Some(KeyToken::NumPad9),
        Code::NumpadEnter => Some(KeyToken::NumEnter),
        Code::NumpadAdd => Some(KeyToken::NumPlus),
        Code::NumpadSubtract => Some(KeyToken::NumMinus),
        Code::NumpadDivide => Some(KeyToken::NumSlash),
        Code::NumpadMultiply | Code::NumpadStar => Some(KeyToken::NumStar),
        Code::NumpadDecimal => Some(KeyToken::NumDot),
        _ => None,
    }
}

fn map_key_token(key: &Key, physical: Physical) -> Option<KeyToken> {
    if let Some(token) = map_numpad_token(physical) {
        return Some(token);
    }
    match key {
        Key::Character(c) => match c.to_ascii_lowercase().as_str() {
            "a" => Some(KeyToken::A),
            "b" => Some(KeyToken::B),
            "c" => Some(KeyToken::C),
            "d" => Some(KeyToken::D),
            "e" => Some(KeyToken::E),
            "f" => Some(KeyToken::F),
            "g" => Some(KeyToken::G),
            "h" => Some(KeyToken::H),
            "i" => Some(KeyToken::I),
            "j" => Some(KeyToken::J),
            "k" => Some(KeyToken::K),
            "l" => Some(KeyToken::L),
            "m" => Some(KeyToken::M),
            "n" => Some(KeyToken::N),
            "o" => Some(KeyToken::O),
            "p" => Some(KeyToken::P),
            "q" => Some(KeyToken::Q),
            "r" => Some(KeyToken::R),
            "s" => Some(KeyToken::S),
            "t" => Some(KeyToken::T),
            "u" => Some(KeyToken::U),
            "v" => Some(KeyToken::V),
            "w" => Some(KeyToken::W),
            "x" => Some(KeyToken::X),
            "y" => Some(KeyToken::Y),
            "z" => Some(KeyToken::Z),
            "0" => Some(KeyToken::Num0),
            "1" => Some(KeyToken::Num1),
            "2" => Some(KeyToken::Num2),
            "3" => Some(KeyToken::Num3),
            "4" => Some(KeyToken::Num4),
            "5" => Some(KeyToken::Num5),
            "6" => Some(KeyToken::Num6),
            "7" => Some(KeyToken::Num7),
            "8" => Some(KeyToken::Num8),
            "9" => Some(KeyToken::Num9),
            "-" => Some(KeyToken::Minus),
            "=" => Some(KeyToken::Equal),
            "[" => Some(KeyToken::LeftBrace),
            "]" => Some(KeyToken::RightBracket),
            "\\" => Some(KeyToken::Backslash),
            ";" => Some(KeyToken::Semicolon),
            "'" => Some(KeyToken::Apostrophe),
            "`" => Some(KeyToken::Grave),
            "," => Some(KeyToken::Comma),
            "." => Some(KeyToken::Dot),
            "/" => Some(KeyToken::Slash),
            _ => None,
        },
        Key::Named(Named::Escape) => Some(KeyToken::Escape),
        Key::Named(Named::Tab) => Some(KeyToken::Tab),
        Key::Named(Named::Backspace) => Some(KeyToken::Backspace),
        Key::Named(Named::Enter) => Some(KeyToken::Enter),
        Key::Named(Named::Space) => Some(KeyToken::Space),
        Key::Named(Named::Insert) => Some(KeyToken::Insert),
        Key::Named(Named::Delete) => Some(KeyToken::Delete),
        Key::Named(Named::Home) => Some(KeyToken::Home),
        Key::Named(Named::End) => Some(KeyToken::End),
        Key::Named(Named::PageUp) => Some(KeyToken::PageUp),
        Key::Named(Named::PageDown) => Some(KeyToken::PageDown),
        Key::Named(Named::ArrowUp) => Some(KeyToken::Up),
        Key::Named(Named::ArrowDown) => Some(KeyToken::Down),
        Key::Named(Named::ArrowLeft) => Some(KeyToken::Left),
        Key::Named(Named::ArrowRight) => Some(KeyToken::Right),
        Key::Named(Named::F1) => Some(KeyToken::F1),
        Key::Named(Named::F2) => Some(KeyToken::F2),
        Key::Named(Named::F3) => Some(KeyToken::F3),
        Key::Named(Named::F4) => Some(KeyToken::F4),
        Key::Named(Named::F5) => Some(KeyToken::F5),
        Key::Named(Named::F6) => Some(KeyToken::F6),
        Key::Named(Named::F7) => Some(KeyToken::F7),
        Key::Named(Named::F8) => Some(KeyToken::F8),
        Key::Named(Named::F9) => Some(KeyToken::F9),
        Key::Named(Named::F10) => Some(KeyToken::F10),
        Key::Named(Named::F11) => Some(KeyToken::F11),
        Key::Named(Named::F12) => Some(KeyToken::F12),
        // The lock and volume keys reach the window as `Named` variants.
        // Without these arms the recorder saw `None` and dropped the press,
        // so Caps Lock could only be bound by editing the profile by hand.
        Key::Named(Named::CapsLock) => Some(KeyToken::CapsLock),
        Key::Named(Named::NumLock) => Some(KeyToken::NumLock),
        Key::Named(Named::ScrollLock) => Some(KeyToken::ScrollLock),
        Key::Named(Named::PrintScreen) => Some(KeyToken::PrintScreen),
        Key::Named(Named::Pause) => Some(KeyToken::Pause),
        Key::Named(Named::AudioVolumeUp) => Some(KeyToken::VolumeUp),
        Key::Named(Named::AudioVolumeDown) => Some(KeyToken::VolumeDown),
        Key::Named(Named::AudioVolumeMute) => Some(KeyToken::Mute),
        Key::Named(Named::F13) => Some(KeyToken::F13),
        Key::Named(Named::F14) => Some(KeyToken::F14),
        Key::Named(Named::F15) => Some(KeyToken::F15),
        Key::Named(Named::F16) => Some(KeyToken::F16),
        Key::Named(Named::F17) => Some(KeyToken::F17),
        Key::Named(Named::F18) => Some(KeyToken::F18),
        Key::Named(Named::F19) => Some(KeyToken::F19),
        Key::Named(Named::F20) => Some(KeyToken::F20),
        Key::Named(Named::F21) => Some(KeyToken::F21),
        Key::Named(Named::F22) => Some(KeyToken::F22),
        Key::Named(Named::F23) => Some(KeyToken::F23),
        Key::Named(Named::F24) => Some(KeyToken::F24),
        Key::Named(Named::MediaPlayPause) => Some(KeyToken::PlayPause),
        Key::Named(Named::MediaTrackNext) => Some(KeyToken::NextSong),
        Key::Named(Named::MediaTrackPrevious) => Some(KeyToken::PreviousSong),
        Key::Named(Named::Shift)
        | Key::Named(Named::Control)
        | Key::Named(Named::Alt)
        | Key::Named(Named::Super)
        | Key::Named(Named::Meta) => None,
        _ => None,
    }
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
    use crate::keys::new_profile_widget_id;
    use opensynapse_core::ipc::EventMethod;
    use std::path::Path;

    fn running_app() -> App {
        App {
            phase: Phase::Running,
            device_present: true,
            ever_present: true,
            ..App::default()
        }
    }

    #[test]
    fn lock_and_volume_keys_are_captured_by_the_recorder() {
        for (named, token) in [
            (Named::CapsLock, KeyToken::CapsLock),
            (Named::NumLock, KeyToken::NumLock),
            (Named::ScrollLock, KeyToken::ScrollLock),
            (Named::PrintScreen, KeyToken::PrintScreen),
            (Named::Pause, KeyToken::Pause),
            (Named::AudioVolumeUp, KeyToken::VolumeUp),
            (Named::AudioVolumeDown, KeyToken::VolumeDown),
            (Named::AudioVolumeMute, KeyToken::Mute),
        ] {
            assert_eq!(
                map_key_token(&Key::Named(named), Physical::Code(Code::Fn)),
                Some(token)
            );
        }
    }

    #[test]
    fn numpad_keys_are_their_own_tokens_not_the_main_block_digits() {
        for (code, key, token) in [
            (Code::Numpad0, Key::Character("0".into()), KeyToken::NumPad0),
            (Code::Numpad1, Key::Character("1".into()), KeyToken::NumPad1),
            (Code::Numpad2, Key::Character("2".into()), KeyToken::NumPad2),
            (Code::Numpad3, Key::Character("3".into()), KeyToken::NumPad3),
            (Code::Numpad4, Key::Character("4".into()), KeyToken::NumPad4),
            (Code::Numpad5, Key::Character("5".into()), KeyToken::NumPad5),
            (Code::Numpad6, Key::Character("6".into()), KeyToken::NumPad6),
            (Code::Numpad7, Key::Character("7".into()), KeyToken::NumPad7),
            (Code::Numpad8, Key::Character("8".into()), KeyToken::NumPad8),
            (Code::Numpad9, Key::Character("9".into()), KeyToken::NumPad9),
            (
                Code::NumpadEnter,
                Key::Named(Named::Enter),
                KeyToken::NumEnter,
            ),
            (
                Code::NumpadAdd,
                Key::Character("+".into()),
                KeyToken::NumPlus,
            ),
            (
                Code::NumpadSubtract,
                Key::Character("-".into()),
                KeyToken::NumMinus,
            ),
            (
                Code::NumpadDivide,
                Key::Character("/".into()),
                KeyToken::NumSlash,
            ),
            (
                Code::NumpadMultiply,
                Key::Character("*".into()),
                KeyToken::NumStar,
            ),
            (
                Code::NumpadDecimal,
                Key::Character(".".into()),
                KeyToken::NumDot,
            ),
        ] {
            assert_eq!(map_key_token(&key, Physical::Code(code)), Some(token));
        }
    }

    #[test]
    fn numpad_arrows_stay_numpad_keys_with_num_lock_off() {
        // With Num Lock off the window names numpad 8 `ArrowUp`. The physical
        // key is what the user pressed, so it wins.
        assert_eq!(
            map_key_token(&Key::Named(Named::ArrowUp), Physical::Code(Code::Numpad8)),
            Some(KeyToken::NumPad8)
        );
        assert_eq!(
            map_key_token(&Key::Named(Named::ArrowUp), Physical::Code(Code::ArrowUp)),
            Some(KeyToken::Up)
        );
    }

    #[test]
    fn a_main_block_digit_is_not_a_numpad_key() {
        assert_eq!(
            map_key_token(&Key::Character("1".into()), Physical::Code(Code::Digit1)),
            Some(KeyToken::Num1)
        );
    }

    #[test]
    fn every_request_names_the_shown_device_and_other_devices_events_are_skipped() {
        let (tx, mut rx) = mpsc::unbounded();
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
    fn the_window_follows_a_connected_device_until_one_is_picked() {
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.recording = true;
        let _ = app.update(Message::ComboKey {
            key: Key::Character("1".into()),
            physical: Physical::Code(Code::Numpad1),
            modifiers: keyboard::Modifiers::default(),
        });
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::SubmitRecord);
        assert_eq!(outgoing.params["key"], "num1");
        assert!(!app.recording);
    }

    #[test]
    fn recording_caps_lock_submits_the_capslock_token() {
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        app.recording = true;
        let _ = app.update(Message::ComboKey {
            key: Key::Named(Named::CapsLock),
            physical: Physical::Code(Code::CapsLock),
            modifiers: keyboard::Modifiers::default(),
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::Quit);
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::QuitDaemon);
    }

    #[test]
    fn close_hides_and_does_not_quit_daemon() {
        let (tx, mut rx) = mpsc::unbounded();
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
            client::connect_timeout_message(Path::new("/run/user/1000/opensynapse/daemon.sock"));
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
    fn quit_still_quits_the_daemon_from_the_menu() {
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = running_app();
        app.ipc_tx = Some(tx);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::CancelNewProfile);
        assert_eq!(app.new_profile_name, None);

        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::ComboKeyResolved {
            key: Key::Named(Named::Escape),
            physical: Physical::Code(Code::Escape),
            modifiers: keyboard::Modifiers::default(),
            focused: Some(new_profile_widget_id()),
        });
        assert_eq!(app.new_profile_name, None);
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn typing_in_the_name_box_never_becomes_a_key_binding() {
        // The combo capture must ignore keys that land in the new-profile box.
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Kp01);
        let _ = app.update(Message::StartNewProfile);
        let _ = app.update(Message::ComboKeyResolved {
            key: Key::Character("q".into()),
            physical: Physical::Code(Code::KeyQ),
            modifiers: keyboard::Modifiers::default(),
            focused: Some(new_profile_widget_id()),
        });
        assert!(
            rx.try_recv().is_err(),
            "a typed letter must not send SetBinding"
        );
        assert!(!app.bindings.contains_key(&KeyId::Kp01));
    }

    #[test]
    fn delete_sends_the_id_and_the_reply_moves_selection_to_the_survivor() {
        let (tx, mut rx) = mpsc::unbounded();
        let mut app = app_with_profiles();
        app.ipc_tx = Some(tx);
        app.selected_key = Some(KeyId::Kp05);
        let _ = app.update(Message::DeleteProfile("my-raid-layout".into()));
        let outgoing = rx.try_recv().unwrap();
        assert_eq!(outgoing.method, Method::DeleteProfile);
        assert_eq!(outgoing.params["id"], "my-raid-layout");

        let _ = app.update(Message::IpcResponse {
            method: Some(Method::DeleteProfile),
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
    fn the_stick_mode_goes_to_the_profile_and_the_rotation_on_release() {
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
        let (tx, mut rx) = mpsc::unbounded();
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
