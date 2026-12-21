//! What the screens show, worked out in Rust and handed to QML as one JSON
//! object, and what the screens ask for, turned back into [`Message`]s.
//!
//! Every choice the iced views made (which rows show, what a readout says,
//! which button is the selected one) is made here, so the QML only lays
//! things out. The helper functions are the iced views' own, moved here
//! unchanged.

use crate::draw;
use crate::state::{
    effect_name, uses_color, App, Banner, EffectChoice, Message, Phase, ProfileChoice, ProfileRow,
    StickChoice, Tab,
};
use crate::theme;
use serde_json::{json, Value};
use venomap_core::constants::{MAX_DPI_STAGES, STICK_ROTATION_MAX_DEG, STICK_ROTATION_STEP_DEG};
use venomap_core::error::ErrorCode;
use venomap_core::exchange;
use venomap_core::labels::{bind_label, key_display_name_for, key_position_text_for};
use venomap_core::types::{
    Action, DeviceModel, KeyToken, LightingEffect, MouseButton, MouseTarget, ScrollDir, SidePlate,
    StickMode, Zone,
};

pub const MOUSE_TARGETS: [(&str, MouseTarget); 9] = [
    (
        theme::MOUSE_LEFT,
        MouseTarget::Button {
            button: MouseButton::Left,
        },
    ),
    (
        theme::MOUSE_RIGHT,
        MouseTarget::Button {
            button: MouseButton::Right,
        },
    ),
    (
        theme::MOUSE_MIDDLE,
        MouseTarget::Button {
            button: MouseButton::Middle,
        },
    ),
    (
        theme::MOUSE_BACK,
        MouseTarget::Button {
            button: MouseButton::Back,
        },
    ),
    (
        theme::MOUSE_FORWARD,
        MouseTarget::Button {
            button: MouseButton::Forward,
        },
    ),
    (
        theme::MOUSE_WHEEL_UP,
        MouseTarget::Scroll {
            scroll: ScrollDir::Up,
        },
    ),
    (
        theme::MOUSE_WHEEL_DOWN,
        MouseTarget::Scroll {
            scroll: ScrollDir::Down,
        },
    ),
    (
        theme::MOUSE_WHEEL_LEFT,
        MouseTarget::Scroll {
            scroll: ScrollDir::Left,
        },
    ),
    (
        theme::MOUSE_WHEEL_RIGHT,
        MouseTarget::Scroll {
            scroll: ScrollDir::Right,
        },
    ),
];

/// The mouse chips, one kind to a row: the clicks, the side buttons, the
/// wheel, and its tilt.
pub const MOUSE_ROWS: [usize; 4] = [3, 2, 2, 2];

/// Keys the combo box cannot type, because pressing one on its own is a
/// modifier there: offered as chips instead.
pub const HELD_KEYS: [(&str, KeyToken); 3] = [
    (theme::HELD_SHIFT, KeyToken::LeftShift),
    (theme::HELD_CTRL, KeyToken::LeftCtrl),
    (theme::HELD_ALT, KeyToken::LeftAlt),
];

const STICK_CHOICES: [StickChoice; 4] = [
    StickChoice(StickMode::Keys8),
    StickChoice(StickMode::Keys4),
    StickChoice(StickMode::AnalogLeft),
    StickChoice(StickMode::AnalogRight),
];

const BREATH_PREVIEW_ALPHA: f32 = 0.5;
const WAVE_PREVIEW: [u8; 3] = [0x00, 0xb4, 0xff];
const SPECTRUM_PREVIEW: [u8; 3] = [0xa2, 0x59, 0xff];
const REACTIVE_PREVIEW: [u8; 3] = [0xf8, 0xb7, 0x00];
const STARLIGHT_PREVIEW: [u8; 3] = [0xe8, 0xe8, 0xee];

/// Whether the selected binding sends more than one action per press.
pub fn automates_input(action: Option<&Action>) -> bool {
    matches!(
        action,
        Some(Action::Macro { .. }) | Some(Action::HoldRepeat { .. })
    )
}

/// What the hold-repeat switch shows, and whether it can be flipped.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HoldRepeat {
    pub on: bool,
    pub enabled: bool,
}

