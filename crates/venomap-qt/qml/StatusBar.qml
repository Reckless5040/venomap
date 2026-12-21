import QtQuick

// The bottom band: whether the daemon is up, and what was last applied.
Rectangle {
    id: bar
    required property var v
    color: Theme.surface
    implicitHeight: Theme.statusBarHeight
    Text {
        id: changes
        anchors.right: parent.right
        anchors.rightMargin: Theme.spaceLg
        anchors.verticalCenter: parent.verticalCenter
        text: bar.v.dirty ? "●  Performance changes pending" : ""
        font.pixelSize: Theme.textSmall
        color: Theme.text
    }
    Row {
        anchors.verticalCenter: parent.verticalCenter
        x: Theme.spaceLg
        spacing: Theme.spaceSm
        Dot {
            live: bar.v.status.live
            anchors.verticalCenter: parent.verticalCenter
        }
        Text {
            width: Math.max(0, changes.x - 60)
            elide: Text.ElideRight
            textFormat: Text.PlainText
            text: (bar.v.status.live ? "Daemon connected   ·   " : "") +
                  (bar.v.tab === "lighting" && bar.v.lighting.editable ? bar.v.lightingStatus : bar.v.status.text)
            color: Theme.textDim
            font.pixelSize: Theme.textSmall
        }
    }
}
