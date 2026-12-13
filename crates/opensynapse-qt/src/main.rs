//! The OpenSynapse window in Qt 6: the logic in Rust, the screens in QML.

mod bridge;
mod client;
mod draw;
mod keys;
mod state;
mod theme;
mod view_model;

use cxx_qt_lib::{QGuiApplication, QQmlApplicationEngine, QString, QUrl};

fn main() {
    let mut app = QGuiApplication::new();
    if let Some(mut app) = app.as_mut() {
        app.as_mut()
            .set_application_name(&QString::from("OpenSynapse"));
        app.set_organization_name(&QString::from("OpenSynapse"));
    }
    // The installed desktop file is opensynapse.desktop, and the icon
    // opensynapse in the hicolor theme.
    bridge::qobject::set_app_identity(&QString::from("opensynapse"), &QString::from("opensynapse"));
    let mut engine = QQmlApplicationEngine::new();
    if let Some(engine) = engine.as_mut() {
        engine.load(&QUrl::from("qrc:/qt/qml/com/opensynapse/qml/Main.qml"));
    }
    if let Some(app) = app.as_mut() {
        app.exec();
    }
}