/// Only a plain key can repeat. A hold-repeat that already wraps something
/// else reads as on, but the toggle stays dead.
pub fn hold_repeat_state(action: Option<&Action>) -> HoldRepeat {
    match action {
        Some(Action::Key { .. }) => HoldRepeat {
            on: false,
            enabled: true,
        },
        Some(Action::HoldRepeat { inner, .. }) => HoldRepeat {
            on: true,
            enabled: matches!(inner.as_ref(), Action::Key { .. }),
        },
        _ => HoldRepeat {
            on: false,
            enabled: false,
        },
    }
}

pub fn bind_readout(action: Option<&Action>, profiles: &[ProfileRow]) -> String {
    let label = switch_readout(action, profiles)
        .or_else(|| mouse_target_readout(action))
        .unwrap_or_else(|| bind_label(action));
    if label.is_empty() {
        String::from(theme::UNBOUND_PLACEHOLDER)
    } else {
        label
    }
}

fn mouse_target_readout(action: Option<&Action>) -> Option<String> {
    match action {
        Some(Action::Mouse { target }) => MOUSE_TARGETS
            .iter()
            .find(|(_, candidate)| candidate == target)
            .map(|(label, _)| String::from(*label)),
        Some(Action::HoldRepeat { inner, .. }) => mouse_target_readout(Some(inner)),
        _ => None,
    }
}

fn switch_readout(action: Option<&Action>, profiles: &[ProfileRow]) -> Option<String> {
    match action {
        Some(Action::SwitchProfile { profile }) => {
            let name = profiles
                .iter()
                .find(|row| &row.id == profile)
                .map_or(profile.as_str(), |row| row.name.as_str());
            Some(format!("{}{name}", theme::READOUT_SWITCH_PREFIX))
        }
        Some(Action::NextProfile) => Some(String::from(theme::READOUT_NEXT_PROFILE)),
        _ => None,
    }
}

/// The original Orbweaver's backlight, the one device with a fixed colour.
const SINGLE_COLOR_PREVIEW: [u8; 3] = [0, 255, 0];

/// The preview colour on an effect card, as a QML colour (`#AARRGGBB`).
/// Lights off shows the window's `background`.
pub fn effect_swatch_color(
    effect: LightingEffect,
    current: Option<[u8; 3]>,
    background: crate::draw::canvas::Color,
) -> String {
    let [r, g, b] = current.unwrap_or(theme::DEFAULT_LIGHT_COLOR);
    let argb = |[r, g, b]: [u8; 3], a: f32| {
        format!("#{:02x}{r:02x}{g:02x}{b:02x}", (a * 255.0).round() as u8)
    };
    match effect {
        LightingEffect::Static => argb([r, g, b], 1.0),
        LightingEffect::Breath => argb([r, g, b], BREATH_PREVIEW_ALPHA),
        LightingEffect::Reactive => argb(REACTIVE_PREVIEW, 1.0),
        LightingEffect::Starlight => argb(STARLIGHT_PREVIEW, 1.0),
        LightingEffect::Wave => argb(WAVE_PREVIEW, 1.0),
        LightingEffect::Spectrum => argb(SPECTRUM_PREVIEW, 1.0),
        LightingEffect::None => argb(background.rgb8(), 1.0),
    }
}

