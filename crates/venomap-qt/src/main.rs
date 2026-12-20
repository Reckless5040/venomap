//! The Venomap window in Qt 6: the logic in Rust, the screens in QML.

mod bridge;
mod client;
mod draw;
mod keys;
mod state;
mod theme;
mod view_model;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

/// Where the package's private Qt lives, in a build that carries one (see
/// build.rs); `None` in a build against the system's Qt.
const BUNDLED_QT: Option<&str> = option_env!("VENOMAP_BUNDLED_QT");

/// Variables that point Qt at plugins and QML modules outside its own
/// install. A desktop session may set them for the system's Qt.
const QT_PATH_VARS: [&str; 3] = ["QT_PLUGIN_PATH", "QML_IMPORT_PATH", "QML2_IMPORT_PATH"];

/// The variables to drop before Qt starts. A private Qt must not load the
/// system Qt's QML modules: Ubuntu 24.04's Qt 6.4 ones overflow the stack
/// under Qt 6.8. The system Qt keeps them, as any other Qt app would.
fn qt_path_vars_to_clear(bundled_qt: Option<&str>) -> &'static [&'static str] {
    match bundled_qt {
        Some(_) => &QT_PATH_VARS,
        None => &[],
    }
}

fn main() {
    for var in qt_path_vars_to_clear(BUNDLED_QT) {
        std::env::remove_var(var);
    }
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut().set_application_name(&QString::from("Venomap"));
        app.set_organization_name(&QString::from("Venomap"));
    }
    // The installed desktop file is venomap.desktop, and the icon
    // venomap in the hicolor theme.
    bridge::qobject::set_app_identity(&QString::from("venomap"), &QString::from("venomap"));
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/com/venomap/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_private_qt_drops_the_session_s_qt_paths() {
        assert!(qt_path_vars_to_clear(None).is_empty());
        assert_eq!(
            qt_path_vars_to_clear(Some("/usr/lib/venomap/qt")),
            ["QT_PLUGIN_PATH", "QML_IMPORT_PATH", "QML2_IMPORT_PATH"]
        );
    }
}
