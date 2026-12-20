import QtQuick

// A device's charge on its header tab: a small battery filled to the
// charge, and the percentage. Green while charging, red when low.
Row {
    id: level
    // { percent, charging, low }, or null for a device without one.
    property var battery: null
    visible: battery !== null && battery !== undefined
    spacing: Theme.spaceXs

    readonly property color tint: !visible ? Theme.textDim
        : battery.charging ? Theme.ok
        : battery.low ? Theme.danger
        : Theme.textDim

    Item {
        width: 18
        height: 9
        anchors.verticalCenter: parent.verticalCenter
        Rectangle {
            id: body
            width: 16
            height: 9
            radius: 2
            color: "transparent"
            border.color: level.tint
            border.width: 1
            Rectangle {
                x: 2
                y: 2
                height: parent.height - 4
                width: level.visible ? Math.max(1, (parent.width - 4) * level.battery.percent / 100) : 0
                radius: 1
                color: level.tint
            }
        }
        // The terminal nub.
        Rectangle {
            x: body.width
            width: 2
            height: 4
            radius: 1
            anchors.verticalCenter: body.verticalCenter
            color: level.tint
        }
    }
    Text {
        anchors.verticalCenter: parent.verticalCenter
        text: !level.visible ? ""
            : level.battery.charging ? level.battery.percent + "% · Charging"
            : level.battery.percent + "%"
        color: level.tint
        font.pixelSize: Theme.textSmall
    }
}
