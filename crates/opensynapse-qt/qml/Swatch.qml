import QtQuick

// A colour chip: the profile swatch, the lighting presets.
Rectangle {
    property real size: Theme.swatchSize
    implicitWidth: size
    implicitHeight: size
    width: size
    height: size
    radius: Theme.radiusControl
    border.color: Theme.lineStrong
    border.width: 1
}
