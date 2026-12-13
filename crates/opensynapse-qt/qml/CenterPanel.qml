import QtQuick
import QtQuick.Layouts

// The centre column: the tab strip above whichever tab is showing.
ColumnLayout {
    id: panel
    required property var v
    required property var backend
    spacing: Theme.spaceMd

    // The Keys / Performance / Lighting switcher.
    Rectangle {
        color: Theme.surface
        border.color: Theme.line
        border.width: 1
        radius: Theme.radiusControl
        implicitWidth: strip.implicitWidth + 2 * Theme.spaceXs
        implicitHeight: strip.implicitHeight + 2 * Theme.spaceXs
        Row {
            id: strip
            anchors.centerIn: parent
            spacing: Theme.spaceXs
            Repeater {
                model: panel.v.tabs
                delegate: CapButton {
                    required property var modelData
                    variant: modelData.active ? "tabActive" : "tabIdle"
                    text: modelData.label
                    hPad: Theme.spaceLg
                    vPad: Theme.spaceSm
                    onClicked: panel.backend.send("selectTab", JSON.stringify(modelData.id))
                }
            }
        }
    }

    // Keys: the drawing, and how to use it.
    Card {
        visible: panel.v.tab === "keys"
        Layout.fillWidth: true
        Layout.fillHeight: true
        ColumnLayout {
            anchors.fill: parent
            anchors.margins: Theme.spaceXl
            spacing: Theme.spaceMd
            // Which side plate is on, on a mouse that takes plates. Swapping
            // a plate sets this by itself; it is here for a fresh start.
            RowLayout {
                visible: panel.v.sidePlate !== null
                spacing: Theme.spaceSm
                SectionLabel {
                    text: "Side plate"
                }
                Repeater {
                    model: panel.v.sidePlate ? panel.v.sidePlate.plates : []
                    delegate: CapButton {
                        required property var modelData
                        variant: modelData.selected ? "selected" : "quiet"
                        text: modelData.label
                        onClicked: panel.backend.send("sidePlate", JSON.stringify(modelData.id))
                    }
                }
            }
            DeviceCanvas {
                Layout.fillWidth: true
                Layout.fillHeight: true
                backend: panel.backend
                v: panel.v
            }
            Text {
                Layout.fillWidth: true
                text: panel.v.keysHint
                color: Theme.textFaint
                font.pixelSize: Theme.textSmall
                wrapMode: Text.WordWrap
            }
        }
    }

    PerformanceTab {
        visible: panel.v.tab === "performance"
        Layout.fillWidth: true
        Layout.fillHeight: true
        v: panel.v
        backend: panel.backend
    }

    LightingTab {
        visible: panel.v.tab === "lighting"
        Layout.fillWidth: true
        Layout.fillHeight: true
        v: panel.v
        backend: panel.backend
    }
}
