//! The one object QML talks to. It owns the window's state ([`App`]),
//! publishes what the screens show as JSON, and takes what they ask for.

#[cxx_qt::bridge]
pub mod qobject {
    unsafe extern "C++" {
        include!("cxx-qt-lib/qstring.h");
        type QString = cxx_qt_lib::QString;

        include!("venomap-qt/include/venomap/identity.h");
        /// Names the app's desktop file and icon. Call once the application
        /// object exists.
        #[cxx_name = "setAppIdentity"]
        fn set_app_identity(desktop_file_name: &QString, icon_name: &QString);
    }

    #[auto_cxx_name]
    extern "RustQt" {
        #[qobject]
        #[qml_element]
        #[qproperty(QString, view)]
        type Backend = super::BackendRust;

        /// A request from a screen: `kind` names it, `arg` is its value as
        /// JSON (empty when it has none).
        #[qinvokable]
        fn send(self: Pin<&mut Backend>, kind: &QString, arg: &QString);

        /// The device drawing for a canvas of this size, as JSON.
        #[qinvokable]
        fn drawing(self: &Backend, width: f64, height: f64) -> QString;

        /// The pointer moved (`click` false) or clicked (`click` true) at
        /// (`x`, `y`) on a drawing of this size.
        #[qinvokable]
        fn pointer(self: Pin<&mut Backend>, click: bool, x: f64, y: f64, width: f64, height: f64);

        /// The pointer left the drawing.
        #[qinvokable]
        fn pointer_left(self: Pin<&mut Backend>);

        /// A key pressed: Qt's key code and modifier flags, and which text
        /// box took it (`combo`, `new-profile`, `rename-profile` or `window`).
        #[qinvokable]
        fn key(self: Pin<&mut Backend>, key: i32, modifiers: i32, target: &QString);

        /// Where to save a picture of the window, when asked for one.
        #[qinvokable]
        fn grab_path(self: &Backend) -> QString;

        /// The steps to take before saving that picture, as JSON.
        #[qinvokable]
        fn grab_steps(self: &Backend) -> QString;

        /// The app's icon, as a URL an `Image` can show.
        #[qinvokable]
        fn logo(self: &Backend) -> QString;

        /// What the window itself must do: `quit`, `hide` or `show`.
        #[qsignal]
        fn window_command(self: Pin<&mut Backend>, command: QString);
    }

    impl cxx_qt::Threading for Backend {}
    impl cxx_qt::Initialize for Backend {}
}

use crate::client::{self, Deliver};
use crate::draw;
use crate::keys::{qt_key_token, qt_modifiers, KeyTarget, QT_KEY_ESCAPE};
use crate::state::{App, Message, Task};
use crate::view_model;
use core::pin::Pin;
use cxx_qt::{CxxQtType, Threading};
use cxx_qt_lib::QString;
use serde_json::Value;
use std::sync::Arc;

/// Set to a file path, the window saves a picture of itself there once it
/// has settled, then quits. For checking the screens without a display.
pub const GRAB_ENV: &str = "VENOMAP_QT_GRAB";
/// The steps to take first: a JSON list of `[request, value]` pairs, the
/// same requests the screens send. `["wait"]` waits a beat.
pub const GRAB_STEPS_ENV: &str = "VENOMAP_QT_STEPS";

#[derive(Default)]
pub struct BackendRust {
    view: QString,
    app: App,
}

impl cxx_qt::Initialize for qobject::Backend {
    fn initialize(mut self: Pin<&mut Self>) {
        let thread = self.qt_thread();
        let deliver: Deliver = Arc::new(move |message: Message| {
            // The window may be gone by the time a message arrives.
            let _ = thread.queue(move |backend| backend.handle(message));
        });
        let mode =
            crate::theme::Appearance::load(&venomap_core::paths::Paths::from_env().config_dir);
        let app = &mut self.as_mut().rust_mut().app;
        app.appearance = mode;
        app.colors = mode.colors(app.desktop);
        let tx = client::start(deliver);
        self.as_mut().rust_mut().app.ipc_tx = Some(tx);
        self.as_mut().rust_mut().app.start_at_login = venomap_core::autostart::current();
        self.publish();
    }
}