fn hex([r, g, b]: [u8; 3]) -> String {
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// A value's serde name: the same string the daemon and profiles use.
fn id_of<T: serde::Serialize>(value: &T) -> Value {
    serde_json::to_value(value).unwrap_or(Value::Null)
}

fn lighting_is_editable(app: &App) -> bool {
    app.phase == Phase::Running && app.openrazer
}

/// The one row that reads as selected: the profile last clicked or applied,
/// else the one the daemon's list marks active. Never two at once, even
/// while the list is a reply behind.
fn row_is_selected(app: &App, row: &ProfileRow) -> bool {
    match app
        .selected_profile_id
        .as_deref()
        .or(app.active_profile_id.as_deref())
    {
        Some(id) => id == row.id,
        None => row.is_active,
    }
}

/// The devices to offer: every connected one, and the shown one even while
/// it is unplugged.
fn picker_rows(app: &App) -> Vec<&crate::state::DeviceRow> {
    app.devices
        .iter()
        .filter(|row| row.present || Some(row.model) == app.device)
        .collect()
}

/// Which drawing the shown device gets.
pub fn drawing_kind(app: &App) -> draw::Kind {
    if app.shown_model() == Some(DeviceModel::NagaV3Pro) {
        // Until the mouse or the user says otherwise, the twelve-button
        // plate it comes with.
        draw::Kind::NagaV3Pro(app.side_plate.unwrap_or(SidePlate::Twelve))
    } else if app.shows_mouse() {
        draw::Kind::Mouse
    } else if app.shown_model() == Some(DeviceModel::V2Pro) {
        draw::Kind::V2Pro(app.stick_mode)
    } else if app.shown_model().is_some_and(DeviceModel::is_orbweaver) {
        draw::Kind::Orbweaver
    } else {
        draw::Kind::Keypad(app.model)
    }
}

pub fn scene(app: &App) -> draw::Scene {
    draw::Scene {
        kind: drawing_kind(app),
        bindings: app.bindings.clone(),
        selected: app.selected_key,
        hovered: app.hovered_key,
        faded: app.keypad_faded(),
        colors: app.colors,
    }
}

fn header(app: &App) -> Value {
    let rows = picker_rows(app);
    let pills: Vec<Value> = rows
        .iter()
        .map(|row| {
            json!({
                "model": id_of(&row.model),
                "name": row.name,
                "present": row.present,
                "shown": Some(row.model) == app.device,
                "battery": battery_json(row.battery),
            })
        })
        .collect();
    let shown_battery = rows
        .iter()
        .find(|row| Some(row.model) == app.device)
        .and_then(|row| row.battery);
    json!({
        "pills": pills,
        "picker": rows.len() >= 2,
        "pillText": app.device_pill_text(),
        "battery": battery_json(shown_battery),
        "live": app.device_present && app.model.is_some(),
        "menuOpen": app.menu_open,
    })
}

/// A device's charge for its header tab: the percentage, whether it is
/// charging, and whether it is low enough to warn about.
fn battery_json(battery: Option<venomap_core::types::Battery>) -> Value {
    match battery {
        Some(battery) => json!({
            "percent": battery.percent,
            "charging": battery.charging,
            "low": battery.is_low(),
        }),
        None => Value::Null,
    }
}

fn banner(app: &App) -> Value {
    let Some(banner) = app.banner() else {
        return Value::Null;
    };
    let (copy, fix) = match banner {
        Banner::Starting => (theme::BANNER_STARTING.to_string(), false),
        Banner::CouldNotStart(copy) => (copy, false),
        Banner::NoDevice => (theme::BANNER_NO_DEVICE.to_string(), false),
        Banner::Permission => (ErrorCode::Permission.user_message().to_string(), true),
        Banner::Disconnect => (ErrorCode::Disconnect.user_message().to_string(), false),
        Banner::GrabConflict { name } => {
            let base = ErrorCode::GrabConflict.user_message().to_string();
            match name {
                Some(n) => (format!("{base} — {n}"), false),
                None => (base, false),
            }
        }
        Banner::UnplugAfterFix => (theme::BANNER_UNPLUG_AFTER_FIX.to_string(), false),
        Banner::SignOut => (theme::BANNER_SIGN_OUT.to_string(), false),
        Banner::Other(msg) => (msg, false),
    };
    json!({ "text": copy, "fix": fix })
}

fn sidebar(app: &App) -> Value {
    let rows: Vec<Value> = app
        .profiles
        .iter()
        .map(|profile| {
            let selected = row_is_selected(app, profile);
            let renaming = app
                .renaming_profile
                .as_ref()
                .filter(|(id, _)| *id == profile.id)
                .map(|(_, name)| name.clone());
            json!({
                "id": profile.id,
                "name": profile.name,
                "color": hex(profile.color.unwrap_or(app.colors.text_faint.rgb8())),
                "selected": selected,
                "active": profile.is_active,
                "deletable": profile.can_delete,
                "revert": profile.is_active && profile.can_revert,
                "renaming": renaming,
                "exportFile": exchange::file_name(&profile.id),
            })
        })
        .collect();
    json!({
        "rows": rows,
        "newProfile": app.new_profile_name,
        "blank": app.blank_profile,
        "importName": app.import_draft.as_ref().map(|draft| draft.name.clone()),
    })
}

fn tab_id(tab: Tab) -> &'static str {
    match tab {
        Tab::Keys => "keys",
        Tab::Performance => "performance",
        Tab::Lighting => "lighting",
    }
}

fn tabs(app: &App) -> Value {
    let shown = app.shown_tab();
    Value::Array(
        app.tabs()
            .into_iter()
            .map(
                |(tab, label)| json!({ "id": tab_id(tab), "label": label, "active": tab == shown }),
            )
            .collect(),
    )
}

