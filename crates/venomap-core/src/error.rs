use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
    Permission,
    Disconnect,
    Lighting,
    GrabConflict,
    InvalidProfile,
    UnknownKey,
    RecordBusy,
    NotFound,
    Io,
    AlreadyRunning,
    /// A profile made for another device model.
    WrongDevice,
}

impl ErrorCode {
    pub fn wire_name(self) -> &'static str {
        match self {
            Self::Permission => "permission",
            Self::Disconnect => "disconnect",
            Self::Lighting => "lighting",
            Self::GrabConflict => "grab_conflict",
            Self::InvalidProfile => "invalid_profile",
            Self::UnknownKey => "unknown_key",
            Self::RecordBusy => "record_busy",
            Self::NotFound => "not_found",
            Self::Io => "io",
            Self::AlreadyRunning => "already_running",
            Self::WrongDevice => "wrong_device",
        }
    }

    pub fn log_line(self, os: Option<&str>) -> String {
        format!(
            "{} {} os={}",
            self.wire_name(),
            self.user_message(),
            os.unwrap_or("")
        )
    }

    pub fn user_message(self) -> &'static str {
        match self {
            Self::Permission => "Venomap can’t talk to your device yet.",
            Self::Disconnect => "Your device disconnected.",
            Self::Lighting => "Lighting needs OpenRazer or OpenRGB.",
            Self::GrabConflict => {
                "Something else is using your device. Quit that app and reopen Venomap."
            }
            Self::InvalidProfile => {
                "That profile file is damaged. Revert to shipped or pick another."
            }
            Self::UnknownKey => "That key isn’t on this device.",
            Self::RecordBusy => "Already recording. Press a key or click Cancel.",
            Self::NotFound => "That profile isn’t installed.",
            Self::Io => "Venomap couldn’t save. Try again.",
            Self::AlreadyRunning => "already_running",
            Self::WrongDevice => "That profile is for another device.",
        }
    }
}