impl qobject::Backend {
    /// Runs a message through the state machine, shows the result, and
    /// carries out whatever the window has to do.
    fn handle(mut self: Pin<&mut Self>, message: Message) {
        let task = self.as_mut().rust_mut().app.update(message);
        self.as_mut().publish();
        match task {
            Task::None => {}
            Task::SaveTheme(mode) => {
                if let Err(err) = mode.save(&venomap_core::paths::Paths::from_env().config_dir) {
                    eprintln!("venomap-ui: could not save theme: {err}");
                }
            }
            Task::Quit => self.window_command(QString::from("quit")),
            Task::HideWindow => self.window_command(QString::from("hide")),
            Task::ShowWindow => self.window_command(QString::from("show")),
            Task::FixPermissions => {
                let thread = self.qt_thread();
                std::thread::spawn(move || {
                    let outcome = client::run_fix_permissions();
                    let _ = thread
                        .queue(move |backend| backend.handle(Message::FixPermissionsDone(outcome)));
                });
            }
            Task::SetStartAtLogin(on) => {
                if let Err(err) = venomap_core::autostart::set_current(on) {
                    eprintln!("venomap-ui: could not change starting at login: {err}");
                }
                // Show what the desktop will actually do, written or not.
                let now = venomap_core::autostart::current();
                self.handle(Message::StartAtLoginSet(now));
            }
        }
    }

    fn publish(mut self: Pin<&mut Self>) {
        let view = view_model::view(&self.rust().app).to_string();
        self.as_mut().set_view(QString::from(&view));
    }

    fn send(self: Pin<&mut Self>, kind: &QString, arg: &QString) {
        let arg = arg.to_string();
        let arg: Value = if arg.is_empty() {
            Value::Null
        } else {
            serde_json::from_str(&arg).unwrap_or(Value::Null)
        };
        if let Some(message) = view_model::intent(&kind.to_string(), &arg) {
            self.handle(message);
        }
    }

    fn drawing(&self, width: f64, height: f64) -> QString {
        let scene = view_model::scene(&self.rust().app);
        let ops = draw::draw(&scene, width as f32, height as f32);
        QString::from(&serde_json::to_string(&ops).unwrap_or_default())
    }

    fn pointer(self: Pin<&mut Self>, click: bool, x: f64, y: f64, width: f64, height: f64) {
        let kind = view_model::drawing_kind(&self.rust().app);
        let under = draw::key_at(kind, x as f32, y as f32, width as f32, height as f32);
        if click {
            if let Some(key) = under {
                self.handle(Message::SelectKey(key));
            }
        } else if under != self.rust().app.hovered_key {
            self.handle(Message::HoverKey(under));
        }
    }

    fn pointer_left(self: Pin<&mut Self>) {
        if self.rust().app.hovered_key.is_some() {
            self.handle(Message::HoverKey(None));
        }
    }

    fn key(self: Pin<&mut Self>, key: i32, modifiers: i32, target: &QString) {
        let flags = modifiers as u32;
        self.handle(Message::ComboKey {
            token: qt_key_token(key, flags),
            modifiers: qt_modifiers(flags),
            escape: key == QT_KEY_ESCAPE,
            target: KeyTarget::from_name(&target.to_string()),
        });
    }

    fn grab_path(&self) -> QString {
        QString::from(&std::env::var(GRAB_ENV).unwrap_or_default())
    }

    fn grab_steps(&self) -> QString {
        QString::from(&std::env::var(GRAB_STEPS_ENV).unwrap_or_default())
    }

    fn logo(&self) -> QString {
        QString::from(&svg_data_url(LOGO_SVG))
    }
}

/// The icon the package installs, built in, so the window shows it before
/// the package is installed too.
const LOGO_SVG: &str = include_str!("../../../packaging/icons/venomap.svg");

/// `svg` as a `data:` URL, every byte that is not plainly safe in a URL
/// percent-encoded.
fn svg_data_url(svg: &str) -> String {
    let mut out = String::from("data:image/svg+xml;charset=utf-8,");
    for byte in svg.bytes() {
        if byte.is_ascii_alphanumeric() || b"-_.~:/=;,()'".contains(&byte) {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_logo_url_decodes_back_to_the_icon() {
        let url = svg_data_url(LOGO_SVG);
        let body = url
            .strip_prefix("data:image/svg+xml;charset=utf-8,")
            .unwrap();
        let mut bytes = Vec::new();
        let mut rest = body.as_bytes();
        while let Some((&b, tail)) = rest.split_first() {
            if b == b'%' {
                let hex = std::str::from_utf8(&tail[..2]).unwrap();
                bytes.push(u8::from_str_radix(hex, 16).unwrap());
                rest = &tail[2..];
            } else {
                assert!(!b"#<>\" \n".contains(&b), "unescaped {}", b as char);
                bytes.push(b);
                rest = tail;
            }
        }
        assert_eq!(String::from_utf8(bytes).unwrap(), LOGO_SVG);
    }
}
