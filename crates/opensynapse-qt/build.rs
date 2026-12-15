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
    CxxQtBuilder::new_qml_module(QmlModule::new("com.opensynapse").qml_files(files))
        .qt_module("Quick")
        .qt_module("QuickControls2")
        .files(["src/bridge.rs"])
        .build();
}