fn performance(app: &App) -> Value {
    let Some(performance) = app
        .performance
        .as_ref()
        .filter(|_| app.phase == Phase::Running)
    else {
        return Value::Null;
    };
    let stages: Vec<Value> = performance
        .dpi_stages
        .iter()
        .enumerate()
        .map(|(stage, _)| {
            json!({
                "number": stage + 1,
                "text": app.dpi_texts.get(stage).cloned().unwrap_or_default(),
                "active": stage == performance.active_stage,
                "live": app.dpi_now.is_some_and(|(_, now)| now == stage),
            })
        })
        .collect();
    let rates: Vec<Value> = app
        .caps()
        .map(|caps| caps.poll_rates)
        .unwrap_or(&[])
        .iter()
        .map(|hz| json!({ "hz": hz, "label": format!("{hz} Hz"), "selected": performance.poll_hz == *hz }))
        .collect();
    let now = match app.dpi_now {
        Some((dpi, stage)) => format!("Now {dpi} DPI, stage {}", stage + 1),
        None => String::new(),
    };
    json!({
        "stages": stages,
        "removable": performance.dpi_stages.len() > 1,
        "canAdd": performance.dpi_stages.len() < MAX_DPI_STAGES,
        "now": now,
        "rates": rates,
        "unapplied": app.performance_unapplied(),
    })
}

fn zone_label(zone: Zone) -> &'static str {
    zone.label()
}

fn lighting(app: &App) -> Value {
    let zones: Vec<Value> = app
        .caps()
        .map(|caps| caps.zones)
        .unwrap_or(&[])
        .iter()
        .map(|zone| {
            json!({
                "id": id_of(zone),
                "label": zone_label(*zone),
                "selected": app.zone == Some(*zone),
            })
        })
        .collect();
    let caps = app.caps().unwrap_or(venomap_core::devices::Caps::KEYPAD);
    // What the device shows: a profile made for another pad may ask for an
    // effect this one lacks.
    let shown_effect = caps.nearest_effect(app.lighting.effect);
    let shown_color = if caps.single_color {
        Some(SINGLE_COLOR_PREVIEW)
    } else {
        app.lighting.color
    };
    let effects: Vec<Value> = caps
        .effects
        .iter()
        .map(|effect| {
            json!({
                "id": id_of(effect),
                "label": effect_name(*effect),
                "selected": shown_effect == *effect,
                "preview": effect_swatch_color(*effect, shown_color, app.colors.background),
            })
        })
        .collect();
    let rgb = app.lighting.color.unwrap_or(theme::DEFAULT_LIGHT_COLOR);
    json!({
        "footer": app.lighting_footer_message(),
        "editable": lighting_is_editable(app),
        "zones": zones,
        "effects": effects,
        "columns": theme::EFFECT_GRID_COLUMNS,
        "brightness": app.lighting.brightness,
        "brightnessLabel": format!("{} {}%", theme::LABEL_BRIGHTNESS, app.lighting.brightness),
        "showColor": !caps.single_color && uses_color(shown_effect),
        "presets": theme::LIGHTING_PRESETS.iter().map(|rgb| hex(*rgb)).collect::<Vec<_>>(),
        "rgb": rgb,
        "hex": hex(rgb),
    })
}

