pragma Singleton
import QtQuick

// Main.qml supplies the active palette from Rust, including desktop changes in System mode.
QtObject {
    property var colors: null

    function pick(name) {
        return colors ? colors[name] : "transparent"
    }

    // Surfaces, back to front.
    readonly property color background: pick("background")
    readonly property color surface: pick("surface")
    readonly property color raised: pick("raised")
    readonly property color key: pick("key")
    readonly property color keyHover: pick("keyHover")
    readonly property color keyUnbound: pick("keyUnbound")
    readonly property color keyPressed: pick("keyPressed")

    // Hairlines.
    readonly property color line: pick("line")
    readonly property color lineStrong: pick("lineStrong")
    readonly property color capEdge: pick("capEdge")

    // Text, brightest to faintest, and text on the accent.
    readonly property color text: pick("text")
    readonly property color textDim: pick("textDim")
    readonly property color textFaint: pick("textFaint")
    readonly property color accentText: pick("onAccent")

    // Meaning. The accent is the desktop's; a palette has no red or green,
    // so danger and ok stay the window's own.
    readonly property color accent: pick("accent")
    readonly property color accentHover: pick("accentHover")
    readonly property color accentPressed: pick("accentPressed")
    readonly property color accentSoft: pick("accentSoft")
    readonly property bool light: background.hslLightness > 0.5
    property bool defaultTheme: true
    readonly property color ok: defaultTheme ? accent : (light ? "#087347" : "#3ad07f")
    readonly property color danger: light ? "#ad2727" : "#e05a5a"
    readonly property color dangerSoft: Qt.rgba(0xe0 / 255, 0x5a / 255, 0x5a / 255, 0.16)

    // Window and band sizes.
    readonly property real windowWidth: 1120
    readonly property real windowHeight: 760
    readonly property real headerHeight: 52
    readonly property real statusBarHeight: 30
    readonly property real profileListWidth: 206
    readonly property real inspectorWidth: 290
    readonly property real menuWidth: 232

    // A control that cannot be used now, the same fade as a device that is
    // not connected.
    readonly property real disabledOpacity: 0.4

    // Corner radii.
    readonly property real radiusCard: 12
    readonly property real radiusControl: 9
    readonly property real radiusPill: 99

    // Spacing scale.
    readonly property real spaceXxs: 2
    readonly property real spaceXs: 4
    readonly property real spaceSm: 8
    readonly property real spaceMd: 12
    readonly property real spaceLg: 16
    readonly property real spaceXl: 20

    // Type scale, in pixels as the iced window used them.
    readonly property real textTitle: 15
    readonly property real textHeading: 14
    readonly property real textBody: 13
    readonly property real textSmall: 12
    readonly property real textLabel: 10.5
    readonly property real bindValueText: 22

    // Small fixed element sizes.
    readonly property real logoSize: 26
    readonly property real iconButtonSize: 30
    readonly property real statusDotSize: 7
    readonly property real swatchSize: 9
    readonly property real presetSwatchSize: 30
    readonly property real switchWidth: 38
    readonly property real switchHeight: 22
    readonly property real effectSwatchHeight: 26

    // Keycap material: the shadow a resting cap casts, and how far it falls.
    readonly property real capShadowDrop: 1.5
    readonly property real capPressedDrop: 1.0
    readonly property color capShadow: pick("capShadow")
}
