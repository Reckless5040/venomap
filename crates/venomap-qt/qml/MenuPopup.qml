import QtQuick
import QtQuick.Layouts

// The app menu, under its button at the top right: repairing permissions
// when they are broken, starting at login, and quitting for real.
Item {
    id: menu
    required property var v
    required property var backend
    visible: v.menu !== null

    MouseArea {
        anchors.fill: parent
        onClicked: menu.backend.send("toggleMenu", "")
    }

    Rectangle {
        x: parent.width - width - Theme.spaceSm
        y: Theme.headerHeight + Theme.spaceSm
        width: Theme.menuWidth
        height: items.implicitHeight + 2 * Theme.spaceSm
        color: Theme.surface
        radius: Theme.radiusCard
        border.color: Theme.line
        border.width: 1

        MouseArea { anchors.fill: parent }

        ColumnLayout {
            id: items
            anchors.fill: parent
            anchors.margins: Theme.spaceSm
            spacing: Theme.spaceXxs
            SectionLabel {
                text: "Theme"
                Layout.margins: Theme.spaceXs
            }
            RowLayout {
                Layout.fillWidth: true
                Layout.bottomMargin: Theme.spaceSm
                spacing: Theme.spaceXxs
                Repeater {
                    model: ["Default", "Light", "System"]
                    delegate: CapButton {
                        required property string modelData
                        Layout.fillWidth: true
                        hPad: Theme.spaceXs
                        text: modelData
                        checked: menu.v.appearance === modelData.toLowerCase()
                        variant: checked ? "selected" : "quiet"
                        onClicked: menu.backend.send("chooseTheme", JSON.stringify(modelData.toLowerCase()))
                    }
                }
            }
            Repeater {
                model: menu.v.menu || []
                delegate: CapButton {
                    required property var modelData
                    Layout.fillWidth: true
                    variant: modelData.destructive ? "danger" : "quiet"
                    hPad: Theme.spaceMd
                    vPad: Theme.spaceSm
                    onClicked: menu.backend.send(modelData.id, "")
                    contentItem: Column {
                        spacing: Theme.spaceXxs
                        Item {
                            width: Theme.menuWidth - 4 * Theme.spaceSm - 2 * Theme.spaceMd
                            implicitHeight: label.implicitHeight
                            Text {
                                id: label
                                text: modelData.label
                                color: modelData.destructive ? Theme.danger : Theme.text
                                font.pixelSize: Theme.textBody
                            }
                            // An on/off switch, for an entry that is one.
                            Rectangle {
                                visible: modelData.toggle !== undefined
                                anchors.right: parent.right
                                anchors.verticalCenter: parent.verticalCenter
                                width: 28
                                height: 16
                                radius: 8
                                color: modelData.toggle ? Theme.accent : Theme.key
                                Rectangle {
                                    width: 12
                                    height: 12
                                    radius: 6
                                    y: 2
                                    x: modelData.toggle ? parent.width - width - 2 : 2
                                    color: Theme.accentText
                                }
                            }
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