fn inspector(app: &App) -> Value {
    let Some(key_id) = app.selected_key else {
        return json!({ "empty": true, "setupNote": app.setup_note });
    };
    let action = app.selected_action();
    let hold = hold_repeat_state(action.as_ref());
    let mut targets = MOUSE_TARGETS.iter().enumerate();
    let mouse_rows: Vec<Value> = MOUSE_ROWS
        .iter()
        .map(|length| {
            Value::Array(
                targets
                    .by_ref()
                    .take(*length)
                    .map(|(index, (label, _))| json!({ "index": index, "label": label }))
                    .collect(),
            )
        })
        .collect();
    let held: Vec<Value> = HELD_KEYS
        .iter()
        .enumerate()
        .map(|(index, (label, _))| json!({ "index": index, "label": label }))
        .collect();
    let choices: Vec<Value> = app
        .profile_choices()
        .into_iter()
        .map(|ProfileChoice { id, name }| json!({ "id": id, "name": name }))
        .collect();
    let dpi = app
        .caps()
        .is_some_and(|caps| caps.dpi_max.is_some())
        .then(|| json!({ "clutch": app.clutch_text }));
    let scroll_mode = app.caps().is_some_and(|caps| caps.scroll_mode);
    let stick = app.shows_stick_settings().then(|| {
        json!({
            "modes": STICK_CHOICES
                .iter()
                .map(|choice| json!({ "id": id_of(&choice.0), "label": choice.to_string() }))
                .collect::<Vec<_>>(),
            "mode": id_of(&app.stick_mode),
            "analogHint": app.stick_mode.is_analog(),
            "rotation": app.stick_rotation_deg,
            "rotationMax": STICK_ROTATION_MAX_DEG,
            "rotationStep": STICK_ROTATION_STEP_DEG,
        })
    });
    let steps = match &action {
        Some(Action::Macro { steps }) => Some(
            steps
                .iter()
                .enumerate()
                .map(|(index, step)| {
                    json!({
                        "label": format!("{}{}", theme::MACRO_STEP_PREFIX, index + 1),
                        "delay": step.delay_ms.to_string(),
                    })
                })
                .collect::<Vec<_>>(),
        ),
        _ => None,
    };
    json!({
        "empty": false,
        "setupNote": app.setup_note,
        "bound": action.is_some(),
        "category": match action.as_ref() {
            _ if stick.is_some() => "Thumbstick",
            Some(Action::Mouse { .. }) => "Mouse",
            Some(Action::SwitchProfile { .. } | Action::NextProfile) => "Switch profile",
            Some(Action::DpiUp | Action::DpiDown | Action::DpiCycle | Action::DpiClutch { .. }) => "DPI",
            Some(Action::ScrollModeToggle) => "Scroll wheel",
            Some(Action::Macro { .. }) => "Macro",
            _ => "Keyboard",
        },
        "title": key_display_name_for(app.model, key_id),
        "position": key_position_text_for(app.model, key_id),
        "readout": bind_readout(action.as_ref(), &app.profiles),
        "recording": app.recording,
        "recordLabel": if app.recording { theme::BUTTON_CANCEL } else { theme::BUTTON_RECORD_KEY },
        "combo": app.combo_text,
        "hold": { "on": hold.on, "enabled": hold.enabled },
        "heldKeys": held,
        "mouseRows": mouse_rows,
        "switchChoices": choices,
        "switchSelected": app.switch_target_choice().map(|choice| choice.id),
        "dpi": dpi,
        "scrollMode": scroll_mode,
        "stick": stick,
        "macro": steps,
        "automation": automates_input(action.as_ref()),
    })
}

fn menu(app: &App) -> Value {
    if !app.menu_open {
        return Value::Null;
    }
    let mut entries = Vec::new();
    if matches!(app.banner(), Some(Banner::Permission)) {
        entries.push(json!({
            "id": "fixPermissions",
            "label": theme::BUTTON_FIX_PERMISSIONS,
            "detail": theme::MENU_FIX_DETAIL,
            "destructive": false,
        }));
    }
    entries.push(json!({
        "id": "startAtLogin",
        "label": theme::MENU_START_AT_LOGIN,
        "detail": if app.start_at_login {
            theme::MENU_START_AT_LOGIN_ON
        } else {
            theme::MENU_START_AT_LOGIN_OFF
        },
        "destructive": false,
        "toggle": app.start_at_login,
    }));
    if let Some(on) = app.lighting_sync {
        entries.push(json!({
            "id": "lightingSync",
            "label": theme::MENU_LIGHTING_SYNC,
            "detail": if on {
                theme::MENU_LIGHTING_SYNC_ON
            } else {
                theme::MENU_LIGHTING_SYNC_OFF
            },
            "destructive": false,
            "toggle": on,
        }));
    }
    entries.push(json!({
        "id": "quit",
        "label": theme::BUTTON_QUIT,
        "detail": theme::MENU_QUIT_DETAIL,
        "destructive": true,
    }));
    Value::Array(entries)
}

/// The side plate picker, on a mouse that takes plates. The mouse reports
/// a plate only when one is swapped, so the user can say which is on.
fn side_plate(app: &App) -> Value {
    if app.shown_model() != Some(DeviceModel::NagaV3Pro) {
        return Value::Null;
    }
    let shown = app.side_plate.unwrap_or(SidePlate::Twelve);
    let plates: Vec<Value> = SidePlate::ALL
        .iter()
        .map(|plate| {
            let label = match plate {
                SidePlate::Two => "2 buttons",
                SidePlate::Six => "6 buttons",
                SidePlate::Twelve => "12 buttons",
            };
            json!({ "id": id_of(plate), "label": label, "selected": *plate == shown })
        })
        .collect();
    json!({ "plates": plates })
}

