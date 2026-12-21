import QtQuick
import QtQuick.Controls.Basic

// Every push-button in the window, in one of the iced window's styles:
//  quiet, chip  - a key cap (the app's material)
//  primary      - the accent cap, for the one main action
//  row          - an unselected sidebar row; rowSelected - the selected one
//  selected     - a chosen option: soft accent with an accent border
//  danger       - red text, no fill; accent - accent text, no fill
//  quietText    - dim text, no fill; appMenu - the header's menu button
//  tabActive, tabIdle - the Keys / Performance / Lighting strip
Button {
    id: control

    property string variant: "quiet"
    readonly property bool muted: !enabled && Theme.light
    opacity: enabled || muted ? 1 : Theme.disabledOpacity
    property real fontSize: Theme.textSmall
    property int textAlign: Text.AlignHCenter
    property color textColorOverride: "transparent"

    readonly property bool cap: variant === "quiet" || variant === "chip" || variant === "primary"
    readonly property bool down_: control.down
    readonly property bool lit: control.hovered || control.down

    readonly property var style: ({
        "quiet": [Theme.key, Theme.keyHover, Theme.text, "transparent", 0],
        "chip": [Theme.key, Theme.keyHover, Theme.text, "transparent", 0],
        "primary": [Theme.accent, Theme.accentHover, Theme.accentText, "transparent", 0],
        "row": ["transparent", Theme.raised, Theme.textDim, "transparent", 0],
        "rowSelected": [Theme.accentSoft, Theme.accentSoft, Theme.text, "transparent", 0],
        "selected": [Theme.accentSoft, Theme.accentSoft, Theme.text, Theme.accent, 2],
        "danger": ["transparent", Theme.dangerSoft, Theme.danger, "transparent", 0],
        "accent": ["transparent", Theme.accentSoft, Theme.accent, "transparent", 0],
        "quietText": ["transparent", Theme.keyHover, Theme.textDim, "transparent", 0],
        "appMenu": ["transparent", Theme.raised, Theme.textDim, "transparent", 0],
        "tabActive": [Theme.raised, Theme.raised, Theme.text, "transparent", 0],
        "tabIdle": ["transparent", Theme.raised, Theme.textDim, "transparent", 0]
    })[variant]

    readonly property color fill: {
        if (muted) return cap ? Theme.raised : "transparent"
        if (cap && control.down)
            return variant === "primary" ? Theme.accentPressed : Theme.keyPressed
        if (variant === "tabActive")
            return style[0]
        return lit ? style[1] : style[0]
    }

    // Padding as iced gives it: [vertical, horizontal]. Set these, not
    // Qt's own padding properties, so one does not override the other.
    property real hPad: Theme.spaceMd
    property real vPad: Theme.spaceXs

    hoverEnabled: true
    focusPolicy: Qt.NoFocus
    leftPadding: hPad
    rightPadding: hPad
    topPadding: vPad
    bottomPadding: vPad
    font.pixelSize: fontSize

    contentItem: Text {
        text: control.text
        font: control.font
        color: control.muted ? Theme.textFaint : control.textColorOverride.a > 0 ? control.textColorOverride : control.style[2]
        horizontalAlignment: control.textAlign
        verticalAlignment: Text.AlignVCenter
        elide: Text.ElideRight
    }

    background: Item {
        implicitWidth: 10
        implicitHeight: 10
        // The cap's shadow: straight down, shorter while pressed.
        Rectangle {
            visible: control.cap && !control.muted
            width: parent.width
            height: parent.height
            y: control.down ? Theme.capPressedDrop : Theme.capShadowDrop
            radius: Theme.radiusControl
            color: Theme.capShadow
        }
        Rectangle {
            anchors.fill: parent
            radius: Theme.radiusControl
            color: control.fill
            // A cap's lit edge; gone while pressed, sunk below the light.
            border.color: control.cap ? (control.down ? "transparent" : Theme.capEdge) : control.style[3]
            border.width: control.cap ? 1 : control.style[4]
        }
    }
}
