use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum DeviceModel {
    V2,
    Pro,
    /// The Tartarus V2 Pro (`1532:02eb`): 27 keys in rows of 6, 6, 6, 5 and 4,
    /// a gamepad-style thumbstick with a click, and no scroll wheel.
    #[serde(rename = "v2pro")]
    V2Pro,
    /// The Razer Naga Left-Handed Edition (`1532:008d`): a 12-button thumb
    /// grid, wheel tilt, two buttons behind the wheel and one underneath.
    #[serde(rename = "naga-left-handed")]
    NagaLeftHanded,
    /// The Razer Pro Click V2 (`1532:00d0` wired, `1532:00d1` through its
    /// receiver). Only its lighting, DPI and polling rate are set; its
    /// buttons are left alone.
    #[serde(rename = "pro-click-v2")]
    ProClickV2,
    /// The Razer Naga V3 Pro (`1532:00e7` wired, `1532:00e8` through its
    /// receiver), with its 12-button side plate: the grid, wheel tilt, two
    /// buttons behind the wheel and two on the left click's outer edge.
    #[serde(rename = "naga-v3-pro")]
    NagaV3Pro,
    /// The Razer Orbweaver (`1532:0113`): 20 keys in rows of 5, a thumb
    /// key, a mode button, a four-way thumb pad and no scroll wheel.
    #[serde(rename = "orbweaver")]
    Orbweaver,
    /// The Razer Orbweaver Chroma (`1532:0207`): the same pad with RGB
    /// lighting.
    #[serde(rename = "orbweaver-chroma")]
    OrbweaverChroma,
}

impl DeviceModel {
    pub const ALL: [DeviceModel; 8] = [
        DeviceModel::V2,
        DeviceModel::Pro,
        DeviceModel::V2Pro,
        DeviceModel::NagaLeftHanded,
        DeviceModel::ProClickV2,
        DeviceModel::NagaV3Pro,
        DeviceModel::Orbweaver,
        DeviceModel::OrbweaverChroma,
    ];
    pub const TARTARUS: [DeviceModel; 3] = [DeviceModel::V2, DeviceModel::Pro, DeviceModel::V2Pro];
    /// Every keypad, the models the shipped game profiles are for.
    pub const KEYPADS: [DeviceModel; 5] = [
        DeviceModel::V2,
        DeviceModel::Pro,
        DeviceModel::V2Pro,
        DeviceModel::Orbweaver,
        DeviceModel::OrbweaverChroma,
    ];

    pub fn is_orbweaver(self) -> bool {
        matches!(self, Self::Orbweaver | Self::OrbweaverChroma)
    }

    /// The model whose entry in a profile's `model_bindings` this one uses.
    pub fn layout_model(self) -> Self {
        self.spec().layout_model
    }

