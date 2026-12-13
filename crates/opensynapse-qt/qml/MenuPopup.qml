import QtQuick
import QtQuick.Layouts

// The app menu, under its button at the top right: repairing permissions
// when they are broken, and quitting for real.
Item {
    id: menu
    required property var v
    required property var backend
    visible: v.menu !== null

    Rectangle {
        x: parent.width - width - Theme.spaceSm
        y: Theme.headerHeight + Theme.spaceSm
        width: Theme.menuWidth
        height: items.implicitHeight + 2 * Theme.spaceSm
        color: Theme.surface
        radius: Theme.radiusCard
        border.color: Theme.line
        border.width: 1

        ColumnLayout {
            id: items
            anchors.fill: parent
            anchors.margins: Theme.spaceSm
            spacing: Theme.spaceXxs
            Repeater {
                model: menu.v.menu || []
                delegate: CapButton {
                    required property var modelData
                    Layout.fillWidth: true
                    variant: modelData.destructive ? "danger" : "quiet"
                    hPad: Theme.spaceMd
                    vPad: Theme.spaceSm
                    onClicked: menu.backend.send(modelData.id === "quit" ? "quit" : "fixPermissions", "")
                    contentItem: Column {
                        spacing: Theme.spaceXxs
                        Text {
                            text: modelData.label
                            color: modelData.destructive ? Theme.danger : Theme.text
                            font.pixelSize: Theme.textBody
                        }
                        Text {
                            width: Theme.menuWidth - 4 * Theme.spaceSm - 2 * Theme.spaceMd
                            text: modelData.detail
                            color: Theme.textFaint
                            font.pixelSize: Theme.textSmall
                            wrapMode: Text.WordWrap
                        }
                    }
                }
            }
        }
    }
}
