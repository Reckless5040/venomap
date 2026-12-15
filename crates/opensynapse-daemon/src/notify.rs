//! Desktop notifications, through the freedesktop notification service
//! every desktop runs on the session bus.

use std::collections::HashMap;
use std::time::Duration;
use zbus::zvariant::Value;

const BUS_NAME: &str = "org.freedesktop.Notifications";
const OBJECT_PATH: &str = "/org/freedesktop/Notifications";
const APP_NAME: &str = "OpenSynapse";
const APP_ICON: &str = "opensynapse";
/// A desktop without a notification service must not hold the caller up.
const TIMEOUT: Duration = Duration::from_secs(3);
/// The freedesktop spec's "normal" urgency.
const URGENCY_NORMAL: u8 = 1;
/// Let the desktop decide how long it stays up.
const EXPIRE_DEFAULT: i32 = -1;

/// The low battery warning's title and text.
pub fn low_battery_text(device: &str, percent: u8) -> (String, String) {
    (
        format!("{device} battery low"),
        format!("{percent}% left. Plug it in to charge."),
    )
}

/// Shows a notification. Fails quietly where the desktop has no service.
pub fn send(summary: &str, body: &str) -> zbus::Result<()> {
    let conn = zbus::blocking::connection::Builder::session()?
        .method_timeout(TIMEOUT)
        .build()?;
    let mut hints: HashMap<&str, Value> = HashMap::new();
    hints.insert("urgency", Value::U8(URGENCY_NORMAL));
    hints.insert("category", Value::from("device"));
    let actions: Vec<&str> = Vec::new();
    conn.call_method(
        Some(BUS_NAME),
        OBJECT_PATH,
        Some(BUS_NAME),
        "Notify",
        &(
            APP_NAME,
            0u32,
            APP_ICON,
            summary,
            body,
            actions,
            hints,
            EXPIRE_DEFAULT,
        ),
    )?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_low_battery_warning_names_the_device_and_its_charge() {
        let (summary, body) = low_battery_text("Naga V3 Pro", 15);
        assert_eq!(summary, "Naga V3 Pro battery low");
        assert_eq!(body, "15% left. Plug it in to charge.");
    }
}