    pub fn spec(self) -> &'static crate::devices::DeviceSpec {
        crate::devices::spec(self)
    }

    /// The model's first USB product id, named when it is not plugged in.
    pub fn usb_pid(self) -> u16 {
        self.spec().pids[0]
    }

    /// Every USB product id the model comes as.
    pub fn usb_pids(self) -> &'static [u16] {
        self.spec().pids
    }

    pub fn from_usb_pid(pid: u16) -> Option<Self> {
        crate::devices::from_usb(crate::constants::USB_VID_RAZER, pid).map(|spec| spec.model)
    }

    /// Whether this model physically has `key`.
    pub fn has_key(self, key: KeyId) -> bool {
        (self.spec().has_key)(key)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
pub enum KeyId {
    #[serde(rename = "kp01")]
    Kp01,
    #[serde(rename = "kp02")]
    Kp02,
    #[serde(rename = "kp03")]
    Kp03,
    #[serde(rename = "kp04")]
    Kp04,
    #[serde(rename = "kp05")]
    Kp05,
    #[serde(rename = "kp06")]
    Kp06,
    #[serde(rename = "kp07")]
    Kp07,
    #[serde(rename = "kp08")]
    Kp08,
    #[serde(rename = "kp09")]
    Kp09,
    #[serde(rename = "kp10")]
    Kp10,
    #[serde(rename = "kp11")]
    Kp11,
    #[serde(rename = "kp12")]
    Kp12,
    #[serde(rename = "kp13")]
    Kp13,
    #[serde(rename = "kp14")]
    Kp14,
    #[serde(rename = "kp15")]
    Kp15,
    #[serde(rename = "kp16")]
    Kp16,
    #[serde(rename = "kp17")]
    Kp17,
    #[serde(rename = "kp18")]
    Kp18,
    #[serde(rename = "kp19")]
    Kp19,
    #[serde(rename = "kp20")]
    Kp20,
    #[serde(rename = "kp21")]
    Kp21,
    #[serde(rename = "kp22")]
    Kp22,
    #[serde(rename = "kp23")]
    Kp23,
    #[serde(rename = "kp24")]
    Kp24,
    #[serde(rename = "kp25")]
    Kp25,
    #[serde(rename = "kp26")]
    Kp26,
    #[serde(rename = "kp27")]
    Kp27,
    #[serde(rename = "wheel_up")]
    WheelUp,
    #[serde(rename = "wheel_down")]
    WheelDown,
    #[serde(rename = "wheel_click")]
    WheelClick,
    #[serde(rename = "mode")]
    Mode,
    #[serde(rename = "thumb_n")]
    ThumbN,
    #[serde(rename = "thumb_ne")]
    ThumbNe,
    #[serde(rename = "thumb_e")]
    ThumbE,
    #[serde(rename = "thumb_se")]
    ThumbSe,
    #[serde(rename = "thumb_s")]
    ThumbS,
    #[serde(rename = "thumb_sw")]
    ThumbSw,
    #[serde(rename = "thumb_w")]
    ThumbW,
    #[serde(rename = "thumb_nw")]
    ThumbNw,
    #[serde(rename = "analog_up")]
    AnalogUp,
    #[serde(rename = "analog_down")]
    AnalogDown,
    #[serde(rename = "analog_left")]
    AnalogLeft,
    #[serde(rename = "analog_right")]
    AnalogRight,
    /// The V2 Pro stick's diagonals, in 8-direction mode. Bound, a diagonal
    /// sends its own key; left unbound, it holds its two neighbours.
    #[serde(rename = "analog_up_right")]
    AnalogUpRight,
    #[serde(rename = "analog_down_right")]
    AnalogDownRight,
    #[serde(rename = "analog_down_left")]
    AnalogDownLeft,
    #[serde(rename = "analog_up_left")]
    AnalogUpLeft,
    #[serde(rename = "stick_click")]
    StickClick,
    /// The V2 Pro's three thumb buttons, top to bottom. They only report
    /// as their own keys while the pad is in driver mode (see the daemon's
    /// `v2pro_extra`); in normal mode they send plain letters.
    #[serde(rename = "thumb_button_1")]
    ThumbButton1,
    #[serde(rename = "thumb_button_2")]
    ThumbButton2,
    #[serde(rename = "thumb_button_3")]
    ThumbButton3,
    // The Naga Left-Handed's buttons: the thumb grid numbered as Razer
    // numbers it, the wheel tilt, the two buttons behind the wheel (front
    // and back) and the one on the underside.
    #[serde(rename = "naga_grid_01")]
    NagaGrid01,
    #[serde(rename = "naga_grid_02")]
    NagaGrid02,
    #[serde(rename = "naga_grid_03")]
    NagaGrid03,
    #[serde(rename = "naga_grid_04")]
    NagaGrid04,
    #[serde(rename = "naga_grid_05")]
    NagaGrid05,
    #[serde(rename = "naga_grid_06")]
    NagaGrid06,
    #[serde(rename = "naga_grid_07")]
    NagaGrid07,
    #[serde(rename = "naga_grid_08")]
    NagaGrid08,
    #[serde(rename = "naga_grid_09")]
    NagaGrid09,
    #[serde(rename = "naga_grid_10")]
    NagaGrid10,
    #[serde(rename = "naga_grid_11")]
    NagaGrid11,
    #[serde(rename = "naga_grid_12")]
    NagaGrid12,
    #[serde(rename = "naga_tilt_left")]
    NagaTiltLeft,
    #[serde(rename = "naga_tilt_right")]
    NagaTiltRight,
    #[serde(rename = "naga_top_front")]
    NagaTopFront,
    #[serde(rename = "naga_top_back")]
    NagaTopBack,
    #[serde(rename = "naga_bottom")]
    NagaBottom,
    /// The Naga V3 Pro's two buttons on the left click's outer edge, front
    /// and back.
    #[serde(rename = "naga_edge_front")]
    NagaEdgeFront,
    #[serde(rename = "naga_edge_back")]
    NagaEdgeBack,
}

impl KeyId {
    /// Every physical key: the V2 and Pro keys in declaration order, then the
    /// V2 Pro's own keys.
    /// 20 grid keys + 3 wheel + mode + 8 thumb directions + 4 analog = 36,
    /// plus the V2 Pro's 7 extra keys, stick click and 3 thumb buttons = 47,
    /// plus the Naga Left-Handed's 17 buttons = 64.
    /// Used by exhaustive tests and by the keypad widget's geometry check.
    pub const ALL: [KeyId; 70] = [
        KeyId::Kp01,
        KeyId::Kp02,
        KeyId::Kp03,
        KeyId::Kp04,
        KeyId::Kp05,
        KeyId::Kp06,
        KeyId::Kp07,
        KeyId::Kp08,
        KeyId::Kp09,
        KeyId::Kp10,
        KeyId::Kp11,
        KeyId::Kp12,
        KeyId::Kp13,
        KeyId::Kp14,
        KeyId::Kp15,
        KeyId::Kp16,
        KeyId::Kp17,
        KeyId::Kp18,
        KeyId::Kp19,
        KeyId::Kp20,
        KeyId::WheelUp,
        KeyId::WheelDown,
        KeyId::WheelClick,
        KeyId::Mode,
        KeyId::ThumbN,
        KeyId::ThumbNe,
        KeyId::ThumbE,
        KeyId::ThumbSe,
        KeyId::ThumbS,
        KeyId::ThumbSw,
        KeyId::ThumbW,
        KeyId::ThumbNw,
        KeyId::AnalogUp,
        KeyId::AnalogDown,
        KeyId::AnalogLeft,
        KeyId::AnalogRight,
        KeyId::AnalogUpRight,
        KeyId::AnalogDownRight,
        KeyId::AnalogDownLeft,
        KeyId::AnalogUpLeft,
        KeyId::Kp21,
        KeyId::Kp22,
        KeyId::Kp23,
        KeyId::Kp24,
        KeyId::Kp25,
        KeyId::Kp26,
        KeyId::Kp27,
        KeyId::StickClick,
        KeyId::ThumbButton1,
        KeyId::ThumbButton2,
        KeyId::ThumbButton3,
        KeyId::NagaGrid01,
        KeyId::NagaGrid02,
        KeyId::NagaGrid03,
        KeyId::NagaGrid04,
        KeyId::NagaGrid05,
        KeyId::NagaGrid06,
        KeyId::NagaGrid07,
        KeyId::NagaGrid08,
        KeyId::NagaGrid09,
        KeyId::NagaGrid10,
        KeyId::NagaGrid11,
        KeyId::NagaGrid12,
        KeyId::NagaTiltLeft,
        KeyId::NagaTiltRight,
        KeyId::NagaTopFront,
        KeyId::NagaTopBack,
        KeyId::NagaBottom,
        KeyId::NagaEdgeFront,
        KeyId::NagaEdgeBack,
    ];

    /// The Naga Left-Handed's buttons.
    pub fn is_naga(self) -> bool {
        matches!(
            self,
            Self::NagaGrid01
                | Self::NagaGrid02
                | Self::NagaGrid03
                | Self::NagaGrid04
                | Self::NagaGrid05
                | Self::NagaGrid06
                | Self::NagaGrid07
                | Self::NagaGrid08
                | Self::NagaGrid09
                | Self::NagaGrid10
                | Self::NagaGrid11
                | Self::NagaGrid12
                | Self::NagaTiltLeft
                | Self::NagaTiltRight
                | Self::NagaTopFront
                | Self::NagaTopBack
                | Self::NagaBottom
                | Self::NagaEdgeFront
                | Self::NagaEdgeBack
        )
    }

    /// A Naga thumb grid key's number, 1 to 12.
    pub fn naga_grid_number(self) -> Option<usize> {
        const GRID: [KeyId; 12] = [
            KeyId::NagaGrid01,
            KeyId::NagaGrid02,
            KeyId::NagaGrid03,
            KeyId::NagaGrid04,
            KeyId::NagaGrid05,
            KeyId::NagaGrid06,
            KeyId::NagaGrid07,
            KeyId::NagaGrid08,
            KeyId::NagaGrid09,
            KeyId::NagaGrid10,
            KeyId::NagaGrid11,
            KeyId::NagaGrid12,
        ];
        GRID.iter()
            .position(|key| *key == self)
            .map(|index| index + 1)
    }

    /// The Naga V3 Pro's buttons on the left click's edge.
    pub fn is_naga_edge(self) -> bool {
        matches!(self, Self::NagaEdgeFront | Self::NagaEdgeBack)
    }

    /// The wheel tilt, which only reports through the mouse's raw HID
    /// report and so has nothing of its own to pass on when unbound.
    pub fn is_tilt(self) -> bool {
        matches!(self, Self::NagaTiltLeft | Self::NagaTiltRight)
    }

    /// Keys the Tartarus V2 and Pro lack. All are on the V2 Pro; the
    /// Orbweaver has `Kp24` too, as its twentieth face key.
    pub fn is_v2_pro_only(self) -> bool {
        matches!(
            self,
            Self::Kp21
                | Self::Kp22
                | Self::Kp23
                | Self::Kp24
                | Self::Kp25
                | Self::Kp26
                | Self::Kp27
                | Self::StickClick
                | Self::ThumbButton1
                | Self::ThumbButton2
                | Self::ThumbButton3
        )
    }

    /// The V2 Pro's three thumb buttons.
    pub fn is_thumb_button(self) -> bool {
        matches!(
            self,
            Self::ThumbButton1 | Self::ThumbButton2 | Self::ThumbButton3
        )
    }

    /// The thumbstick's directions and its click.
    pub fn is_stick(self) -> bool {
        self.is_analog() || self == Self::StickClick
    }

    pub fn is_analog(self) -> bool {
        matches!(
            self,
            Self::AnalogUp
                | Self::AnalogDown
                | Self::AnalogLeft
                | Self::AnalogRight
                | Self::AnalogUpRight
                | Self::AnalogDownRight
                | Self::AnalogDownLeft
                | Self::AnalogUpLeft
        )
    }

    /// The stick's diagonals, which only 8-direction mode reads.
    pub fn is_stick_diagonal(self) -> bool {
        matches!(
            self,
            Self::AnalogUpRight | Self::AnalogDownRight | Self::AnalogDownLeft | Self::AnalogUpLeft
        )
    }

    /// The four directions the Tartarus V2's thumb pad and the Tartarus
    /// Pro's stick send on their own. The diagonals never fire on either:
    /// a corner push holds two of these at once.
    pub fn is_cardinal_thumb(self) -> bool {
        matches!(
            self,
            Self::ThumbN | Self::ThumbE | Self::ThumbS | Self::ThumbW
        )
    }

    pub fn is_thumb(self) -> bool {
        matches!(
            self,
            Self::ThumbN
                | Self::ThumbNe
                | Self::ThumbE
                | Self::ThumbSe
                | Self::ThumbS
                | Self::ThumbSw
                | Self::ThumbW
                | Self::ThumbNw
        )
    }

    pub(crate) fn from_binding_key(key: &str) -> Option<Self> {
        serde_json::from_value(serde_json::Value::String(key.to_owned())).ok()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum KeyToken {
    A,
    B,
    C,
    D,
    E,
    F,
    G,
    H,
    I,
    J,
    K,
    L,
    M,
    N,
    O,
    P,
    Q,
    R,
    S,
    T,
    U,
    V,
    W,
    X,
    Y,
    Z,
    #[serde(rename = "0")]
    Num0,
    #[serde(rename = "1")]
    Num1,
    #[serde(rename = "2")]
    Num2,
    #[serde(rename = "3")]
    Num3,
    #[serde(rename = "4")]
    Num4,
    #[serde(rename = "5")]
    Num5,
    #[serde(rename = "6")]
    Num6,
    #[serde(rename = "7")]
    Num7,
    #[serde(rename = "8")]
    Num8,
    #[serde(rename = "9")]
    Num9,
    F1,
    F2,
    F3,
    F4,
    F5,
    F6,
    F7,
    F8,
    F9,
    F10,
    F11,
    F12,
    Escape,
    Tab,
    Backspace,
    Enter,
    Space,
    Insert,
    Delete,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    Minus,
    Equal,
    LeftBrace,
    RightBracket,
    Backslash,
    Semicolon,
    Apostrophe,
    Grave,
    Comma,
    Dot,
    Slash,
    #[serde(rename = "num0")]
    NumPad0,
    #[serde(rename = "num1")]
    NumPad1,
    #[serde(rename = "num2")]
    NumPad2,
    #[serde(rename = "num3")]
    NumPad3,
    #[serde(rename = "num4")]
    NumPad4,
    #[serde(rename = "num5")]
    NumPad5,
    #[serde(rename = "num6")]
    NumPad6,
    #[serde(rename = "num7")]
    NumPad7,
    #[serde(rename = "num8")]
    NumPad8,
    #[serde(rename = "num9")]
    NumPad9,
    NumEnter,
    NumPlus,
    NumMinus,
    NumSlash,
    NumStar,
    NumDot,
    PrintScreen,
    ScrollLock,
    Pause,
    CapsLock,
    NumLock,
    VolumeUp,
    VolumeDown,
    Mute,
    /// The modifier keys as keys in their own right: held for sprint,
    /// crouch or walk in most games. Serialised as `leftshift`, `leftctrl`
    /// and `leftalt`.
    LeftShift,
    LeftCtrl,
    LeftAlt,
    /// Keys a mouse button often sends: F13 to F24 reach no keyboard key,
    /// so apps can bind them freely.
    F13,
    F14,
    F15,
    F16,
    F17,
    F18,
    F19,
    F20,
    F21,
    F22,
    F23,
    F24,
    /// The Super (Windows) key as a key of its own.
    LeftMeta,
    PlayPause,
    NextSong,
    PreviousSong,
}

/// Every key the remapper can send, in the order the enum declares them.
/// The daemon registers each one on its virtual keyboard and the keycap
/// labels name each one, so both read this single list.
pub const ALL_KEY_TOKENS: &[KeyToken] = &[
    KeyToken::A,
    KeyToken::B,
    KeyToken::C,
    KeyToken::D,
    KeyToken::E,
    KeyToken::F,
    KeyToken::G,
    KeyToken::H,
    KeyToken::I,
    KeyToken::J,
    KeyToken::K,
    KeyToken::L,
    KeyToken::M,
    KeyToken::N,
    KeyToken::O,
    KeyToken::P,
    KeyToken::Q,
    KeyToken::R,
    KeyToken::S,
    KeyToken::T,
    KeyToken::U,
    KeyToken::V,
    KeyToken::W,
    KeyToken::X,
    KeyToken::Y,
    KeyToken::Z,
    KeyToken::Num0,
    KeyToken::Num1,
    KeyToken::Num2,
    KeyToken::Num3,
    KeyToken::Num4,
    KeyToken::Num5,
    KeyToken::Num6,
    KeyToken::Num7,
    KeyToken::Num8,
    KeyToken::Num9,
    KeyToken::F1,
    KeyToken::F2,
    KeyToken::F3,
    KeyToken::F4,
    KeyToken::F5,
    KeyToken::F6,
    KeyToken::F7,
    KeyToken::F8,
    KeyToken::F9,
    KeyToken::F10,
    KeyToken::F11,
    KeyToken::F12,
    KeyToken::Escape,
    KeyToken::Tab,
    KeyToken::Backspace,
    KeyToken::Enter,
    KeyToken::Space,
    KeyToken::Insert,
    KeyToken::Delete,
    KeyToken::Home,
    KeyToken::End,
    KeyToken::PageUp,
    KeyToken::PageDown,
    KeyToken::Up,
    KeyToken::Down,
    KeyToken::Left,
    KeyToken::Right,
    KeyToken::Minus,
    KeyToken::Equal,
    KeyToken::LeftBrace,
    KeyToken::RightBracket,
    KeyToken::Backslash,
    KeyToken::Semicolon,
    KeyToken::Apostrophe,
    KeyToken::Grave,
    KeyToken::Comma,
    KeyToken::Dot,
    KeyToken::Slash,
    KeyToken::NumPad0,
    KeyToken::NumPad1,
    KeyToken::NumPad2,
    KeyToken::NumPad3,
    KeyToken::NumPad4,
    KeyToken::NumPad5,
    KeyToken::NumPad6,
    KeyToken::NumPad7,
    KeyToken::NumPad8,
    KeyToken::NumPad9,
    KeyToken::NumEnter,
    KeyToken::NumPlus,
    KeyToken::NumMinus,
    KeyToken::NumSlash,
    KeyToken::NumStar,
    KeyToken::NumDot,
    KeyToken::PrintScreen,
    KeyToken::ScrollLock,
    KeyToken::Pause,
    KeyToken::CapsLock,
    KeyToken::NumLock,
    KeyToken::VolumeUp,
    KeyToken::VolumeDown,
    KeyToken::Mute,
    KeyToken::LeftShift,
    KeyToken::LeftCtrl,
    KeyToken::LeftAlt,
    KeyToken::F13,
    KeyToken::F14,
    KeyToken::F15,
    KeyToken::F16,
    KeyToken::F17,
    KeyToken::F18,
    KeyToken::F19,
    KeyToken::F20,
    KeyToken::F21,
    KeyToken::F22,
    KeyToken::F23,
    KeyToken::F24,
    KeyToken::LeftMeta,
    KeyToken::PlayPause,
    KeyToken::NextSong,
    KeyToken::PreviousSong,
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Modifier {
    Ctrl,
    Shift,
    Alt,
    Super,
    CtrlR,
    ShiftR,
    AltR,
    SuperR,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
    Back,
    Forward,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScrollDir {
    Up,
    Down,
    /// Sideways, as a tilted wheel scrolls.
    Left,
    Right,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Edge {
    Down,
    Up,
    Tap,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(untagged)]
pub enum MouseTarget {
    Button { button: MouseButton },
    Scroll { scroll: ScrollDir },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "lowercase")]
pub enum MacroKind {
    Key {
        key: KeyToken,
        modifiers: Vec<Modifier>,
    },
    Mouse {
        #[serde(flatten)]
        target: MouseTarget,
    },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MacroStep {
    #[serde(flatten)]
    pub kind: MacroKind,
    pub edge: Edge,
    pub delay_ms: u32,
}

fn default_hold_repeat_rate_ms() -> u32 {
    crate::constants::HOLD_REPEAT_RATE_DEFAULT_MS
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum Action {
    Key {
        key: KeyToken,
        modifiers: Vec<Modifier>,
    },
    Macro {
        steps: Vec<MacroStep>,
    },
    Mouse {
        #[serde(flatten)]
        target: MouseTarget,
    },
    HoldRepeat {
        inner: Box<Action>,
        #[serde(default = "default_hold_repeat_rate_ms")]
        rate_ms: u32,
    },
    /// Makes the named profile live. The engine only records the request;
    /// the daemon carries it out. See `RemapEngine::take_profile_switch`.
    SwitchProfile {
        profile: String,
    },
    /// Steps to the next profile in list order, wrapping at the end.
    NextProfile,
    /// The next DPI stage up, stopping at the last. Like a profile switch,
    /// the engine only records it and the daemon sets the DPI.
    DpiUp,
    /// The next DPI stage down, stopping at the first.
    DpiDown,
    /// The next DPI stage up, wrapping from the last to the first.
    DpiCycle,
    /// This DPI while the key is held, then back to the stage's DPI.
    DpiClutch {
        dpi: u16,
    },
    /// Switches the scroll wheel between tactile and free spin. Like a DPI
    /// key, the engine only records it and the daemon sets the mode.
    ScrollModeToggle,
}

impl Action {
    /// Whether the action changes the DPI, which only a device with DPI
    /// settings can carry out.
    pub fn is_dpi(&self) -> bool {
        matches!(
            self,
            Action::DpiUp | Action::DpiDown | Action::DpiCycle | Action::DpiClutch { .. }
        )
    }
}

/// A profile change a key asked for. The remap engine records it and the
/// daemon carries it out, because only the daemon can load and activate a
/// profile.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ProfileSwitch {
    To(String),
    Next,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum LightingEffect {
    Static,
    Wave,
    Spectrum,
    Breath,
    Reactive,
    Starlight,
    None,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Lighting {
    pub effect: LightingEffect,
    pub brightness: u8,
    #[serde(default)]
    pub color: Option<[u8; 3]>,
}

/// A lighting zone of a device lit in parts. A device without zones is lit
/// as a whole by the profile's `lighting`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Zone {
    Logo,
    /// The scroll wheel.
    Scroll,
    /// A mouse's thumb grid (OpenRazer's `right` zone on the Naga
    /// Left-Handed).
    Grid,
}

impl Zone {
    pub const ALL: [Zone; 3] = [Zone::Logo, Zone::Scroll, Zone::Grid];

    pub fn label(self) -> &'static str {
        match self {
            Zone::Logo => "Logo",
            Zone::Scroll => "Scroll wheel",
            Zone::Grid => "Thumb grid",
        }
    }
}

/// DPI stages and polling rate, for a device that has them.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Performance {
    /// One to [`crate::constants::MAX_DPI_STAGES`] DPI values, lowest first
    /// by convention. DPI up and down step through them.
    pub dpi_stages: Vec<u16>,
    /// The stage applied with the profile.
    pub active_stage: usize,
    pub poll_hz: u16,
}

impl Default for Performance {
    fn default() -> Self {
        Self {
            dpi_stages: vec![800, 1800, 3200],
            active_stage: 1,
            poll_hz: 1000,
        }
    }
}

impl Performance {
    pub fn dpi_at(&self, stage: usize) -> Option<u16> {
        self.dpi_stages.get(stage).copied()
    }

    pub fn active_dpi(&self) -> Option<u16> {
        self.dpi_at(self.active_stage)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum GameId {
    Default,
    /// Games the pack no longer ships a profile for. The variants stay so a
    /// copy saved by an earlier version still loads, as a custom profile.
    LeagueOfLegends,
    #[serde(rename = "dota-2")]
    Dota2,
    WorldOfWarcraft,
    FinalFantasyXiv,
    PathOfExile,
    #[serde(rename = "path-of-exile-2")]
    PathOfExile2,
    #[serde(rename = "overwatch-2")]
    Overwatch2,
    Valorant,
    #[serde(rename = "counter-strike-2")]
    CounterStrike2,
    ApexLegends,
    Fortnite,
    #[serde(rename = "diablo-4")]
    Diablo4,
    EldenRing,
    #[serde(rename = "guild-wars-2")]
    GuildWars2,
    ElderScrollsOnline,
    Minecraft,
    Deadlock,
    /// A profile the user made, not one from the shipped pack.
    Custom,
}

/// A wireless device's charge, as OpenRazer reads it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct Battery {
    /// 0 to 100.
    pub percent: u8,
    pub charging: bool,
}

impl Battery {
    /// At or below this charge, a device that is not charging is low: the
    /// window shows it in red and the desktop is told once.
    pub const LOW_PERCENT: u8 = 15;

    pub fn is_low(&self) -> bool {
        !self.charging && self.percent <= Self::LOW_PERCENT
    }
}

/// Whether to tell the desktop a device's battery is low, given its latest
/// reading. `warned` is kept between readings so the warning comes once per
/// discharge: charging, or a charge back above the line, arms it again. A
/// device that is gone or cannot be read changes nothing.
pub fn low_battery_alert(warned: &mut bool, battery: Option<Battery>) -> bool {
    let Some(battery) = battery else {
        return false;
    };
    if !battery.is_low() {
        *warned = false;
        return false;
    }
    !std::mem::replace(warned, true)
}

/// A swappable side plate, on the mice that take one (the Naga V3 Pro).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SidePlate {
    /// Two buttons, which send the mouse's own Back and Forward: they are
    /// not remapped.
    Two,
    /// Six buttons in a ring, sending the twelve-button plate's 1 to 6.
    Six,
    /// Twelve buttons in four rows of three.
    Twelve,
}

impl SidePlate {
    pub const ALL: [SidePlate; 3] = [SidePlate::Two, SidePlate::Six, SidePlate::Twelve];

    /// Whether `key` is on the mouse with this plate on. Only the grid
    /// changes with the plate; every other key is always there.
    pub fn has(self, key: KeyId) -> bool {
        let Some(number) = key.naga_grid_number() else {
            return true;
        };
        match self {
            SidePlate::Two => false,
            SidePlate::Six => number <= 6,
            SidePlate::Twelve => true,
        }
    }
}

/// What the thumbstick does, chosen per profile.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum StickMode {
    /// Each direction presses its key. A diagonal holds two.
    #[default]
    Keys8,
    /// Only the direction pushed furthest presses its key.
    Keys4,
    /// Games get the stick as the left stick of a virtual controller.
    AnalogLeft,
    /// Games get the stick as the right stick of a virtual controller.
    AnalogRight,
}

impl StickMode {
    pub const ALL: [StickMode; 4] = [
        StickMode::Keys8,
        StickMode::Keys4,
        StickMode::AnalogLeft,
        StickMode::AnalogRight,
    ];

    pub fn is_analog(self) -> bool {
        matches!(self, Self::AnalogLeft | Self::AnalogRight)
    }

    fn is_default(&self) -> bool {
        *self == Self::default()
    }
}

#[derive(Debug, Deserialize)]
struct ProfileDe {
    id: String,
    name: String,
    game: GameId,
    device_models: Vec<DeviceModel>,
    bindings: BTreeMap<String, Action>,
    #[serde(default)]
    model_bindings: BTreeMap<DeviceModel, BTreeMap<String, Action>>,
    #[serde(default)]
    stick_mode: StickMode,
    lighting: Lighting,
    #[serde(default)]
    setup_note: Option<String>,
    #[serde(default)]
    shipped_revision: Option<String>,
    #[serde(default)]
    performance: Option<Performance>,
    #[serde(default)]
    zones: BTreeMap<Zone, Lighting>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(from = "ProfileDe")]
pub struct Profile {
    pub id: String,
    pub name: String,
    pub game: GameId,
    pub device_models: Vec<DeviceModel>,
    pub bindings: BTreeMap<KeyId, Action>,
    /// A layout of its own for one model, used on that model instead of
    /// `bindings`. The V2 Pro's face is shaped differently from the V2's, so
    /// a shipped profile can place its keys for that pad on their own. A
    /// model without an entry here uses `bindings`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub model_bindings: BTreeMap<DeviceModel, BTreeMap<KeyId, Action>>,
    /// What the thumbstick does with this profile. Rotation is not here: it
    /// is about the player's hand, so it is one setting for every profile.
    #[serde(default, skip_serializing_if = "StickMode::is_default")]
    pub stick_mode: StickMode,
    pub lighting: Lighting,
    /// A one-line step the player must take in the game before this layout
    /// works, such as adding a second key for an action that defaults to a
    /// bare Shift or Ctrl, which the pad cannot send. Only some profiles
    /// need one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub setup_note: Option<String>,
    /// Set only on a user's copy of a shipped profile that the user has not
    /// changed, and holds the revision of the shipped content it came from.
    /// When the pack ships a new layout, such a copy is replaced; an edited
    /// copy has `None` here and is never touched. See `store::copy_on_apply`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub shipped_revision: Option<String>,
    /// DPI stages and polling rate, for a device that has them. A profile
    /// without them leaves the device's own settings alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub performance: Option<Performance>,
    /// Lighting of each zone, for a device lit in zones. A zone without an
    /// entry uses `lighting`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub zones: BTreeMap<Zone, Lighting>,
    #[serde(skip)]
    pub(crate) unknown_key_ids: bool,
}

impl Profile {
    /// The lighting of one zone: its own, or the profile's whole lighting.
    pub fn zone_lighting(&self, zone: Zone) -> &Lighting {
        self.zones.get(&zone).unwrap_or(&self.lighting)
    }
}

impl From<ProfileDe> for Profile {
    fn from(raw: ProfileDe) -> Self {
        let mut unknown_key_ids = false;
        let mut parse = |raw: BTreeMap<String, Action>| {
            let mut out = BTreeMap::new();
            for (key, action) in raw {
                match KeyId::from_binding_key(&key) {
                    Some(id) => {
                        out.insert(id, action);
                    }
                    None => unknown_key_ids = true,
                }
            }
            out
        };
        let bindings = parse(raw.bindings);
        let model_bindings = raw
            .model_bindings
            .into_iter()
            .map(|(model, layout)| (model, parse(layout)))
            .collect();
        Self {
            id: raw.id,
            name: raw.name,
            game: raw.game,
            device_models: raw.device_models,
            bindings,
            model_bindings,
            stick_mode: raw.stick_mode,
            lighting: raw.lighting,
            setup_note: raw.setup_note,
            shipped_revision: raw.shipped_revision,
            performance: raw.performance,
            zones: raw.zones,
            unknown_key_ids,
        }
    }
}

#[cfg(test)]
mod battery_tests {
    use super::*;

    fn at(percent: u8, charging: bool) -> Option<Battery> {
        Some(Battery { percent, charging })
    }

    #[test]
    fn the_low_battery_warning_comes_once_per_discharge() {
        let mut warned = false;
        assert!(!low_battery_alert(&mut warned, at(40, false)));
        assert!(!low_battery_alert(&mut warned, at(16, false)));
        assert!(low_battery_alert(&mut warned, at(15, false)), "hits 15%");
        assert!(!low_battery_alert(&mut warned, at(14, false)), "only once");
        assert!(!low_battery_alert(&mut warned, None), "gone: nothing");
        assert!(
            !low_battery_alert(&mut warned, at(12, false)),
            "back: still once"
        );
        assert!(
            !low_battery_alert(&mut warned, at(12, true)),
            "charging re-arms it"
        );
        assert!(
            low_battery_alert(&mut warned, at(12, false)),
            "unplugged low again"
        );
        assert!(!low_battery_alert(&mut warned, at(60, false)));
        assert!(low_battery_alert(&mut warned, at(9, false)));
    }
}