/// Everything the screens show.
pub fn view(app: &App) -> Value {
    let hint = if app.shows_mouse() {
        theme::MOUSE_HINT
    } else {
        theme::KEYPAD_HINT
    };
    let undo = app
        .undo
        .as_ref()
        .filter(|edit| {
            app.profile_id().as_ref() == Some(&edit.profile)
                && app.bindings.get(&edit.key) == edit.after.as_ref()
        })
        .map(|edit| {
            let key = key_display_name_for(app.model, edit.key);
            let before = bind_readout(edit.before.as_ref(), &app.profiles);
            let after = bind_readout(edit.after.as_ref(), &app.profiles);
            json!({"number": app.edit_number, "label": format!("{key}   {before} → {after}")})
        });
    json!({
        "theme": app.colors.to_json(),
        "appearance": app.appearance,
        "header": header(app),
        "banner": banner(app),
        "sidebar": sidebar(app),
        "tabs": tabs(app),
        "tab": tab_id(app.shown_tab()),
        "keysHint": hint,
        "sidePlate": side_plate(app),
        "performance": performance(app),
        "lighting": lighting(app),
        "showInspector": app.shows_keys(),
        "inspector": inspector(app),
        "status": { "live": app.phase == Phase::Running, "text": match app.phase {
            Phase::Running if app.lighting_in_flight > 0 => "Saving lighting…".to_owned(),
            Phase::Running => app.status_line(),
            Phase::Connecting => "Connecting to daemon…".to_owned(),
            Phase::FailedStart => "Daemon disconnected".to_owned(),
        } },
        "menu": menu(app),
        "recording": app.recording,
        "hovering": app.hovered_key.is_some(),
        "hoverLabel": app.hovered_key.map(|key| format!("{} · {}", key_display_name_for(app.model,key), bind_readout(app.bindings.get(&key), &app.profiles))),
        "pending": app.pending.is_some(),
        "saving": app.saving_before_switch,
        "dirty": app.performance_unapplied(),
        "lightingStatus": if app.lighting_in_flight > 0 { "Saving lighting…" } else if app.lighting_saved { "Lighting saved" } else { "Lighting changes apply immediately" },
        "undo": undo,
    })
}

fn text(arg: &Value) -> String {
    arg.as_str().unwrap_or_default().to_string()
}

fn number(arg: &Value) -> i64 {
    arg.as_i64()
        .or_else(|| arg.as_f64().map(|f| f.round() as i64))
        .unwrap_or_default()
}

fn index(arg: &Value) -> usize {
    usize::try_from(number(arg)).unwrap_or(usize::MAX)
}

fn pair(arg: &Value) -> (&Value, &Value) {
    (
        arg.get(0).unwrap_or(&Value::Null),
        arg.get(1).unwrap_or(&Value::Null),
    )
}

fn parse<T: serde::de::DeserializeOwned>(arg: &Value) -> Option<T> {
    serde_json::from_value(arg.clone()).ok()
}

