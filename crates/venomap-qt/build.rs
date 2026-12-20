use cxx_qt_build::{CxxQtBuilder, QmlFile, QmlModule};

fn main() {
    let qml = [
        "qml/Main.qml",
        "qml/Header.qml",
        "qml/Banner.qml",
        "qml/StatusBar.qml",
        "qml/MenuPopup.qml",
        "qml/Sidebar.qml",
        "qml/CenterPanel.qml",
        "qml/Card.qml",
        "qml/DeviceCanvas.qml",
        "qml/PerformanceTab.qml",
        "qml/LightingTab.qml",
        "qml/Inspector.qml",
        "qml/CapButton.qml",
        "qml/SectionLabel.qml",
        "qml/Dot.qml",
        "qml/BatteryLevel.qml",
        "qml/Swatch.qml",
        "qml/TextBox.qml",
        "qml/ThemedSlider.qml",
        "qml/Picker.qml",
    ];
    let mut files: Vec<QmlFile> = qml.iter().map(|path| QmlFile::from(*path)).collect();
    files.push(QmlFile::from("qml/Theme.qml").singleton(true));
    let mut builder = CxxQtBuilder::new_qml_module(QmlModule::new("com.venomap").qml_files(files))
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .files(["src/bridge.rs"]);
    println!("cargo::rerun-if-env-changed={BUNDLED_QT_VAR}");
    if let Some(prefix) = std::env::var_os(BUNDLED_QT_VAR) {
        builder = builder.qrc(bundled_qt(&prefix.to_string_lossy()));
    }
    builder.build();
}

/// Set when building a package that carries its own Qt (the .deb and the
/// generic .rpm), to the folder that Qt is installed in on the user's
/// machine. Builds against the system's Qt leave it unset.
const BUNDLED_QT_VAR: &str = "VENOMAP_BUNDLED_QT";

/// Points the window at a private Qt: the loader finds its libraries through
/// the binary's run path, and Qt finds its plugins and QML modules through a
/// qt.conf compiled in at `:/qt/etc/qt.conf`, the first place Qt looks.
/// Returns the .qrc file that carries the qt.conf.
fn bundled_qt(prefix: &str) -> std::path::PathBuf {
    let out = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(
        out.join("qt.conf"),
        format!("[Paths]\nPrefix={prefix}\nLibraries=lib\nPlugins=plugins\nQmlImports=qml\n"),
    )
    .expect("write qt.conf");
    let qrc = out.join("bundled_qt.qrc");
    std::fs::write(
        &qrc,
        "<RCC>\n  <qresource prefix=\"/qt/etc\">\n    <file>qt.conf</file>\n  </qresource>\n</RCC>\n",
    )
    .expect("write bundled_qt.qrc");
    println!("cargo::rustc-link-arg-bin=venomap-ui=-Wl,-rpath,{prefix}/lib");
    // main.rs reads it, to keep the session's Qt paths away from this Qt.
    println!("cargo::rustc-env={BUNDLED_QT_VAR}={prefix}");
    qrc
}
