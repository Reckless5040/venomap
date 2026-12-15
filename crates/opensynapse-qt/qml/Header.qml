import QtQuick
import QtQuick.Layouts

// The top band: the logo, the app's name, the device picker and the menu.
// The desktop's own title bar does the window controls.
Rectangle {
    id: header
    required property var v
    required property var backend
    color: Theme.surface
    implicitHeight: Theme.headerHeight

    RowLayout {
        anchors.fill: parent
        anchors.leftMargin: Theme.spaceMd
        anchors.rightMargin: Theme.spaceMd
        spacing: Theme.spaceSm

        RowLayout {
            Layout.fillWidth: true
            spacing: Theme.spaceMd

            Rectangle {
                width: Theme.logoSize
                height: Theme.logoSize
                radius: Theme.radiusControl
                color: Theme.accent
                Text {
                    anchors.centerIn: parent
                    text: "N"
                    color: Theme.onAccent
                    font.pixelSize: Theme.textBody
                }
            }
            Text {
                text: "OpenSynapse"
                color: Theme.text
                font.pixelSize: Theme.textHeading
            }

            // One device: a plain status pill.
            Rectangle {
                visible: !header.v.header.picker
                radius: Theme.radiusPill
                color: Theme.raised
                border.color: Theme.line
                border.width: 1
                implicitWidth: pill.implicitWidth + 2 * Theme.spaceMd
                implicitHeight: pill.implicitHeight + 2 * Theme.spaceXs
                Row {
                    id: pill
                    anchors.centerIn: parent
                    spacing: Theme.spaceSm
                    Dot {
                        live: header.v.header.live
                        anchors.verticalCenter: parent.verticalCenter
                    }
                    Text {
                        text: header.v.header.pillText
                        color: Theme.textDim
                        font.pixelSize: Theme.textSmall
                    }
                    BatteryLevel {
                        battery: header.v.header.battery
                        anchors.verticalCenter: parent.verticalCenter
                    }
                }
            }

            // More than one: a pill per device switches the window between them.
            Row {
                visible: header.v.header.picker
                spacing: Theme.spaceXs
                Repeater {
                    model: header.v.header.pills
                    delegate: CapButton {
                        required property var modelData
                        variant: modelData.shown ? "selected" : "quiet"
                        onClicked: header.backend.send("selectDevice", JSON.stringify(modelData.model))
                        contentItem: Row {
                            spacing: Theme.spaceSm
                            Dot {
                                live: modelData.present
                                anchors.verticalCenter: parent.verticalCenter
                            }
                            Text {
                                text: modelData.name
                                color: modelData.shown ? Theme.text : Theme.textDim
                                font.pixelSize: Theme.textSmall
                            }
                            BatteryLevel {
                                battery: modelData.battery
                                anchors.verticalCenter: parent.verticalCenter
                            }
                        }
                    }
                }
            }
            Item {
                Layout.fillWidth: true
            }
        }

        CapButton {
            id: menuButton
            variant: header.v.header.menuOpen ? "quiet" : "appMenu"
            implicitWidth: Theme.iconButtonSize
            implicitHeight: Theme.iconButtonSize
            hPad: 0
            vPad: 0
            onClicked: header.backend.send("toggleMenu", "")
            contentItem: Item {
                // Three bars, stroked like the iced window's menu glyph.
                Column {
                    anchors.centerIn: parent
                    spacing: 16 * 0.22 - 1.5
                    Repeater {
                        model: 3
                        Rectangle {
                            width: 16 * 0.6
                            height: 1.5
                            radius: 0.75
                            color: Theme.textDim
                        }
                    }
                }
            }
        }
    }
}