/// What a screen asked for, as the message the state machine knows. `kind`
/// names the request; `arg` carries its value, if it has one.
pub fn intent(kind: &str, arg: &Value) -> Option<Message> {
    Some(match kind {
        "chooseTheme" => Message::ChooseTheme(parse(arg)?),
        "toggleMenu" => Message::ToggleMenu,
        "fixPermissions" => Message::FixPermissions,
        "quit" => Message::Quit,
        "startAtLogin" => Message::StartAtLoginToggle,
        "lightingSync" => Message::LightingSyncToggle,
        "importFile" => Message::ImportFile(arg.as_str()?.into()),
        "importNameChanged" => Message::ImportNameChanged(parse(arg)?),
        "submitImport" => Message::SubmitImport,
        "cancelImport" => Message::CancelImport,
        "exportProfile" => Message::ExportProfile {
            id: arg.get("id")?.as_str()?.to_owned(),
            path: arg.get("path")?.as_str()?.into(),
        },
        "systemPalette" => Message::SystemPalette(theme::SystemColors::from_json(arg)?),
        "closeRequested" => Message::CloseRequested,
        "selectDevice" => Message::SelectDevice(parse(arg)?),
        "selectTab" => Message::SelectTab(match arg.as_str()? {
            "keys" => Tab::Keys,
            "performance" => Tab::Performance,
            "lighting" => Tab::Lighting,
            _ => return None,
        }),
        "selectProfile" => Message::SelectProfile(text(arg)),
        "selectKey" => Message::SelectKey(parse(arg)?),
        "sidePlate" => Message::SidePlatePick(parse(arg)?),
        "deleteProfile" => Message::DeleteProfile(text(arg)),
        "startRename" => Message::StartRenameProfile(text(arg)),
        "renameChanged" => Message::RenameProfileNameChanged(text(arg)),
        "submitRename" => Message::SubmitRenameProfile,
        "cancelRename" => Message::CancelRenameProfile,
        "revert" => Message::RevertProfile,
        "resolvePending" => Message::ResolvePending(text(arg)),
        "undoBinding" => Message::UndoBinding,
        "startBlankProfile" => Message::StartBlankProfile,
        "startNewProfile" => Message::StartNewProfile,
        "newProfileChanged" => Message::NewProfileNameChanged(text(arg)),
        "submitNewProfile" => Message::SubmitNewProfile,
        "cancelNewProfile" => Message::CancelNewProfile,
        "record" => Message::Record,
        "stopRecord" => Message::StopRecord,
        "recordScroll" => Message::RecordScroll(parse(arg)?),
        "clearBinding" => Message::ClearBinding,
        "comboChanged" => Message::ComboChanged(text(arg)),
        "comboFocus" => Message::ComboFocusChanged(arg.as_bool().unwrap_or(false)),
        "holdRepeat" => Message::HoldRepeat(arg.as_bool()?),
        "heldKey" => Message::KeyPick(HELD_KEYS.get(index(arg))?.1),
        "mouse" => Message::MousePick(MOUSE_TARGETS.get(index(arg))?.1.clone()),
        "dpiAction" => Message::DeviceActionPick(match arg.as_str()? {
            "up" => Action::DpiUp,
            "down" => Action::DpiDown,
            "cycle" => Action::DpiCycle,
            _ => return None,
        }),
        "scrollModeToggle" => Message::DeviceActionPick(Action::ScrollModeToggle),
        "clutch" => Message::ClutchTextChanged(text(arg)),
        "nextProfile" => Message::NextProfilePick,
        "switchTo" => {
            let id = text(arg);
            Message::SwitchProfilePick(ProfileChoice {
                name: id.clone(),
                id,
            })
        }
        "stickMode" => Message::StickModePick(StickChoice(parse(arg)?)),
        "stickRotation" => Message::StickRotationChanged(number(arg) as i32),
        "stickRotationReleased" => Message::StickRotationReleased,
        "macroDelay" => {
            let (step, typed) = pair(arg);
            Message::MacroDelay(index(step), text(typed))
        }
        "deleteMacroStep" => Message::DeleteMacroStep(index(arg)),
        "addMacroStep" => Message::AddMacroStep,
        "zone" => Message::ZonePick(parse(arg)?),
        "effect" => Message::LightingEffect(EffectChoice(parse(arg)?)),
        "brightness" => Message::LightingBrightness(number(arg).clamp(0, 100) as u8),
        "color" => {
            let (channel, value) = pair(arg);
            Message::LightingColor(index(channel), number(value).clamp(0, 255) as u8)
        }
        "preset" => Message::LightingPreset(*theme::LIGHTING_PRESETS.get(index(arg))?),
        // A colour chosen in the colour dialog, as [r, g, b].
        "rgb" => {
            let channel = |i: usize| u8::try_from(number(arg.get(i)?)).ok();
            Message::LightingPreset([channel(0)?, channel(1)?, channel(2)?])
        }
        "dpiText" => {
            let (stage, typed) = pair(arg);
            Message::DpiText(index(stage), text(typed))
        }
        "dpiActive" => Message::DpiActiveStage(index(arg)),
        "performanceApply" => Message::PerformanceApply,
        "performanceDiscard" => Message::PerformanceDiscard,
        "dpiAdd" => Message::DpiAddStage,
        "dpiRemove" => Message::DpiRemoveStage(index(arg)),
        "pollRate" => Message::PollRatePick(u16::try_from(number(arg)).ok()?),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(id: &str, is_active: bool) -> crate::state::ProfileRow {
        crate::state::ProfileRow {
            id: id.into(),
            name: id.into(),
            is_active,
            can_revert: false,
            can_delete: false,
            color: None,
        }
    }

    fn highlighted(app: &App) -> Vec<String> {
        sidebar(app)["rows"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|r| r["selected"] == true)
            .map(|r| r["id"].as_str().unwrap().to_owned())
            .collect()
    }

    #[test]
    fn a_profile_the_daemon_applies_moves_the_highlight() {
        // WoW was clicked; then the daemon applied Path of Exile on its own
        // (a profile key, or the mouse coming back on its cable). Both rows
        // used to stay highlighted.
        let mut app = App {
            selected_profile_id: Some("wow".into()),
            active_profile_id: Some("wow".into()),
            profiles: vec![row("default", false), row("poe", false), row("wow", true)],
            ..App::default()
        };
        let _ = app.update(Message::IpcEvent {
            method: venomap_core::ipc::EventMethod::ProfileApplied,
            params: json!({ "id": "poe" }),
        });
        // The list is still a reply behind, marking WoW active.
        assert_eq!(highlighted(&app), ["poe"]);
        app.profiles = vec![row("default", false), row("poe", true), row("wow", false)];
        assert_eq!(highlighted(&app), ["poe"]);
    }

    #[test]
    fn a_click_highlights_only_the_clicked_row_before_the_reply() {
        let mut app = App {
            active_profile_id: Some("wow".into()),
            profiles: vec![row("default", false), row("wow", true)],
            ..App::default()
        };
        let _ = app.update(Message::SelectProfile("default".into()));
        assert_eq!(highlighted(&app), ["default"]);
    }

    #[test]
    fn every_mouse_target_sits_in_one_row() {
        assert_eq!(MOUSE_ROWS.iter().sum::<usize>(), MOUSE_TARGETS.len());
    }

    #[test]
    fn requests_with_values_become_their_messages() {
        assert!(matches!(
            intent("selectDevice", &json!("naga-left-handed")),
            Some(Message::SelectDevice(DeviceModel::NagaLeftHanded))
        ));
        assert!(matches!(
            intent("zone", &json!("logo")),
            Some(Message::ZonePick(Zone::Logo))
        ));
        assert!(matches!(
            intent("color", &json!([2, 300])),
            Some(Message::LightingColor(2, 255))
        ));
        assert!(matches!(
            intent("mouse", &json!(4)),
            Some(Message::MousePick(MouseTarget::Button {
                button: MouseButton::Forward
            }))
        ));
        assert!(intent("mouse", &json!(99)).is_none(), "no such chip");
        assert!(matches!(
            intent("rgb", &json!([1, 2, 3])),
            Some(Message::LightingPreset([1, 2, 3]))
        ));
        assert!(intent("rgb", &json!([1, 2, 300])).is_none(), "out of range");
        assert!(matches!(
            intent("sidePlate", &json!("six")),
            Some(Message::SidePlatePick(SidePlate::Six))
        ));
        assert!(intent("nonsense", &Value::Null).is_none());
    }

    #[test]
    fn ids_round_trip_through_the_view() {
        for effect in venomap_core::devices::ALL_EFFECTS.iter().copied() {
            let id = id_of(&effect);
            assert!(matches!(
                intent("effect", &id),
                Some(Message::LightingEffect(EffectChoice(e))) if e == effect
            ));
        }
        for choice in STICK_CHOICES {
            let id = id_of(&choice.0);
            assert!(matches!(
                intent("stickMode", &id),
                Some(Message::StickModePick(StickChoice(m))) if m == choice.0
            ));
        }
    }

    #[test]
    fn effect_previews_are_colours_qml_reads() {
        let background = theme::Colors::default().background;
        assert_eq!(
            effect_swatch_color(LightingEffect::Static, Some([255, 0, 16]), background),
            "#ffff0010"
        );
        assert_eq!(
            effect_swatch_color(LightingEffect::Breath, Some([255, 0, 16]), background),
            "#80ff0010"
        );
        assert_eq!(
            effect_swatch_color(LightingEffect::None, None, background),
            "#ff17171c"
        );
    }

    #[test]
    fn a_fresh_window_has_every_section() {
        let view = view(&App::default());
        for key in [
            "header",
            "banner",
            "sidebar",
            "tabs",
            "tab",
            "keysHint",
            "lighting",
            "inspector",
            "status",
        ] {
            assert!(view.get(key).is_some(), "{key}");
        }
        assert_eq!(view["inspector"]["empty"], true);
    }
}
