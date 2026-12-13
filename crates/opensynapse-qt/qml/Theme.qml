pragma Singleton
import QtQuick

// The design tokens, the same values as the iced window's theme/tokens.rs.
QtObject {
    // Surfaces, back to front.
    readonly property color background: "#17171c"
    readonly property color surface: "#212127"
    readonly property color raised: "#2c2c35"
    readonly property color key: "#383843"
    readonly property color keyHover: "#454552"
    readonly property color keyUnbound: "#282830"
    readonly property color keyPressed: "#2b2b34"

    // Hairlines.
    readonly property color line: Qt.rgba(1, 1, 1, 0.07)
    readonly property color lineStrong: Qt.rgba(1, 1, 1, 0.12)
    readonly property color capEdge: Qt.rgba(1, 1, 1, 0.06)

    // Text, brightest to faintest.
    readonly property color text: "#e8e8ee"
    readonly property color textDim: "#9b9baa"
    readonly property color textFaint: "#6f6f80"

    // Meaning.
    readonly property color accent: "#288c6a"
    readonly property color accentHover: "#33a07a"
    readonly property color accentPressed: "#217458"
    readonly property color accentSoft: Qt.rgba(0x28 / 255, 0x8c / 255, 0x6a / 255, 0.16)
    readonly property color ok: "#3ad07f"
    readonly property color danger: "#e05a5a"
    readonly property color dangerSoft: Qt.rgba(0xe0 / 255, 0x5a / 255, 0x5a / 255, 0.16)

    // Window and band sizes.
    readonly property real windowWidth: 1120
    readonly property real windowHeight: 760
    readonly property real headerHeight: 52
    readonly property real statusBarHeight: 30
    readonly property real profileListWidth: 206
    readonly property real inspectorWidth: 290
    readonly property real menuWidth: 200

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
    readonly property color capShadow: Qt.rgba(0, 0, 0, 0.22)
}
