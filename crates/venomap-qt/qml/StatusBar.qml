import QtQuick

// The bottom band: whether the daemon is up, and what was last applied.
Rectangle {
    id: bar
    required property var v
    color: Theme.surface
    implicitHeight: Theme.statusBarHeight
    Row {
        anchors.verticalCenter: parent.verticalCenter
        x: Theme.spaceLg
        spacing: Theme.spaceSm
        Dot {
            live: bar.v.status.live
            anchors.verticalCenter: parent.verticalCenter
        }
        Text {
            text: bar.v.status.text
            color: Theme.textFaint
            font.pixelSize: Theme.textSmall
        }
    }
}
